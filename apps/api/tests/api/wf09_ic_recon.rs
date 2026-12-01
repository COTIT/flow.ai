//! /v1/workspace/{ws}/workflows/ic-recon/runs (contracts §16.11): 202 + one live run per
//! question, setup errors, result filter, permissions and cross-workspace 404. The reads and
//! matching are covered by the engine tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

struct W {
    api: Api,
    a: String,
    b: String,
}

/// Two Odoo companies in one connection; `both` = counterparties declared in both directions.
async fn w(pool: PgPool, both: bool) -> W {
    let api = Api::new(pool, "/workflows/ic-recon/runs").await;
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let ent = |s: &str, n: &str| json!({"connection_id": odoo, "scope_ref": s, "legal_name": n, "functional_currency_ref": "USD"});
    let (s, _) = reg
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [ent("1", "HQ"), ent("2", "Mfg")]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let list = reg.list("").await;
    let id = |n: &str| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["legal_name"] == n)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (a, b) = (id("HQ"), id("Mfg"));
    let cp = |other: &str, partner: &str| {
        json!({"counterparties": [{"counterparty_entity_id": other, "partner_ext_id": partner,
            "receivable_account_ref": "121"}]})
    };
    reg.call(
        Method::POST,
        &format!("/{a}/counterparties"),
        Some(cp(&b, "20")),
        &api.owner,
    )
    .await;
    if both {
        reg.call(
            Method::POST,
            &format!("/{b}/counterparties"),
            Some(cp(&a, "10")),
            &api.owner,
        )
        .await;
    }
    W { api, a, b }
}

fn body(w: &W) -> Value {
    json!({"entity_id": w.a, "counterparty_entity_id": w.b, "period_end": "2026-10-31"})
}

#[sqlx::test]
async fn wf09_run_created_once_per_question_and_readable_while_running(pool: PgPool) {
    let w = w(pool, true).await;
    let (s, r) = w
        .api
        .call(Method::POST, "", Some(body(&w)), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (s, again) = w
        .api
        .call(Method::POST, "", Some(body(&w)), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_eq!(
        again["data"]["group_run_id"], id,
        "same question → same running run"
    );
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf09_run'")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
    let run = w.api.get(&id).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["entity_id"], w.a.as_str());
    assert_eq!(run["window_days"], 5);
    assert_eq!(run["counts"]["unmatched"], 0);
    assert_eq!(run["lines"], json!([]));
    let list = w.api.list("").await;
    assert_eq!(list["data"][0]["group_run_id"], id.as_str());
    let (s, _) = w
        .api
        .call(
            Method::GET,
            &format!("/{id}?result=nope"),
            None,
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf09_unmapped_counterparty_refused_422(pool: PgPool) {
    let w = w(pool, false).await;
    let (s, r) = w
        .api
        .call(Method::POST, "", Some(body(&w)), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    assert_eq!(r["code"], "counterparty_not_set");
    let (s, r) = w
        .api
        .call(
            Method::POST,
            "",
            Some(json!({"entity_id": w.a, "counterparty_entity_id": w.a, "period_end": "31/10/2026"})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        r["errors"]["counterparty_entity_id"].is_array() && r["errors"]["period_end"].is_array()
    );
}

#[sqlx::test]
async fn wf09_paused_entity_refused_422(pool: PgPool) {
    let w = w(pool, true).await;
    sqlx::query("UPDATE group_entities SET status = 'paused' WHERE id = $1::uuid")
        .bind(&w.b)
        .execute(&w.api.pool)
        .await
        .unwrap();
    let (s, r) = w
        .api
        .call(Method::POST, "", Some(body(&w)), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r["code"], "entity_not_active");
}

#[sqlx::test]
async fn wf09_other_workspace_refused(pool: PgPool) {
    let w = w(pool, true).await;
    let (_, r) = w
        .api
        .call(Method::POST, "", Some(body(&w)), &w.api.owner)
        .await;
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::POST, "", Some(body(&w)), &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(Method::GET, &format!("/{id}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["data"], json!([]));
    // a member without integration.view is refused
    let nobody = member_with(&w.api.app, &w.api.pool, &w.api.ws, "n@x.io", &[]).await;
    let (s, _) = w
        .api
        .call(Method::GET, &format!("/{id}"), None, &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
