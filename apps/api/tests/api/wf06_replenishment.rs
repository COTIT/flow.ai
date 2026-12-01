//! WF-06 routes (contracts §11.10): list, scan, submit, acknowledge; approve/reject through the
//! approvals routes; permission and cross-workspace refusal per route (K11).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::common::{Api, member_with, send_raw};

struct Seed {
    pair: String,
    draft: String,
    blocked: String,
}

/// A WF-06 pair with one read run, a draft proposal (rule 1, 3 × 1.335 EUR) and a blocked one
/// (rule 2, NetSuite on order 7).
async fn seed(api: &Api) -> Seed {
    let p = &api.pool;
    let (pair, conn): (Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'odoo', 'o', '{}', id FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'netsuite', 'n', '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf06_replenish', s.id, t.id, '{}', u.id, 'active'
         FROM s, t, u RETURNING id, source_connection_id",
    )
    .bind(&api.ws)
    .fetch_one(p)
    .await
    .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1::uuid, $2, 'wf06_replenish', 'succeeded', now()) RETURNING id",
    )
    .bind(&api.ws)
    .bind(conn)
    .fetch_one(p)
    .await
    .unwrap();
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref, product_ref,
             location_ref, supplier_ref, qty, uom_ref, unit_price, currency_ref, est_cost, rationale,
             status, blocked_reasons)
         VALUES ($1::uuid, $2, 'odoo:c:stock.warehouse.orderpoint:1', 'odoo:c:product.product:3',
                 'odoo:c:stock.location:5', 'odoo:c:res.partner:8', 3, 'odoo:c:uom.uom:1', 1.335,
                 'EUR', 4.01, $3, 'draft', '{}'),
                ($1::uuid, $2, 'odoo:c:stock.warehouse.orderpoint:2', 'odoo:c:product.product:4',
                 'odoo:c:stock.location:5', NULL, 5, 'odoo:c:uom.uom:1', NULL, NULL, NULL,
                 $3 || '{\"netsuite_on_order\":\"7\"}', 'blocked',
                 '{netsuite_on_order_unacknowledged}')
         RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(json!({
        "min": "10.0", "max": "20.0", "forecast": "0.0", "in_progress": "0", "qty_to_order": "3",
        "read_run_ids": [rr],
        "labels": {"product": "Verzo Maize 50kg", "location": "WH/Stock", "supplier": "Verzo Vendor One", "uom": "Units"}
    }))
    .fetch_all(p)
    .await
    .unwrap();
    Seed {
        pair: pair.to_string(),
        draft: ids[0].to_string(),
        blocked: ids[1].to_string(),
    }
}

async fn post(
    api: &Api,
    token: &str,
    path: &str,
    body: Option<Value>,
    key: &str,
) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{}{path}", api.ws);
    let (st, bytes) = send_raw(
        &api.app,
        Method::POST,
        &uri,
        body,
        Some(token),
        &[("Idempotency-Key", key)],
    )
    .await;
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn submitter(api: &Api) -> String {
    member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "sam@example.com",
        &["integration.approve", "integration.view"],
    )
    .await
}

#[sqlx::test]
async fn wf06_list_shows_calculation_and_estimate(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(Method::GET, "/workflows/replenishment", None, &api.owner)
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"].as_array().unwrap().len(), 2);
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/replenishment?status=draft&pair={}", s.pair),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let row = &body["data"][0];
    // the screen names the system the rule lives in
    assert_eq!(row["source_provider"], "odoo");
    assert_eq!(row["id"], s.draft.as_str());
    assert_eq!(row["qty"], "3");
    assert_eq!(row["unit_price"], "1.335");
    assert_eq!(row["est_cost"], "4.01");
    assert_eq!(row["product_label"], "Verzo Maize 50kg");
    assert_eq!(row["supplier_label"], "Verzo Vendor One");
    assert_eq!(row["uom_label"], "Units");
    assert_eq!(row["rationale"]["qty_to_order"], "3");
    assert!(row["as_of"].is_string());
    assert_eq!(row["execution"], Value::Null);
    assert_eq!(body["meta"]["total"], 1);
    for q in ["status=paused", "pair=nope"] {
        let (st, _) = api
            .call(
                Method::GET,
                &format!("/workflows/replenishment?{q}"),
                None,
                &api.owner,
            )
            .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{q}");
    }
}

