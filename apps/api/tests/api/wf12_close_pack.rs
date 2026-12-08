//! /v1/workspace/{ws}/group/accounts, …/entities/{entity}/account-map and
//! /workflows/close-packs (contracts §16.11): full replace, `entity_in_use`, 202 + one live pack
//! per period, CSV = screen rows, permissions and cross-workspace 404. Reads, sums and checks are
//! covered by the engine tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    integrations::{Runtime, providers::fake::Fake},
    jobs::{self, kinds::Ctx, runner::Step},
};

use super::group_entities::connection;
use crate::common::{self, Api, member_with, send_full};

/// Run the queued `wf12_run` jobs with the fake provider (as the e2e stack does).
async fn run_jobs(pool: &PgPool) {
    let mut state = common::state(pool.clone(), verzo_360_api::mail::Mailer::capture().0);
    state.integrations = Runtime::fake(Fake::default()).unwrap();
    let ctx = Ctx {
        shipping: None,
        invoice_state: Some(state.clone()),
        assistant_api_key: None,
        db: state.db.clone(),
        files: state.files.clone(),
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: state.credentials.clone(),
        payments: state.payments.clone(),
    };
    while let Some(job) = jobs::repo::claim(&state.db, &[jobs::kinds::WF12_RUN], 2, jobs::LEASE)
        .await
        .unwrap()
    {
        assert!(matches!(
            jobs::kinds::dispatch(&ctx, job.clone()).await.unwrap(),
            Step::Done
        ));
        jobs::repo::finish(&state.db, job.id, job.token)
            .await
            .unwrap();
    }
}

struct W {
    api: Api,
    hq: String,
}

/// Two Odoo companies in one connection.
async fn w(pool: PgPool) -> W {
    let api = Api::new(pool, "/workflows/close-packs").await;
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
    let hq = id("HQ");
    W { api, hq }
}

fn chart() -> Value {
    json!({"accounts": [
        {"code": "1000", "name": "Cash", "class": "asset"},
        {"code": "1200", "name": "Intercompany receivable", "class": "asset"},
        {"code": "4000", "name": "Revenue", "class": "income"}
    ]})
}

