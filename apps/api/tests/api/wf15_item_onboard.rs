//! /v1/workspace/{ws}/workflows/item-onboarding and /group/entities/{entity}/item-template
//! (contracts §16.10, §16.11): dry-run blocks, templates, submit rules (gate, confirmation,
//! four-eyes), approve fans out one execution per target, cross-workspace 404. ERP creates are
//! covered by the engine tests against the fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::{Api, member_with, send, send_raw};

const APPROVE: &[&str] = &["integration.approve", "integration.view"];

/// Ada's workspace with an Office entity and an ERPNext entity (no template).
struct W {
    api: Api,
    office: String,
    erpnext: String,
}

async fn w(pool: PgPool) -> W {
    let api = Api::new(pool, "/workflows/item-onboarding").await;
    let ids: Vec<(String, String)> = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT id, p, p, '{}', created_by_user_id, 'active' FROM workspaces,
                           unnest(ARRAY['office', 'erpnext']) p
                    WHERE id = $1::uuid RETURNING id, provider, workspace_id, created_by)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT workspace_id, id, CASE provider WHEN 'office' THEN 'office' ELSE 'Acme Ltd' END,
             CASE provider WHEN 'office' THEN 'Own shop' ELSE 'Distribution' END, 'KES', created_by
         FROM c RETURNING id::text, CASE scope_ref WHEN 'office' THEN 'office' ELSE 'erpnext' END",
    )
    .bind(&api.ws)
    .fetch_all(&api.pool)
    .await
    .unwrap();
    let id = |p: &str| ids.iter().find(|(_, pr)| pr == p).unwrap().0.clone();
    W {
        office: id("office"),
        erpnext: id("erpnext"),
        api,
    }
}

impl W {
    async fn create(&self, who: &str, entities: &[&str]) -> (StatusCode, Value) {
        self.api
            .call(
                Method::POST,
                "",
                Some(
                    json!({"label": "Maize flour 2 kg", "fields": {"code": "MF-2KG"},
                            "target_entity_ids": entities}),
                ),
                who,
            )
            .await
    }

