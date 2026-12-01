//! /v1/workspace/{ws}/workflows/dispatch (contracts §14): submit rules, four-eyes approval into an
//! execution, reject, list filters, pair setup, and cross-workspace 404 on every route. The Odoo
//! read itself is covered by the engine tests against the fake Odoo.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::common::{Api, member_with, send, send_raw};

const APPROVE: &[&str] = &["integration.approve", "integration.view"];
const VIEW: &[&str] = &["integration.view"];

/// Ada's workspace with an active single-ERP dispatch pair and a `proposed` plan for S00042
/// (80 ordered, 56 now, 24 later; options split + wait).
struct W {
    api: Api,
    pair: String,
    plan: String,
}

async fn w(pool: PgPool) -> W {
    let api = Api::new(pool, "/workflows/dispatch").await;
    let (pair, plan): (String, String) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT $1::uuid, 'odoo', 'o', '{}', id, 'active' FROM u RETURNING id),
              p AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                        target_connection_id, config, created_by, status)
                    SELECT $1::uuid, 'wf08_dispatch', c.id, c.id, '{}', u.id, 'active' FROM c, u
                    RETURNING id, source_connection_id),
              r AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
                    SELECT $1::uuid, p.source_connection_id, 'wf08_dispatch', 'succeeded', now() FROM p
                    RETURNING id),
              d AS (INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, picking_ref,
                        picking_name, read_run_id, options)
                    SELECT $1::uuid, p.id, 'odoo:c:sale.order:42', 'S00042', 'odoo:c:stock.picking:12',
                        'WH/OUT/00012', r.id, '{split,wait}' FROM p, r RETURNING id, pair_id),
              l AS (INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref,
                        product_label, uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty,
                        backorder_qty, expected_at)
                    SELECT $1::uuid, d.id, 'odoo:c:stock.move:100', 'odoo:c:product.product:9', 'Widget',
                        'Units', 80, 0, 56, 56, 24, '2026-12-03 08:00+00' FROM d)
         SELECT d.pair_id::text, d.id::text FROM d",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    W { api, pair, plan }
}

impl W {
    async fn submit(&self, who: &str, option: &str, key: Option<&str>) -> (StatusCode, Value) {
        let uri = format!(
            "/v1/workspace/{}/workflows/dispatch/{}/submit",
            self.api.ws, self.plan
        );
        let headers: Vec<(&str, &str)> = key.map(|k| ("idempotency-key", k)).into_iter().collect();
        let (s, b) = send_raw(
            &self.api.app,
            Method::POST,
            &uri,
            Some(json!({"option": option})),
            Some(who),
            &headers,
        )
        .await;
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn decide(&self, who: &str, action: &str) -> (StatusCode, Value) {
        let (_, req) = self
            .api
            .call(Method::GET, &format!("/{}", self.plan), None, who)
            .await;
        let id = req["data"]["approval_request_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let fp: String =
            sqlx::query_scalar("SELECT fingerprint FROM approval_requests WHERE id = $1::uuid")
                .bind(&id)
                .fetch_one(&self.api.pool)
                .await
                .unwrap();
        let uri = format!(
            "/v1/workspace/{}/approvals/requests/{id}/{action}",
            self.api.ws
        );
        send(
            &self.api.app,
            Method::POST,
            &uri,
            Some(json!({"fingerprint": fp, "comment": "no"})),
            Some(who),
        )
        .await
    }

    async fn status(&self) -> String {
        sqlx::query_scalar("SELECT status FROM dispatch_plans WHERE id = $1::uuid")
            .bind(&self.plan)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn wf08_split_needs_another_persons_approval(pool: PgPool) {
    let w = w(pool).await;
    let rita = member_with(&w.api.app, &w.api.pool, &w.api.ws, "rita@example.com", VIEW).await;
    let bea = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "bea@example.com",
        APPROVE,
    )
    .await;
    let (s, b) = w.submit(&rita, "split", Some("k1")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "pending_approval");
    assert_eq!(b["data"]["summary"]["ship_now_qty"], "56");
    assert_eq!(b["data"]["summary"]["backorder_qty"], "24");
    // Replay answers the same, no second request.
    let (s2, b2) = w.submit(&rita, "split", Some("k1")).await;
    assert_eq!((s2, &b2), (StatusCode::OK, &b));
    // Requester can't approve their own; a view-only member can't approve at all.
    let (s, b) = w.decide(&rita, "approve").await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    assert_eq!(b["code"], "four_eyes_required");
    let (s, b) = w.decide(&bea, "approve").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(w.status().await, "executing");
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf08_execute'")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
}

#[sqlx::test]
async fn wf08_reject_marks_plan_rejected_and_no_resubmit(pool: PgPool) {
    let w = w(pool).await;
    let bea = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "bea@example.com",
        APPROVE,
    )
    .await;
    assert_eq!(
        w.submit(&w.api.owner, "split", None).await.0,
        StatusCode::OK
    );
    let (s, b) = w.decide(&bea, "reject").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(w.status().await, "rejected");
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    let uri = format!(
        "/v1/workspace/{}/approvals/requests/{id}/resubmit",
        w.api.ws
    );
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(json!({})),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "approval_not_resubmittable");
}

#[sqlx::test]
async fn wf08_wait_needs_no_approval(pool: PgPool) {
    let w = w(pool).await;
    let (s, b) = w.submit(&w.api.owner, "wait", None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "waiting");
    assert_eq!(b["data"]["approval_request_id"], Value::Null);
    // A closed plan can't be submitted again.
    let (s, b) = w.submit(&w.api.owner, "split", None).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (StatusCode::CONFLICT, Some("dispatch_plan_changed"))
    );
}

