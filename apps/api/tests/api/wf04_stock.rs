//! WF-04 routes (contracts §11.8): stock scopes get/save, run now, checks list/get; review cases
//! of `wf04_stock` through the WF-02 routes; permission and cross-workspace refusal (K11).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::common::{Api, member_with, send_raw};

struct Seed {
    pair: String,
    scope: Uuid,
    check: String,
    case: String,
    read_run: String,
}

/// A WF-04 pair: product 9 ↔ item 20, scope Odoo 8 ↔ NetSuite 3, one done check with a
/// discrepancy (12 vs 9) and one open case.
async fn seed(api: &Api) -> Seed {
    let p = &api.pool;
    let (pair, conn, user): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'odoo', 'o', '{}', id FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'netsuite', 'n', '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf04_stock', s.id, t.id,
                '{\"stock_freshness_minutes\":60,\"stock_threshold\":\"0\"}', u.id, 'active'
         FROM s, t, u RETURNING id, source_connection_id, created_by",
    )
    .bind(&api.ws)
    .fetch_one(p)
    .await
    .unwrap();
    let map: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id,
             source_label, created_by) VALUES ($1::uuid, $2, 'product', '9', '20', 'Maize 50kg', $3)
         RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(user)
    .fetch_one(p)
    .await
    .unwrap();
    let scope: Uuid = sqlx::query_scalar(
        "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
             netsuite_location_id, expected_equal, label)
         VALUES ($1::uuid, $2, '{8}', '3', true, 'Main WH') RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .fetch_one(p)
    .await
    .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1::uuid, $2, 'wf04_stock', 'succeeded', now()) RETURNING id",
    )
    .bind(&api.ws)
    .bind(conn)
    .fetch_one(p)
    .await
    .unwrap();
    let check: Uuid = sqlx::query_scalar(
        "INSERT INTO stock_checks (workspace_id, pair_id, odoo_read_run_id, freshness_minutes, status)
         VALUES ($1::uuid, $2, $3, 60, 'done') RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(rr)
    .fetch_one(p)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO stock_check_lines (workspace_id, check_id, item_map_id, scope_id, odoo_qty,
             netsuite_qty, diff, odoo_fetched_at, netsuite_fetched_at, result)
         VALUES ($1::uuid, $2, $3, $4, 12, 9, 3, now(), now(), 'discrepancy')",
    )
    .bind(&api.ws)
    .bind(check)
    .bind(map)
    .bind(scope)
    .execute(p)
    .await
    .unwrap();
    let case: Uuid = sqlx::query_scalar(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason, read_run_id, evidence)
         VALUES ($1::uuid, 'wf04_stock', $2, $3, 'stock_discrepancy', $4,
                 '{\"record_ids\":[],\"summary\":\"On hand: Odoo 12, NetSuite 9.\"}') RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(format!("stock:{scope}:{map}"))
    .bind(rr)
    .fetch_one(p)
    .await
    .unwrap();
    Seed {
        pair: pair.to_string(),
        scope,
        check: check.to_string(),
        case: case.to_string(),
        read_run: rr.to_string(),
    }
}

async fn post_keyed(
    api: &Api,
    token: &str,
    path: &str,
    body: Value,
    key: &str,
) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{}{path}", api.ws);
    let (st, bytes) = send_raw(
        &api.app,
        Method::POST,
        &uri,
        Some(body),
        Some(token),
        &[("Idempotency-Key", key)],
    )
    .await;
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[sqlx::test]
async fn wf04_scopes_get_and_save(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let path = format!("/integrations/pairs/{}/stock-scopes", s.pair);
    let (st, body) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"],
        json!([{"id": s.scope, "odoo_location_ids": ["8"], "netsuite_location_id": "3",
                "expected_equal": true, "label": "Main WH"}])
    );
    // upsert the existing one, add another
    let save = json!({"scopes": [
        {"odoo_location_ids": ["8", "12"], "netsuite_location_id": "3", "expected_equal": true, "label": "Main"},
        {"odoo_location_ids": ["20"], "netsuite_location_id": "5", "label": "Shop"}]});
    let (st, res) = api.call(Method::POST, &path, Some(save), &api.owner).await;
    assert_eq!((st, res), (StatusCode::OK, json!({"message": "ok"})));
    let (_, body) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(body["data"][0]["id"], json!(s.scope), "same row, upserted");
    assert_eq!(body["data"][0]["odoo_location_ids"], json!(["8", "12"]));
    assert_eq!(body["data"][1]["expected_equal"], false, "D-42 default");
    // the new one (no history) can go again
    let keep = json!({"scopes": [
        {"odoo_location_ids": ["8"], "netsuite_location_id": "3", "expected_equal": true, "label": "Main"}]});
    let (st, _) = api.call(Method::POST, &path, Some(keep), &api.owner).await;
    assert_eq!(st, StatusCode::OK);
    let (_, body) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn wf04_scope_in_use_409(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let path = format!("/integrations/pairs/{}/stock-scopes", s.pair);
    let (st, body) = api
        .call(Method::POST, &path, Some(json!({"scopes": []})), &api.owner)
        .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("scope_in_use"))
    );
    assert_eq!(
        body["message"],
        "This location pair has check history and cannot be removed."
    );
}