#[sqlx::test]
async fn wf06_scan_queues_job(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = post(
        &api,
        &api.owner,
        "/workflows/replenishment/scan",
        Some(json!({"pair_id": s.pair})),
        "k1",
    )
    .await;
    assert_eq!(
        (st, body["message"].as_str()),
        (StatusCode::ACCEPTED, Some("ok"))
    );
    let (st, _) = post(
        &api,
        &api.owner,
        "/workflows/replenishment/scan",
        Some(json!({"pair_id": s.pair})),
        "k2",
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf06_scan'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(n, 1, "deduped while queued");
    let (st, _) = post(
        &api,
        &api.owner,
        "/workflows/replenishment/scan",
        Some(json!({})),
        "k3",
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, _) = post(
        &api,
        &api.owner,
        "/workflows/replenishment/scan",
        Some(json!({"pair_id": Uuid::now_v7()})),
        "k4",
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn wf06_submit_approve_executes(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let sam = submitter(&api).await;
    let path = format!("/workflows/replenishment/{}/submit", s.draft);
    let (st, body) = post(&api, &sam, &path, None, "s1").await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let req = body["data"]["approval_request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (st, again) = post(&api, &sam, &path, None, "s1").await;
    assert_eq!((st, &again), (StatusCode::CREATED, &body), "replay");
    let (st, body) = post(&api, &sam, &path, None, "s2").await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("proposal_state_changed"))
    );
    // the request: amount = SQL estimate in minor units, approve permission, four eyes
    let (st, r) = api
        .call(
            Method::GET,
            &format!("/approvals/requests/{req}"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let fp = r["data"]["fingerprint"].as_str().unwrap().to_owned();
    let amount: (i64, String) = sqlx::query_as(
        "SELECT amount_minor, required_permission FROM approval_requests WHERE id = $1::uuid",
    )
    .bind(&req)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(amount, (401, "integration.approve".into()));
    let approve = format!("/approvals/requests/{req}/approve");
    let (st, body) = post(&api, &sam, &approve, Some(json!({"fingerprint": fp})), "a1").await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("four_eyes_required"))
    );
    let (st, body) = post(
        &api,
        &api.owner,
        &approve,
        Some(json!({"fingerprint": fp})),
        "a2",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (_, body) = api
        .call(
            Method::GET,
            "/workflows/replenishment?status=executing",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(body["data"][0]["id"], s.draft.as_str());
    assert_eq!(body["data"][0]["execution"]["status"], "queued");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf06_execute'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[sqlx::test]
async fn wf06_reject_or_return_rejects_proposal(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let sam = submitter(&api).await;
    let (_, body) = post(
        &api,
        &sam,
        &format!("/workflows/replenishment/{}/submit", s.draft),
        None,
        "s1",
    )
    .await;
    let req = body["data"]["approval_request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (_, r) = api
        .call(
            Method::GET,
            &format!("/approvals/requests/{req}"),
            None,
            &api.owner,
        )
        .await;
    let fp = r["data"]["fingerprint"].as_str().unwrap().to_owned();
    let (st, body) = post(
        &api,
        &api.owner,
        &format!("/approvals/requests/{req}/return"),
        Some(json!({"fingerprint": fp, "comment": "wrong vendor"})),
        "r1",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (_, body) = api
        .call(
            Method::GET,
            "/workflows/replenishment?status=rejected",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(body["data"][0]["id"], s.draft.as_str());
    // Q3: no resubmit; the next scan proposes again
    let (st, body) = post(
        &api,
        &sam,
        &format!("/approvals/requests/{req}/resubmit"),
        Some(json!({})),
        "r2",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("approval_not_resubmittable"))
    );
}

#[sqlx::test]
async fn wf06_acknowledge_clears_on_order_block(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let path = format!("/workflows/replenishment/{}/acknowledge", s.blocked);
    let (st, _) = post(&api, &api.owner, &path, Some(json!({})), "k0").await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, body) = post(
        &api,
        &api.owner,
        &path,
        Some(json!({"reason": "PO is for the other site"})),
        "k1",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "draft");
    assert_eq!(body["data"]["blocked_reasons"], json!([]));
    assert_eq!(body["data"]["netsuite_on_order"], "7");
    assert_eq!(
        body["data"]["acknowledged_reason"],
        "PO is for the other site"
    );
    let (st, body) = post(
        &api,
        &api.owner,
        &path,
        Some(json!({"reason": "again"})),
        "k2",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("proposal_state_changed"))
    );
}

#[sqlx::test]
async fn wf06_permission_denied_submit_and_approve(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let viewer = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "vic@example.com",
        &["integration.view"],
    )
    .await;
    let (st, _) = api
        .call(Method::GET, "/workflows/replenishment", None, &viewer)
        .await;
    assert_eq!(st, StatusCode::OK);
    for (path, body) in [
        (
            "/workflows/replenishment/scan".to_owned(),
            Some(json!({"pair_id": s.pair})),
        ),
        (format!("/workflows/replenishment/{}/submit", s.draft), None),
        (
            format!("/workflows/replenishment/{}/acknowledge", s.blocked),
            Some(json!({"reason": "x"})),
        ),
    ] {
        let (st, _) = post(&api, &viewer, &path, body, "v1").await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{path}");
    }
    let nobody = member_with(&api.app, &api.pool, &api.ws, "nob@example.com", &[]).await;
    let (st, _) = api
        .call(Method::GET, "/workflows/replenishment", None, &nobody)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf06_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    for (path, body) in [
        (
            "/workflows/replenishment/scan".to_owned(),
            Some(json!({"pair_id": s.pair})),
        ),
        (format!("/workflows/replenishment/{}/submit", s.draft), None),
        (
            format!("/workflows/replenishment/{}/acknowledge", s.blocked),
            Some(json!({"reason": "x"})),
        ),
    ] {
        let (st, _) = post(&other, &other.owner, &path, body, "e1").await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{path}");
    }
    let (st, body) = other
        .call(Method::GET, "/workflows/replenishment", None, &other.owner)
        .await;
    assert_eq!(
        (st, body["data"].as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );
    let (st, body) = other
        .call(
            Method::GET,
            &format!("/workflows/replenishment?pair={}", s.pair),
            None,
            &other.owner,
        )
        .await;
    assert_eq!(
        (st, body["data"].as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );
    // untouched
    let st: String =
        sqlx::query_scalar("SELECT status FROM replenish_proposals WHERE id = $1::uuid")
            .bind(&s.draft)
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(st, "draft");
}

#[sqlx::test]
async fn wf06_pair_create_accepts_key(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (src, tgt): (Uuid, Uuid) = sqlx::query_as(
        "SELECT source_connection_id, target_connection_id FROM integration_pairs WHERE id = $1::uuid",
    )
    .bind(&s.pair)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM replenish_proposals")
        .execute(&api.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ext_read_runs")
        .execute(&api.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM integration_pairs")
        .execute(&api.pool)
        .await
        .unwrap();
    let (st, body) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            Some(json!({"workflow_key": "wf06_replenish", "source_connection_id": src, "target_connection_id": tgt})),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let (st, _) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            // An unknown key (wf07_custom became valid with WF-07).
            Some(json!({"workflow_key": "wf99_unknown", "source_connection_id": src, "target_connection_id": tgt})),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}