#[sqlx::test]
async fn wf08_option_rules(pool: PgPool) {
    let w = w(pool).await;
    let (s, b) = w.submit(&w.api.owner, "ship_all", None).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("dispatch_option_unavailable")
        )
    );
    let (s, b) = w.submit(&w.api.owner, "ship_some", None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["option"].is_array(), "{b}");
    // Nobody else may approve: refused before any request exists.
    let (s, b) = w.submit(&w.api.owner, "split", None).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("no_eligible_approver")
        )
    );
    sqlx::query("UPDATE dispatch_plans SET blocked_reasons = '{picked_lines}', options = '{}' WHERE id = $1::uuid")
        .bind(&w.plan)
        .execute(&w.api.pool)
        .await
        .unwrap();
    let (s, b) = w.submit(&w.api.owner, "wait", None).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("dispatch_blocked"))
    );
}

#[sqlx::test]
async fn wf08_list_and_get(pool: PgPool) {
    let w = w(pool).await;
    let b = w
        .api
        .list(&format!("?pair={}&status=proposed", w.pair))
        .await;
    assert_eq!(b["meta"]["total"], 1);
    assert_eq!(b["data"][0]["order_name"], "S00042");
    assert!(b["data"][0].get("lines").is_none(), "list has no lines");
    let (s, _) = w
        .api
        .call(Method::GET, "?status=shipped", None, &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let d = w.api.get(&w.plan).await;
    assert_eq!(d["lines"][0]["free_now_qty"], "56");
    assert_eq!(d["options"], json!(["split", "wait"]));
    assert_eq!(d["tz"], "UTC");
}

#[sqlx::test]
async fn wf08_view_needed(pool: PgPool) {
    let w = w(pool).await;
    let bob = member_with(&w.api.app, &w.api.pool, &w.api.ws, "bob@example.com", &[]).await;
    for (m, path, body) in [
        (Method::GET, String::new(), None),
        (Method::GET, format!("/{}", w.plan), None),
        (
            Method::POST,
            "/checks".to_owned(),
            Some(json!({"pair_id": w.pair, "order": "S1"})),
        ),
        (
            Method::POST,
            format!("/{}/submit", w.plan),
            Some(json!({"option": "wait"})),
        ),
    ] {
        let (s, _) = w.api.call(m.clone(), &path, body, &bob).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{m} {path}");
    }
}

#[sqlx::test]
async fn wf08_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let eve = w.api.as_new_owner("eve@example.com", "evil").await;
    // Another workspace's plan and pair through Eve's own workspace: 404, nothing changes.
    for (m, path, body) in [
        (Method::GET, format!("/{}", w.plan), None),
        (
            Method::POST,
            format!("/{}/submit", w.plan),
            Some(json!({"option": "wait"})),
        ),
        (
            Method::POST,
            "/checks".to_owned(),
            Some(json!({"pair_id": w.pair, "order": "S00042"})),
        ),
    ] {
        let (s, b) = eve.call(m.clone(), &path, body, &eve.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{m} {path}: {b}");
    }
    let b = eve.list("").await;
    assert_eq!(b["meta"]["total"], 0);
    // Eve calling Ada's workspace directly.
    let (s, _) = w.api.call(Method::GET, "", None, &eve.owner).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(w.status().await, "proposed");
    let _ = Uuid::nil();
}

#[sqlx::test]
async fn wf08_pair_create_source_only(pool: PgPool) {
    let w = w(pool).await;
    let conn: String = sqlx::query_scalar(
        "INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
         SELECT $1::uuid, 'odoo', 'o2', '{}', created_by_user_id FROM workspaces WHERE id = $1::uuid
         RETURNING id::text",
    )
    .bind(&w.api.ws)
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    let uri = format!("/v1/workspace/{}/integrations/pairs", w.api.ws);
    let body = json!({"workflow_key": "wf08_dispatch", "source_connection_id": conn});
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(body.clone()),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let target: String = sqlx::query_scalar(
        "SELECT target_connection_id::text FROM integration_pairs WHERE source_connection_id = $1::uuid",
    )
    .bind(&conn)
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    assert_eq!(target, conn, "single-ERP pair: target = source");
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(body),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(
        s,
        StatusCode::UNPROCESSABLE_ENTITY,
        "one dispatch pair per connection: {b}"
    );
    let with_target = json!({"workflow_key": "wf08_dispatch", "source_connection_id": conn,
                             "target_connection_id": conn});
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(with_target),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["target_connection_id"].is_array(), "{b}");
}