#[sqlx::test]
async fn wf04_scopes_422(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let path = format!("/integrations/pairs/{}/stock-scopes", s.pair);
    let bad = json!({"scopes": [
        {"odoo_location_ids": [], "netsuite_location_id": "3", "label": "A"},
        {"odoo_location_ids": ["x1"], "netsuite_location_id": "3", "label": ""},
        {"odoo_location_ids": ["1"], "netsuite_location_id": "a/b", "label": "C"}]});
    let (st, res) = api.call(Method::POST, &path, Some(bad), &api.owner).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    for f in [
        "scopes.0.odoo_location_ids",
        "scopes.1.odoo_location_ids",
        "scopes.1.netsuite_location_id",
        "scopes.1.label",
        "scopes.2.netsuite_location_id",
    ] {
        assert!(res["errors"][f].is_array(), "{f}: {res}");
    }
    let (st, _) = api
        .call(Method::POST, &path, Some(json!({})), &api.owner)
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf04_scopes_manage_only(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    let viewer = member_with(
        &api.app,
        &pool,
        &api.ws,
        "vi@example.com",
        &["integration.view"],
    )
    .await;
    let path = format!("/integrations/pairs/{}/stock-scopes", s.pair);
    let (st, _) = api.call(Method::GET, &path, None, &viewer).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = api
        .call(Method::POST, &path, Some(json!({"scopes": []})), &viewer)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // run now needs view only
    let (st, _) = post_keyed(
        &api,
        &viewer,
        "/workflows/stock-checks",
        json!({"pair_id": s.pair}),
        "v1",
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
}

#[sqlx::test]
async fn wf04_run_now_202_idempotent_and_reuses_running(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    let body = json!({"pair_id": s.pair});
    let (st, a) = post_keyed(
        &api,
        &api.owner,
        "/workflows/stock-checks",
        body.clone(),
        "k1",
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED, "{a}");
    let id = a["data"]["stock_check_id"].as_str().unwrap().to_owned();
    assert_ne!(id, s.check);
    let (st, b) = post_keyed(
        &api,
        &api.owner,
        "/workflows/stock-checks",
        body.clone(),
        "k1",
    )
    .await;
    assert_eq!((st, b), (StatusCode::ACCEPTED, a.clone()), "replayed");
    // a new key while the check still runs: same check, no second job
    let (st, c) = post_keyed(&api, &api.owner, "/workflows/stock-checks", body, "k2").await;
    assert_eq!(
        (st, c["data"]["stock_check_id"].as_str()),
        (StatusCode::ACCEPTED, Some(id.as_str()))
    );
    let jobs: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT dedupe_key, concurrency_key FROM jobs WHERE kind = 'wf04_stock_check'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0].0.as_deref(),
        Some(format!("wf04_stock_check:{}", s.pair).as_str())
    );
    assert!(jobs[0].1.as_deref().unwrap().starts_with("netsuite:"));
    for bad in [
        json!({}),
        json!({"pair_id": "nope"}),
        json!({"pair_id": Uuid::now_v7()}),
    ] {
        let (st, _) = post_keyed(
            &api,
            &api.owner,
            "/workflows/stock-checks",
            bad.clone(),
            "k9",
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{bad}");
    }
}

#[sqlx::test]
async fn wf04_checks_list_and_get(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/stock-checks?pair={}", s.pair),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let row = &body["data"][0];
    assert_eq!(row["id"], s.check.as_str());
    assert_eq!(row["definition"], "on_hand");
    assert_eq!(row["error_category"], Value::Null);
    assert_eq!(
        row["counts"],
        json!({"equal": 0, "within_threshold": 0, "discrepancy": 1, "stale": 0,
               "unit_unmapped": 0, "not_expected_equal": 0, "qty_unknown": 0})
    );
    assert!(row.get("lines").is_none(), "list has no lines");
    assert_eq!(body["meta"]["total"], 1);
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/stock-checks/{}", s.check),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let l = &body["data"]["lines"][0];
    assert_eq!(l["item_label"], "Maize 50kg");
    assert_eq!(l["scope_label"], "Main WH");
    assert_eq!(
        (
            l["odoo_qty"].as_str(),
            l["netsuite_qty"].as_str(),
            l["diff"].as_str()
        ),
        (Some("12"), Some("9"), Some("3"))
    );
    assert_eq!(l["case_id"], s.case.as_str());
    let (_, body) = api
        .call(
            Method::GET,
            &format!("/workflows/stock-checks/{}?result=equal", s.check),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(body["data"]["lines"], json!([]));
    let (st, _) = api
        .call(
            Method::GET,
            &format!("/workflows/stock-checks/{}?result=bogus", s.check),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, _) = api
        .call(
            Method::GET,
            "/workflows/stock-checks?pair=nope",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // a failed check shows its category, never the raw class
    sqlx::query(
        "UPDATE stock_checks SET status = 'failed', error_class = 'permission' WHERE id = $1::uuid",
    )
    .bind(&s.check)
    .execute(&api.pool)
    .await
    .unwrap();
    let (_, body) = api
        .call(
            Method::GET,
            &format!("/workflows/stock-checks/{}", s.check),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(body["data"]["error_category"], "authorization");
}

#[sqlx::test]
async fn wf04_case_decide_explained(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(
            Method::GET,
            "/review-cases?workflow_key=wf04_stock",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["id"], s.case.as_str());
    assert_eq!(body["data"][0]["title"], "Main WH · Maize 50kg");
    let (st, body) = post_keyed(
        &api,
        &api.owner,
        &format!("/review-cases/{}/decide", s.case),
        json!({"decision": "accept", "reason": "Counted twice in Odoo", "snapshot_seen": s.read_run}),
        "d1",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "accepted");
}

#[sqlx::test]
async fn wf04_case_stale_after_new_check_409(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    // a newer check refreshed the case's read run
    let conn: Uuid =
        sqlx::query_scalar("SELECT connection_id FROM ext_read_runs WHERE id = $1::uuid")
            .bind(&s.read_run)
            .fetch_one(&api.pool)
            .await
            .unwrap();
    sqlx::query(
        "WITH r AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                    VALUES ($1::uuid, $2, 'wf04_stock') RETURNING id)
         UPDATE review_cases SET read_run_id = (SELECT id FROM r) WHERE id = $3::uuid",
    )
    .bind(&api.ws)
    .bind(conn)
    .bind(&s.case)
    .execute(&api.pool)
    .await
    .unwrap();
    let (st, body) = post_keyed(
        &api,
        &api.owner,
        &format!("/review-cases/{}/decide", s.case),
        json!({"decision": "request_correction", "reason": "Fix NetSuite", "snapshot_seen": s.read_run}),
        "d1",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("snapshot_stale"))
    );
}

#[sqlx::test]
async fn wf04_pair_create_stock_config(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let ids: Vec<String> = sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid)
         INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
         SELECT $1::uuid, p, p, '{}', u.id FROM u, unnest(ARRAY['odoo','netsuite']) p RETURNING id::text",
    )
    .bind(&api.ws)
    .fetch_all(&pool)
    .await
    .unwrap();
    let body = |cfg: Value| {
        json!({"workflow_key": "wf04_stock", "source_connection_id": ids[0],
               "target_connection_id": ids[1], "config": cfg})
    };
    let (st, res) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            Some(body(
                json!({"stock_freshness_minutes": 0, "stock_threshold": "-1"}),
            )),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        res["errors"]["config.stock_freshness_minutes"].is_array(),
        "{res}"
    );
    assert!(res["errors"]["config.stock_threshold"].is_array(), "{res}");
    let (st, res) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            Some(body(json!({}))),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{res}");
    let cfg: Value = sqlx::query_scalar(
        "SELECT config FROM integration_pairs WHERE workflow_key = 'wf04_stock'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (
            cfg["stock_freshness_minutes"].clone(),
            cfg["stock_threshold"].clone()
        ),
        (json!(60), json!("0"))
    );
}

#[sqlx::test]
async fn wf04_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let scopes = format!("/integrations/pairs/{}/stock-scopes", s.pair);
    for p in [
        scopes.clone(),
        format!("/workflows/stock-checks/{}", s.check),
    ] {
        let (st, _) = other.call(Method::GET, &p, None, &other.owner).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{p}");
    }
    let (st, _) = other
        .call(
            Method::POST,
            &scopes,
            Some(json!({"scopes": []})),
            &other.owner,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = post_keyed(
        &other,
        &other.owner,
        "/workflows/stock-checks",
        json!({"pair_id": s.pair}),
        "x1",
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, body) = other
        .call(Method::GET, "/workflows/stock-checks", None, &other.owner)
        .await;
    assert_eq!(
        (st, body["data"].as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );
    let (st, _) = post_keyed(
        &other,
        &other.owner,
        &format!("/review-cases/{}/decide", s.case),
        json!({"decision": "accept", "reason": "x", "snapshot_seen": s.read_run}),
        "x2",
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // a WF-02 pair id is not a stock pair
    let (st, _) = api
        .call(
            Method::GET,
            &format!("/integrations/pairs/{}/stock-scopes", Uuid::now_v7()),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}
