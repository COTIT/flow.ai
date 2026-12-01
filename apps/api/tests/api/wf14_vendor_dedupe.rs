//! /v1/workspace/{ws}/workflows/vendor-dedupe/runs (contracts §16.11): 202 + one live run per
//! workspace, sources per entity (paused / Office skipped), vendor scan route, permissions and
//! cross-workspace 404. Reads, SQL suggestions and duplicate cases are covered by the engine
//! tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

/// An Odoo company, an ERPNext company and an Office entity; returns entity ids by name.
async fn w(pool: PgPool) -> (Api, Vec<(String, String)>) {
    let api = Api::new(pool, "/workflows/vendor-dedupe/runs").await;
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let erp = connection(&api, "erpnext", json!({"company": "Dist"})).await;
    let office = connection(&api, "office", json!({})).await;
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [ent(&odoo, "1", "Retail"), ent(&erp, "Dist", "Distribution"), ent(&office, "office", "Shops")]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let list = reg.list("").await;
    let ids = list["data"]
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

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf14_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf14_run_created_once_and_readable_while_running(pool: PgPool) {
    let (api, ids) = w(pool).await;
    sqlx::query("UPDATE group_entities SET status = 'paused' WHERE legal_name = 'Distribution'")
        .execute(&api.pool)
        .await
        .unwrap();
    let (s, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (s, again) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_eq!(
        again["data"]["group_run_id"],
        id.as_str(),
        "same running run"
    );
    assert_eq!(jobs(&api).await, 1);
    let run = api.get(&id).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["candidates"], json!([]));
    assert_eq!(run["suggested_links"], 0);
    let reason = |name: &str| {
        let eid = &ids.iter().find(|(n, _)| n == name).unwrap().1;
        run["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["entity_id"] == eid.as_str())
            .unwrap()
            .clone()
    };
    assert_eq!(reason("Retail")["status"], "running");
    assert_eq!(reason("Distribution")["reason"], "entity_paused");
    assert_eq!(reason("Shops")["reason"], "not_supported");
    let list = api.list("").await;
    assert_eq!(list["data"][0]["group_run_id"], id.as_str());
    assert_eq!(list["data"][0]["candidates"], 0);
    // the body is an object or nothing else
    let (s, _) = api
        .call(Method::POST, "", Some(json!([1])), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf14_vendor_scan_route_starts_a_run(pool: PgPool) {
    let (api, _) = w(pool).await;
    let parties = api.with_base("/group/parties");
    let (s, r) = parties
        .call(
            Method::POST,
            "/scan",
            Some(json!({"kind": "vendor"})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    assert_eq!(jobs(&api).await, 1);
    let (s, _) = parties
        .call(
            Method::POST,
            "/scan",
            Some(json!({"kind": "item"})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf14_no_entities_run_finished_failed(pool: PgPool) {
    let api = Api::new(pool, "/workflows/vendor-dedupe/runs").await;
    let (s, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let run = api.get(r["data"]["group_run_id"].as_str().unwrap()).await;
    assert_eq!(run["status"], "failed");
    assert_eq!(jobs(&api).await, 0);
}

#[sqlx::test]
async fn wf14_other_workspace_refused(pool: PgPool) {
    let (api, _) = w(pool).await;
    let (_, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{id}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["data"], json!([]));
    // eve's own run reads only eve's (empty) group
    let (s, r) = other
        .call(Method::POST, "", Some(json!({})), &other.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_ne!(r["data"]["group_run_id"], id.as_str());
    let mine = other.get(r["data"]["group_run_id"].as_str().unwrap()).await;
    assert_eq!(mine["sources"], json!([]));
    // a member without integration.view is refused
    let nobody = member_with(&api.app, &api.pool, &api.ws, "n@x.io", &[]).await;
    let (s, _) = api
        .call(Method::GET, &format!("/{id}"), None, &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = api.call(Method::POST, "", Some(json!({})), &nobody).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