#[sqlx::test]
async fn wf08_pair_on_netsuite_is_single_erp_office_refused(pool: PgPool) {
    let w = w(pool).await;
    let uri = format!("/v1/workspace/{}/integrations/pairs", w.api.ws);
    for (provider, want) in [
        ("netsuite", StatusCode::CREATED),
        ("office", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let conn: String = sqlx::query_scalar(
            "INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
             SELECT $1::uuid, $2, $2, '{}', created_by_user_id FROM workspaces WHERE id = $1::uuid
             RETURNING id::text",
        )
        .bind(&w.api.ws)
        .bind(provider)
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
        let body = json!({"workflow_key": "wf08_dispatch", "source_connection_id": conn});
        let (s, b) = send(
            &w.api.app,
            Method::POST,
            &uri,
            Some(body),
            Some(&w.api.owner),
        )
        .await;
        assert_eq!(s, want, "{provider}: {b}");
    }
}

#[sqlx::test]
async fn wf08_paused_pair_refused_before_reading_odoo(pool: PgPool) {
    let w = w(pool).await;
    sqlx::query("UPDATE integration_pairs SET status = 'paused', paused_reason = 'manual' WHERE id = $1::uuid")
        .bind(&w.pair)
        .execute(&w.api.pool)
        .await
        .unwrap();
    let (s, b) = w
        .api
        .call(
            Method::POST,
            "/checks",
            Some(json!({"pair_id": w.pair, "order": "S00042"})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "pair_not_active");
}
