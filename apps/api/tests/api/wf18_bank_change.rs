//! WF-18 call-backs and case rules (contracts §16.6, §16.11): call-back route (WF-18 cases only,
//! open only, idempotent), accept needs a confirming call-back by another person, visibility only
//! with `integration.reconcile`, other workspace refused. Change detection is covered by the
//! engine tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::{Api, member_with, send_raw};

struct W {
    api: Api,
    case: String,
    seen: String,
    rita: String,
    viewer: String,
}

/// A WF-18 case on an Odoo entity, as the run leaves it (last 4 only), plus Rita (reconcile)
/// and Vic (view only).
async fn w(pool: PgPool) -> W {
    let api = Api::new(pool, "/review-cases").await;
    let (case, seen): (String, String) = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', w.created_by_user_id, 'active' FROM workspaces w
                    WHERE w.id = $1::uuid RETURNING id, workspace_id, created_by),
              e AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT workspace_id, id, '1', 'Manufacturing', 'KES', created_by FROM c RETURNING id),
              rr AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
                     SELECT workspace_id, id, 'wf18_bank_change', 'succeeded', now() FROM c RETURNING id),
              gr AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
                     VALUES ($1::uuid, 'wf18_bank_change', '{}', repeat('b', 64)) RETURNING id)
         INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
             reason, read_run_id, evidence)
         SELECT $1::uuid, 'wf18_bank_change', gr.id, e.id, 'bank:' || e.id || ':43:53',
                'bank_details_changed', rr.id,
                jsonb_build_object('record_ids', '[]'::jsonb, 'vendor_label', 'Mwanzo Packaging',
                    'summary', 'Bank details changed for Mwanzo Packaging in Manufacturing (Odoo): last 4 digits 0912 → 4471',
                    'before_last4', '0912', 'after_last4', '4471', 'others', '[]'::jsonb)
         FROM e, rr, gr RETURNING id::text, read_run_id::text",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let rita = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "rita@x.io",
        &["integration.view", "integration.reconcile"],
    )
    .await;
    let viewer = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "vic@x.io",
        &["integration.view"],
    )
    .await;
    W {
        api,
        case,
        seen,
        rita,
        viewer,
    }
}

fn call(outcome: &str) -> Value {
    json!({"called_at": "2026-12-01T09:30:00Z", "contact_name": "Jane at Mwanzo",
           "outcome": outcome, "note": "Number from the vendor card before the change"})
}

impl W {
    async fn callback(&self, body: Value, token: &str) -> (StatusCode, Value) {
        self.api
            .call(
                Method::POST,
                &format!("/{}/callbacks", self.case),
                Some(body),
                token,
            )
            .await
    }

    async fn accept(&self, token: &str) -> (StatusCode, Value) {
        let body = json!({"decision": "accept", "reason": "Called back, confirmed", "snapshot_seen": self.seen});
        self.api
            .call(
                Method::POST,
                &format!("/{}/decide", self.case),
                Some(body),
                token,
            )
            .await
    }
}

fn code(b: &Value) -> Option<&str> {
    b["code"].as_str()
}

#[sqlx::test]
async fn wf18_close_needs_second_person(pool: PgPool) {
    let w = w(pool).await;
    // nobody called yet
    let (s, b) = w.accept(&w.rita).await;
    assert_eq!(
        (s, code(&b)),
        (StatusCode::CONFLICT, Some("callback_required"))
    );
    // no answer is not a confirmation
    let (s, b) = w.callback(call("no_answer"), &w.api.owner).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = w.accept(&w.rita).await;
    assert_eq!(
        (s, code(&b)),
        (StatusCode::CONFLICT, Some("callback_required"))
    );
    // Ada confirms by phone, but cannot close her own call-back's case
    let (s, b) = w.callback(call("confirmed"), &w.api.owner).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert!(b["data"]["callback_id"].is_string());
    let (s, b) = w.accept(&w.api.owner).await;
    assert_eq!(
        (s, code(&b)),
        (StatusCode::FORBIDDEN, Some("four_eyes_required"))
    );
    assert_eq!(b["message"], "Another person must close this case.");
    // Rita closes it; the case shows both call-backs, names and last 4 only
    let (s, b) = w.accept(&w.rita).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let case = &b["data"];
    assert_eq!(case["status"], "accepted");
    assert_eq!(case["title"], "Mwanzo Packaging · Manufacturing");
    let cbs = case["evidence"]["callbacks"].as_array().unwrap();
    assert_eq!(cbs.len(), 2);
    assert_eq!(cbs[1]["outcome"], "confirmed");
    assert_eq!(cbs[1]["contact_name"], "Jane at Mwanzo");
    assert!(cbs[1]["recorded_by"]["name"].is_string());
    assert!(cbs[1].get("note").is_none());
    // decided: no more call-backs
    let (s, b) = w.callback(call("confirmed"), &w.rita).await;
    assert_eq!(
        (s, code(&b)),
        (StatusCode::CONFLICT, Some("review_case_already_decided"))
    );
}