/// Save the chart; returns `code → id`.
async fn save_chart(w: &W) -> Vec<(String, String)> {
    let acc = w.api.with_base("/group/accounts");
    let (s, b) = acc
        .call(Method::POST, "", Some(chart()), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    acc.list("").await["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["code"].as_str().unwrap().to_owned(),
                a["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn id_of<'a>(chart: &'a [(String, String)], code: &str) -> &'a str {
    &chart.iter().find(|(c, _)| c == code).unwrap().1
}

async fn create(w: &W, end: &str) -> (StatusCode, Value) {
    w.api
        .call(
            Method::POST,
            "",
            Some(json!({"period_end": end})),
            &w.api.owner,
        )
        .await
}

#[sqlx::test]
async fn wf12_group_chart_and_account_map_full_replace(pool: PgPool) {
    let w = w(pool).await;
    let chart = save_chart(&w).await;
    assert_eq!(
        chart.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
        vec!["1000", "1200", "4000"]
    );
    let acc = w.api.with_base("/group/accounts");
    let (s, b) = acc
        .call(
            Method::POST,
            "",
            Some(json!({"accounts": [
                {"code": "1000", "name": "Cash", "class": "revenue"},
                {"code": "1000", "name": "Again", "class": "asset"}
            ]})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        b["errors"]["accounts.0.class"].is_array() && b["errors"]["accounts.1.code"].is_array()
    );
    let map = w.api.with_base("/group/entities");
    let path = format!("/{}/account-map", w.hq);
    let body =
        json!({"maps": [{"account_ext_id": "101", "group_account_id": id_of(&chart, "1000")}]});
    let (s, b) = map
        .call(Method::POST, &path, Some(body), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let got = map.list(&path).await;
    assert_eq!(
        got["data"],
        json!([{"account_ext_id": "101", "group_account_id": id_of(&chart, "1000")}])
    );
    let (s, _) = map
        .call(
            Method::POST,
            &path,
            Some(json!({"maps": [{"account_ext_id": "101", "group_account_id": Uuid::now_v7()}]})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "unknown group account");
    // a mapped account cannot leave the chart
    let (s, b) = acc
        .call(
            Method::POST,
            "",
            Some(json!({"accounts": [{"code": "4000", "name": "Revenue", "class": "income"}]})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(b["code"], "entity_in_use");
}

#[sqlx::test]
async fn wf12_pack_created_once_per_period_and_readable_while_collecting(pool: PgPool) {
    let w = w(pool).await;
    let (s, r) = create(&w, "2026-10-31").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["close_pack_id"].as_str().unwrap().to_owned();
    let (_, again) = create(&w, "2026-10-31").await;
    assert_eq!(
        again["data"]["close_pack_id"],
        id.as_str(),
        "same period → same pack"
    );
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf12_run'")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
    let p = w.api.get(&id).await;
    assert_eq!(p["status"], "collecting");
    assert_eq!(p["run_status"], "running");
    assert_eq!(p["label"], "management pack; not audited consolidation");
    assert_eq!(p["totals"], json!([]));
    let (s, b) = create(&w, "31/10/2026").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["period_end"].is_array());
    sqlx::query("UPDATE group_entities SET status = 'paused' WHERE workspace_id = $1::uuid")
        .bind(&w.api.ws)
        .execute(&w.api.pool)
        .await
        .unwrap();
    let (s, b) = create(&w, "2026-11-30").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "entity_not_active");
}

#[sqlx::test]
async fn wf12_csv_export_matches_screen(pool: PgPool) {
    let w = w(pool).await;
    let chart = save_chart(&w).await;
    let map = w.api.with_base("/group/entities");
    let maps: Vec<Value> = [("101", "1000"), ("121", "1200"), ("400", "4000")]
        .iter()
        .map(|(ext, code)| json!({"account_ext_id": ext, "group_account_id": id_of(&chart, code)}))
        .collect();
    let (s, _) = map
        .call(
            Method::POST,
            &format!("/{}/account-map", w.hq),
            Some(json!({ "maps": maps })),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, r) = create(&w, "2026-10-31").await;
    let id = r["data"]["close_pack_id"].as_str().unwrap().to_owned();
    // the queued job reads both entities from the fake provider's fixed Odoo ledger
    run_jobs(&w.api.pool).await;
    let p = w.api.get(&id).await;
    assert_eq!(p["status"], "collecting", "HQ is mapped, Mfg is not");
    let mfg = p["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["entity_label"] == "Mfg")
        .unwrap();
    assert_eq!(mfg["status"], "unmapped");
    assert_eq!(mfg["unmapped_accounts"].as_array().unwrap().len(), 3);
    assert!(mfg["as_of"].is_string());
    let (s, headers, bytes) = send_full(
        &w.api.app,
        Method::GET,
        &format!("/v1/workspace/{}/workflows/close-packs/{id}/csv", w.api.ws),
        None,
        Some(&w.api.owner),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/csv")
    );
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let mut rows = text.lines();
    assert_eq!(
        rows.next(),
        Some("group_account_code,group_account_name,currency,debit,credit")
    );
    let screen: Vec<String> = p["totals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            format!(
                "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"",
                t["code"].as_str().unwrap_or(""),
                t["name"].as_str().unwrap_or("Unmapped"),
                t["currency_ref"].as_str().unwrap(),
                t["debit"].as_str().unwrap(),
                t["credit"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(rows.map(str::to_owned).collect::<Vec<_>>(), screen);
    assert_eq!(
        screen.len(),
        4,
        "3 mapped rows + 1 unmapped row per currency: {screen:?}"
    );
}

#[sqlx::test]
async fn wf12_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    save_chart(&w).await;
    let (_, r) = create(&w, "2026-10-31").await;
    let id = r["data"]["close_pack_id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    for path in [format!("/{id}"), format!("/{id}/csv")] {
        let (s, _) = other.call(Method::GET, &path, None, &other.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    let map = other.with_base("/group/entities");
    let path = format!("/{}/account-map", w.hq);
    let (s, _) = map.call(Method::GET, &path, None, &other.owner).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = map
        .call(Method::POST, &path, Some(json!({"maps": []})), &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(
        other.with_base("/group/accounts").list("").await["data"],
        json!([])
    );
    // a member without integration.view is refused
    let nobody = member_with(&w.api.app, &w.api.pool, &w.api.ws, "n@x.io", &[]).await;
    let (s, _) = w
        .api
        .call(Method::GET, &format!("/{id}"), None, &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = w
        .api
        .with_base("/group/accounts")
        .call(Method::POST, "", Some(chart()), &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
