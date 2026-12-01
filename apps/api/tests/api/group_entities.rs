//! /v1/workspace/{ws}/group/entities (contracts §16.4, §16.11): Y1 registry full replace, scope
//! rules per provider, counterparties, `entity_in_use`, permissions and cross-workspace 404.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::{Api, member_with};

/// A connection of `provider` with `config` in the api's workspace.
pub async fn connection(api: &Api, provider: &str, config: Value) -> String {
    sqlx::query_scalar(
        "INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
         SELECT $1::uuid, $2, $2, $3, created_by_user_id, 'active' FROM workspaces WHERE id = $1::uuid
         RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(provider)
    .bind(config)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

fn ent(conn: &str, scope: &str, name: &str) -> Value {
    json!({"connection_id": conn, "scope_ref": scope, "legal_name": name, "functional_currency_ref": "USD"})
}

async fn save(api: &Api, entities: Vec<Value>) -> (StatusCode, Value) {
    api.call(
        Method::POST,
        "",
        Some(json!({ "entities": entities })),
        &api.owner,
    )
    .await
}

async fn ids(api: &Api) -> Vec<(String, String)> {
    let list = api.list("").await;
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["scope_ref"].as_str().unwrap().to_owned(),
                e["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[sqlx::test]
async fn entities_full_replace_and_scope_rules(pool: PgPool) {
    let api = Api::new(pool, "/group/entities").await;
    let odoo = connection(&api, "odoo", json!({})).await;
    let ern = connection(&api, "erpnext", json!({"company": "Ruaha Ltd"})).await;
    let (s, b) = save(
        &api,
        vec![
            ent(&odoo, "1", "HQ"),
            ent(&odoo, "2", "Mfg"),
            ent(&ern, "Ruaha Ltd", "Regional"),
        ],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let list = api.list("").await;
    assert_eq!(list["data"].as_array().unwrap().len(), 3);
    let hq = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["scope_ref"] == "1")
        .unwrap();
    assert_eq!(hq["provider"], "odoo");
    assert_eq!(hq["status"], "active");
    // scope_ref per provider: Odoo digits, ERPNext = connection company
    let (s, b) = save(
        &api,
        vec![ent(&odoo, "HQ", "x"), ent(&ern, "Other Ltd", "y")],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["entities.0.scope_ref"].is_array(), "{b}");
    assert!(b["errors"]["entities.1.scope_ref"].is_array(), "{b}");
    // duplicates in one body
    let (s, _) = save(&api, vec![ent(&odoo, "1", "a"), ent(&odoo, "1", "b")]).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // replace keeps ids by (connection, scope), drops absent ones, can pause
    let before = ids(&api).await;
    let mut paused = ent(&odoo, "1", "HQ Inc");
    paused["status"] = json!("paused");
    let (s, _) = save(&api, vec![paused, ent(&odoo, "2", "Mfg")]).await;
    assert_eq!(s, StatusCode::OK);
    let after = ids(&api).await;
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|a| before.contains(a)), "ids kept");
    let list = api.list("").await;
    let hq = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["scope_ref"] == "1")
        .unwrap()
        .clone();
    assert_eq!(hq["status"], "paused");
    assert_eq!(hq["legal_name"], "HQ Inc");
}

#[sqlx::test]
async fn entity_with_history_is_in_use(pool: PgPool) {
    let api = Api::new(pool, "/group/entities").await;
    let odoo = connection(&api, "odoo", json!({})).await;
    save(&api, vec![ent(&odoo, "1", "HQ"), ent(&odoo, "2", "Mfg")]).await;
    let all = ids(&api).await;
    sqlx::query(
        "WITH g AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash, status, finished_at)
                    VALUES ($1::uuid, 'wf09_ic_recon', '{}', repeat('a', 64), 'succeeded', now())
                    RETURNING id)
         INSERT INTO group_run_sources (workspace_id, group_run_id, entity_id, status, reason)
         SELECT $1::uuid, g.id, $2::uuid, 'skipped', 'entity_paused' FROM g",
    )
    .bind(&api.ws)
    .bind(&all.iter().find(|(s, _)| s == "1").unwrap().1)
    .execute(&api.pool)
    .await
    .unwrap();
    let (s, b) = save(&api, vec![ent(&odoo, "2", "Mfg")]).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "entity_in_use");
    assert_eq!(ids(&api).await.len(), 2, "nothing changed");
}

#[sqlx::test]
async fn counterparties_replace_and_rules(pool: PgPool) {
    let api = Api::new(pool, "/group/entities").await;
    let odoo = connection(&api, "odoo", json!({})).await;
    save(&api, vec![ent(&odoo, "1", "HQ"), ent(&odoo, "2", "Mfg")]).await;
    let all = ids(&api).await;
    let (a, b) = (&all[0].1, &all[1].1);
    let path = format!("/{a}/counterparties");
    let body = json!({"counterparties": [{"counterparty_entity_id": b, "partner_ext_id": "7",
        "receivable_account_ref": "121", "payable_account_ref": null}]});
    let (s, r) = api.call(Method::POST, &path, Some(body), &api.owner).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (s, r) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(r["data"][0]["partner_ext_id"], "7");
    assert_eq!(r["data"][0]["receivable_account_ref"], "121");
    assert_eq!(r["data"][0]["payable_account_ref"], Value::Null);
    // itself, unknown entity, and missing partner are refused
    for bad in [
        json!({"counterparty_entity_id": a, "partner_ext_id": "7"}),
        json!({"counterparty_entity_id": uuid::Uuid::now_v7(), "partner_ext_id": "7"}),
        json!({"counterparty_entity_id": b}),
    ] {
        let (s, r) = api
            .call(
                Method::POST,
                &path,
                Some(json!({"counterparties": [bad]})),
                &api.owner,
            )
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    }
    // empty replace clears
    let (s, _) = api
        .call(
            Method::POST,
            &path,
            Some(json!({"counterparties": []})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, r) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(r["data"], json!([]));
}

#[sqlx::test]
async fn group_entities_permissions_and_other_workspace(pool: PgPool) {
    let api = Api::new(pool, "/group/entities").await;
    let odoo = connection(&api, "odoo", json!({})).await;
    save(&api, vec![ent(&odoo, "1", "HQ")]).await;
    let a = ids(&api).await[0].1.clone();
    let viewer = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "v@x.io",
        &["integration.view"],
    )
    .await;
    let (s, _) = api.call(Method::GET, "", None, &viewer).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api
        .call(Method::POST, "", Some(json!({"entities": []})), &viewer)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // another workspace: its owner sees nothing of ours and cannot touch our entity
    let other = api.as_new_owner("eve@example.com", "evil").await;
    assert_eq!(other.list("").await["data"], json!([]));
    let path = format!("/{a}/counterparties");
    let (s, _) = other.call(Method::GET, &path, None, &other.owner).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(
            Method::POST,
            &path,
            Some(json!({"counterparties": []})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // our connection in their body is refused
    let (s, _) = other
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [ent(&odoo, "1", "x")]})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}