#[sqlx::test]
async fn wf18_callback_rules(pool: PgPool) {
    let w = w(pool).await;
    // bad bodies
    for (body, field) in [
        (
            json!({"called_at": "yesterday", "contact_name": "J", "outcome": "confirmed"}),
            "called_at",
        ),
        (
            json!({"called_at": "2099-01-01T00:00:00Z", "contact_name": "J", "outcome": "confirmed"}),
            "called_at",
        ),
        (
            json!({"called_at": "2026-12-01T09:30:00Z", "contact_name": " ", "outcome": "confirmed"}),
            "contact_name",
        ),
        (
            json!({"called_at": "2026-12-01T09:30:00Z", "contact_name": "J", "outcome": "maybe"}),
            "outcome",
        ),
    ] {
        let (s, b) = w.callback(body, &w.rita).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
        assert!(b["errors"][field].is_array(), "{b}");
    }
    // only WF-18 cases: unknown or malformed ids are 404
    let (s, _) = w
        .api
        .call(
            Method::POST,
            &format!("/{}/callbacks", uuid::Uuid::now_v7()),
            Some(call("confirmed")),
            &w.rita,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = w
        .api
        .call(
            Method::POST,
            "/nope/callbacks",
            Some(call("confirmed")),
            &w.rita,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // the same key replays the first answer and records once
    let uri = format!(
        "/v1/workspace/{}/review-cases/{}/callbacks",
        w.api.ws, w.case
    );
    let mut ids = vec![];
    for _ in 0..2 {
        let (s, raw) = send_raw(
            &w.api.app,
            Method::POST,
            &uri,
            Some(call("confirmed")),
            Some(&w.rita),
            &[("Idempotency-Key", "cb-1")],
        )
        .await;
        assert_eq!(s, StatusCode::CREATED);
        let b: Value = serde_json::from_slice(&raw).unwrap();
        ids.push(b["data"]["callback_id"].clone());
    }
    assert_eq!(ids[0], ids[1]);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM bank_change_callbacks")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[sqlx::test]
async fn wf18_cases_need_reconcile_to_see(pool: PgPool) {
    let w = w(pool).await;
    let has = |b: &Value| {
        b["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["workflow_key"] == "wf18_bank_change")
    };
    let (s, b) = w.api.call(Method::GET, "", None, &w.rita).await;
    assert_eq!(s, StatusCode::OK);
    assert!(has(&b));
    // a viewer never sees bank changes: not listed, filter 403, case 404, call-back 403
    let (s, b) = w.api.call(Method::GET, "", None, &w.viewer).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!has(&b));
    let (s, _) = w
        .api
        .call(
            Method::GET,
            "?workflow_key=wf18_bank_change",
            None,
            &w.viewer,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = w
        .api
        .call(Method::GET, &format!("/{}", w.case), None, &w.viewer)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = w.callback(call("confirmed"), &w.viewer).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // what voice and screens read holds last 4 only
    let (_, b) = w
        .api
        .call(Method::GET, "?workflow_key=wf18_bank_change", None, &w.rita)
        .await;
    let ev = &b["data"][0]["evidence"];
    assert_eq!(
        (&ev["before_last4"], &ev["after_last4"]),
        (&json!("0912"), &json!("4471"))
    );
}

#[sqlx::test]
async fn wf18_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let eve = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = eve
        .call(
            Method::POST,
            &format!("/{}/callbacks", w.case),
            Some(call("confirmed")),
            &eve.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = eve
        .call(Method::GET, &format!("/{}", w.case), None, &eve.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let body = json!({"decision": "accept", "reason": "x", "snapshot_seen": w.seen});
    let (s, _) = eve
        .call(
            Method::POST,
            &format!("/{}/decide", w.case),
            Some(body),
            &eve.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let list = eve.list("?workflow_key=wf18_bank_change").await;
    assert_eq!(list["data"], json!([]));
    // Ada's case is untouched by Eve
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM bank_change_callbacks")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
