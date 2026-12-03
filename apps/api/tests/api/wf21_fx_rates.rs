//! /v1/workspace/{ws}/group/fx-tolerances and /workflows/fx-rates/runs (contracts §16.11):
//! tolerances full replace, 202 + one live run per question, `integration.view` reads and
//! `integration.manage` tolerances, WF-21 cases in the review list, cross-workspace 404. Reads,
//! normalisation, tolerance compare and cases are covered by the engine tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

/// An Odoo company and an ERPNext company; entity ids by name.
async fn w(pool: PgPool) -> (Api, Vec<(String, String)>) {
    let api = Api::new(pool, "/workflows/fx-rates/runs").await;
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let erp = connection(&api, "erpnext", json!({"company": "Dist"})).await;
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let list = vec![ent(&odoo, "1", "Retail"), ent(&erp, "Dist", "Distribution")];
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({ "entities": list })),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let ids = reg.list("").await["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["legal_name"].as_str().unwrap().to_owned(),
                e["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    (api, ids)
}

fn id<'a>(ids: &'a [(String, String)], name: &str) -> &'a str {
    &ids.iter().find(|(n, _)| n == name).unwrap().1
}

fn tolerances() -> Value {
    json!({"tolerances": [
        {"base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "0.5"},
        {"base_ref": "EUR", "quote_ref": "KES", "tolerance_pct": 2}
    ]})
}

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf21_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf21_fx_tolerances_full_replace(pool: PgPool) {
    let (api, _) = w(pool).await;
    let tol = api.with_base("/group/fx-tolerances");
    assert_eq!(tol.list("").await["data"], json!([]));
    let (s, r) = tol
        .call(Method::POST, "", Some(tolerances()), &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(
        tol.list("").await["data"],
        json!([
            {"base_ref": "EUR", "quote_ref": "KES", "tolerance_pct": "2"},
            {"base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "0.5"}
        ])
    );
    for (bad, field) in [
        (
            json!({"tolerances": [{"base_ref": "USD", "quote_ref": "USD"}]}),
            "tolerances.0.quote_ref",
        ),
        (
            json!({"tolerances": [{"base_ref": "USD", "quote_ref": "KES"}, {"base_ref": "KES", "quote_ref": "USD"}]}),
            "tolerances.1.quote_ref",
        ),
        (
            json!({"tolerances": [{"base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "-0.1"}]}),
            "tolerances.0.tolerance_pct",
        ),
        (json!({}), "tolerances"),
    ] {
        let (s, r) = tol.call(Method::POST, "", Some(bad), &api.owner).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
        assert!(r["errors"][field].is_array(), "{field}: {r}");
    }
    let (s, _) = tol
        .call(
            Method::POST,
            "",
            Some(json!({"tolerances": []})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(tol.list("").await["data"], json!([]));
}

#[sqlx::test]
async fn wf21_run_created_once_and_readable_while_running(pool: PgPool) {
    let (api, _) = w(pool).await;
    let body =
        json!({"rate_date": "2026-11-30", "pairs": [{"base_ref": "USD", "quote_ref": "KES"}]});
    let (s, r) = api
        .call(Method::POST, "", Some(body.clone()), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (_, again) = api.call(Method::POST, "", Some(body), &api.owner).await;
    assert_eq!(
        again["data"]["group_run_id"],
        gr.as_str(),
        "same running run"
    );
    // another date is another question
    let (_, other) = api
        .call(
            Method::POST,
            "",
            Some(json!({"rate_date": "2026-10-31"})),
            &api.owner,
        )
        .await;
    assert_ne!(other["data"]["group_run_id"], gr.as_str());
    assert_eq!(jobs(&api).await, 2);
    let run = api.get(&gr).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["rate_date"], "2026-11-30");
    assert_eq!(run["pairs"], json!([]));
    assert_eq!(run["sources"].as_array().unwrap().len(), 2);
    assert_eq!(api.list("").await["meta"]["total"], 2);
    for bad in [
        json!({}),
        json!({"rate_date": "30/11/2026"}),
        json!({"rate_date": "2026-11-30", "pairs": [{"base_ref": "USD", "quote_ref": "USD"}]}),
        json!([1]),
    ] {
        let (s, r) = api.call(Method::POST, "", Some(bad), &api.owner).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    }
}

/// A WF-21 case straight in the table (engine tests open real ones).
async fn case(api: &Api, entity: &str) -> String {
    sqlx::query_scalar(
        "WITH gr AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash, status, finished_at)
                     VALUES ($1::uuid, 'wf21_fx_rates', '{}', repeat('c', 64), 'succeeded', now()) RETURNING id),
              rr AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                     SELECT $1::uuid, connection_id, 'wf21_fx_rates' FROM group_entities WHERE id = $2::uuid
                     RETURNING id)
         INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref, reason,
             read_run_id, evidence)
         SELECT $1::uuid, 'wf21_fx_rates', gr.id, $2::uuid, 'fx:EUR/KES:2026-11-30', 'fx_rate_differs', rr.id,
                '{\"summary\": \"EUR/KES · 2026-11-30\"}'
         FROM gr, rr RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(entity)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf21_other_workspace_refused(pool: PgPool) {
    let (api, ids) = w(pool).await;
    let (_, r) = api
        .call(
            Method::POST,
            "",
            Some(json!({"rate_date": "2026-11-30"})),
            &api.owner,
        )
        .await;
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let tol = api.with_base("/group/fx-tolerances");
    tol.call(Method::POST, "", Some(tolerances()), &api.owner)
        .await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{gr}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["data"], json!([]));
    assert_eq!(
        other.with_base("/group/fx-tolerances").list("").await["data"],
        json!([])
    );
    // a viewer reads and runs; tolerances need integration.manage
    let clerk = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "c@x.io",
        &["integration.view"],
    )
    .await;
    let (s, _) = api.call(Method::GET, &format!("/{gr}"), None, &clerk).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = tol.call(Method::GET, "", None, &clerk).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = tol.call(Method::POST, "", Some(tolerances()), &clerk).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let nobody = member_with(&api.app, &api.pool, &api.ws, "n@x.io", &[]).await;
    let (s, _) = api
        .call(
            Method::POST,
            "",
            Some(json!({"rate_date": "2026-11-30"})),
            &nobody,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // WF-21 cases show to integration.view, titled by their pair and date; never to eve
    let cid = case(&api, id(&ids, "Retail")).await;
    let cases = api.with_base("");
    let (s, r) = cases
        .call(
            Method::GET,
            "/review-cases?workflow_key=wf21_fx_rates",
            None,
            &clerk,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["data"][0]["id"], cid.as_str());
    assert_eq!(r["data"][0]["title"], "EUR/KES · 2026-11-30");
    let (s, _) = other
        .with_base("")
        .call(
            Method::GET,
            &format!("/review-cases/{cid}"),
            None,
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