    async fn submit(
        &self,
        who: &str,
        id: &str,
        entities: &[&str],
        key: &str,
    ) -> (StatusCode, Value) {
        let uri = format!(
            "/v1/workspace/{}/workflows/item-onboarding/{id}/submit",
            self.api.ws
        );
        let (s, b) = send_raw(
            &self.api.app,
            Method::POST,
            &uri,
            Some(json!({"target_entity_ids": entities})),
            Some(who),
            &[("idempotency-key", key)],
        )
        .await;
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn decide(&self, who: &str, request: &str) -> (StatusCode, Value) {
        let fp: String =
            sqlx::query_scalar("SELECT fingerprint FROM approval_requests WHERE id = $1::uuid")
                .bind(request)
                .fetch_one(&self.api.pool)
                .await
                .unwrap();
        let uri = format!(
            "/v1/workspace/{}/approvals/requests/{request}/approve",
            self.api.ws
        );
        send(
            &self.api.app,
            Method::POST,
            &uri,
            Some(json!({"fingerprint": fp})),
            Some(who),
        )
        .await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(&self.api.ws)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

fn target<'a>(p: &'a Value, entity: &str) -> &'a Value {
    p["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["entity_id"] == entity)
        .unwrap()
}

#[sqlx::test]
async fn wf15_missing_required_field_blocks_target(pool: PgPool) {
    let w = w(pool).await;
    let (s, b) = w.create(&w.api.owner, &[&w.office, &w.erpnext]).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let p = &b["data"];
    assert_eq!(p["status"], "draft");
    assert!(p["requested_by"]["name"].as_str().is_some());
    let office = target(p, &w.office);
    assert_eq!(office["status"], "pending");
    assert_eq!(office["gate"], json!({"id": null, "passed": true}));
    assert_eq!(office["fields"]["code"], "MF-2KG");
    let erp = target(p, &w.erpnext);
    assert_eq!(erp["status"], "blocked");
    assert_eq!(
        erp["blocked_reasons"],
        json!([{"code": "missing_field", "entity": "category"}, {"code": "missing_field", "entity": "uom"}])
    );
    assert_eq!(erp["gate"], json!({"id": "W2-L10", "passed": false}));
    // Only blocked targets: the proposal is blocked and cannot be submitted.
    let (_, b) = w.create(&w.api.owner, &[&w.erpnext]).await;
    assert_eq!(b["data"]["status"], "blocked");
    let id = b["data"]["id"].as_str().unwrap();
    let (s, b) = w.submit(&w.api.owner, id, &[&w.erpnext], "k-blocked").await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "proposal_state_changed");
    // A template with the ERPNext fields unblocks it.
    let uri = format!(
        "/v1/workspace/{}/group/entities/{}/item-template",
        w.api.ws, w.erpnext
    );
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(json!({"defaults": {"code_rule": "DS-{code}", "uom": "Nos", "category": "Products"}})),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (s, b) = send(&w.api.app, Method::GET, &uri, None, Some(&w.api.owner)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["data"]["defaults"]["code_rule"], "DS-{code}");
    let bad = json!({"defaults": {"code_rule": "DS-", "price": "9"}});
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(bad),
        Some(&w.api.owner),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(
        b["errors"]["defaults.price"].is_array(),
        "no prices (D-W14)"
    );
    assert!(b["errors"]["defaults.code_rule"].is_array());
    // ERPNext is not reachable in this test, so the dry-run read blocks it as unusable.
    let (_, b) = w.create(&w.api.owner, &[&w.erpnext]).await;
    let erp = target(&b["data"], &w.erpnext);
    assert_eq!(erp["fields"]["code"], "DS-MF-2KG");
    assert_eq!(
        erp["blocked_reasons"],
        json!([{"code": "connection_inactive"}])
    );
}

#[sqlx::test]
async fn wf15_requester_cannot_approve(pool: PgPool) {
    let w = w(pool).await;
    let rita = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "rita@example.com",
        APPROVE,
    )
    .await;
    let bea = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "bea@example.com",
        APPROVE,
    )
    .await;
    let (_, b) = w.create(&rita, &[&w.office, &w.erpnext]).await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    // The confirmation must name the unblocked targets exactly.
    let (s, b) = w.submit(&rita, &id, &[&w.office, &w.erpnext], "k0").await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(
        b["message"],
        "This proposal changed. Reload and check it again."
    );
    let (s, b) = w.submit(&rita, &id, &[&w.office], "k1").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "pending_approval");
    let (s2, b2) = w.submit(&rita, &id, &[&w.office], "k1").await;
    assert_eq!((s2, &b2), (StatusCode::OK, &b), "replay");
    let request = b["data"]["approval_request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, b) = w.decide(&rita, &request).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    assert_eq!(b["code"], "four_eyes_required");
    // The approvals list shows the request without a pair.
    let (s, b) = send(
        &w.api.app,
        Method::GET,
        &format!("/v1/workspace/{}/approvals/requests/{request}", w.api.ws),
        None,
        Some(&bea),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["pair_id"], Value::Null);
    assert_eq!(b["data"]["workflow_key"], "wf15_item_onboard");
    let (s, b) = w.decide(&bea, &request).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let p = w.api.get(&id).await;
    assert_eq!(p["status"], "executing");
    assert_eq!(target(&p, &w.office)["status"], "executing");
    assert_eq!(
        target(&p, &w.erpnext)["status"],
        "blocked",
        "never executed"
    );
    assert_eq!(
        w.count(
            "SELECT count(*) FROM workflow_executions e JOIN group_entities g ON g.id = e.target_entity_id
             WHERE e.workspace_id = $1::uuid AND e.target_step = 'item_create' AND g.scope_ref = 'office'"
        )
        .await,
        1
    );
    assert_eq!(
        w.count(
            "SELECT count(*) FROM jobs WHERE workspace_id = $1::uuid AND kind = 'wf15_execute'"
        )
        .await,
        1
    );
    // Resubmitting a decided WF-15 request is refused.
    let (s, b) = send(
        &w.api.app,
        Method::POST,
        &format!(
            "/v1/workspace/{}/approvals/requests/{request}/resubmit",
            w.api.ws
        ),
        Some(json!({})),
        Some(&rita),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
}

#[sqlx::test]
async fn wf15_submit_needs_gate_and_another_approver(pool: PgPool) {
    let w = w(pool).await;
    let (_, b) = w.create(&w.api.owner, &[&w.office]).await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    // Nobody else can approve yet.
    let (s, b) = w.submit(&w.api.owner, &id, &[&w.office], "k1").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "no_eligible_approver");
    // An ERP target that passed its dry-run read still waits for gate W2-L10.
    sqlx::query(
        "INSERT INTO item_proposal_targets (workspace_id, proposal_id, entity_id, fields)
         VALUES ($1::uuid, $2::uuid, $3::uuid, '{\"name\": \"x\", \"code\": \"MF-2KG\"}')",
    )
    .bind(&w.api.ws)
    .bind(&id)
    .bind(&w.erpnext)
    .execute(&w.api.pool)
    .await
    .unwrap();
    member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "bea@example.com",
        APPROVE,
    )
    .await;
    let (s, b) = w
        .submit(&w.api.owner, &id, &[&w.office, &w.erpnext], "k2")
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "gate_not_passed");
    assert_eq!(
        b["message"],
        "Writing to ERPNext for this workflow is not verified yet."
    );
    assert_eq!(w.api.get(&id).await["status"], "draft");
    // List filters by status; an unknown status is a 422.
    let list = w.api.list("?status=draft").await;
    assert_eq!(list["meta"]["total"], 1);
    let (s, _) = w
        .api
        .call(Method::GET, "?status=nope", None, &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // Validation: a code is required, entities at most once.
    let (s, b) = w
        .api
        .call(
            Method::POST,
            "",
            Some(json!({"label": "x", "fields": {"price": "9"}, "target_entity_ids": [&w.office, &w.office]})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["fields.code"].is_array());
    assert!(b["errors"]["fields.price"].is_array());
    assert!(b["errors"]["target_entity_ids"].is_array());
}

#[sqlx::test]
async fn wf15_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let (_, b) = w.create(&w.api.owner, &[&w.office]).await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{id}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(
            Method::POST,
            &format!("/{id}/submit"),
            Some(json!({"target_entity_ids": [&w.office]})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(
            Method::POST,
            "",
            Some(json!({"label": "x", "fields": {"code": "A1"}, "target_entity_ids": [&w.office]})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "a foreign entity");
    let tpl = format!(
        "/v1/workspace/{}/group/entities/{}/item-template",
        other.ws, w.office
    );
    let (s, _) = send(&other.app, Method::GET, &tpl, None, Some(&other.owner)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let body = Some(json!({"defaults": {"uom": "Units"}}));
    let (s, _) = send(&other.app, Method::POST, &tpl, body, Some(&other.owner)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["meta"]["total"], 0);
    // A view-only member cannot propose.
    let vic = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "vic@example.com",
        &["integration.view"],
    )
    .await;
    let (s, _) = w.create(&vic, &[&w.office]).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
