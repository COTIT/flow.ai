//! /v1/workspace/{ws}/workflows/returns (contracts §16.10, §16.11): the draft is built in SQL from
//! the invoice as read (fake provider: invoice 1042), submit rules (confirmation, gate W2-L13,
//! another approver), four-eyes and the one-execution approve, cross-workspace 404. The ERP
//! writes and the receipt → credit dependency are covered by the engine tests.

use std::{sync::Arc, time::Duration};

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Barrier;
use verzo_360_api::{build_app, integrations::Runtime, mail::Mailer};

use crate::common::{self, Api, member_with, send_raw};

const APPROVE: &[&str] = &["integration.approve", "integration.view"];

/// Ada's workspace on the fake provider: "Shop" sells (Odoo company 1) and "Depot" holds the
/// stock (company 2 of the same Odoo); `apart` is a depot on another connection.
struct W {
    api: Api,
    sale: String,
    stock: String,
    apart: String,
}

async fn w(pool: PgPool) -> W {
    let mut api = Api::new(pool.clone(), "/workflows/returns").await;
    let (mailer, _) = Mailer::capture();
    let mut state = common::state(pool, mailer);
    state.integrations = Runtime::fake(Default::default()).unwrap();
    api.app = build_app(state);
    let ids: Vec<(String, String)> = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT id, p, p, '{}', created_by_user_id, 'active' FROM workspaces,
                           unnest(ARRAY['odoo', 'erpnext']) p
                    WHERE id = $1::uuid RETURNING id, provider, workspace_id, created_by),
              e AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT c.workspace_id, c.id, v.scope, v.name, 'KES', c.created_by
                    FROM c JOIN (VALUES ('odoo', '1', 'Shop'), ('odoo', '2', 'Depot'),
                                        ('erpnext', 'Far Ltd', 'Far depot')) v (provider, scope, name)
                         ON v.provider = c.provider
                    RETURNING id, workspace_id, legal_name, created_by),
              cp AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id,
                        counterparty_entity_id, partner_ext_id, created_by)
                     SELECT d.workspace_id, d.id, s.id, '88', d.created_by
                     FROM e d, e s WHERE d.legal_name = 'Depot' AND s.legal_name = 'Shop')
         SELECT legal_name, id::text FROM e",
    )
    .bind(&api.ws)
    .fetch_all(&api.pool)
    .await
    .unwrap();
    let id = |n: &str| ids.iter().find(|(name, _)| name == n).unwrap().1.clone();
    W {
        sale: id("Shop"),
        stock: id("Depot"),
        apart: id("Far depot"),
        api,
    }
}

impl W {
    fn body(&self, stock: &str, lines: Value) -> Value {
        json!({"sale_entity_id": self.sale, "stock_entity_id": stock, "invoice_ext_id": "1042",
               "lines": lines})
    }

    async fn create(&self, who: &str, lines: Value) -> (StatusCode, Value) {
        let body = self.body(&self.stock, lines);
        self.api.call(Method::POST, "", Some(body), who).await
    }

    async fn submit(&self, who: &str, id: &str, entities: &[&str]) -> (StatusCode, Value) {
        let body = json!({"target_entity_ids": entities});
        self.api
            .call(Method::POST, &format!("/{id}/submit"), Some(body), who)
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

fn step<'a>(p: &'a Value, name: &str) -> &'a Value {
    p["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["step"] == name)
        .unwrap()
}

#[sqlx::test]
async fn wf22_create_builds_the_draft_from_the_invoice(pool: PgPool) {
    let w = w(pool).await;
    let lines = json!([{"invoice_line_ext_id": "Maize 50kg", "qty": "10"},
                       {"invoice_line_ext_id": "10422", "qty": 1}]);
    let (s, b) = w.create(&w.api.owner, lines.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let p = &b["data"];
    assert_eq!(p["status"], "draft");
    assert_eq!(p["invoice_label"], "INV/2026/1042");
    assert_eq!(p["sale_entity_label"], "Shop");
    assert_eq!(p["stock_entity_label"], "Depot");
    assert_eq!(p["currency_ref"], "KES");
    assert_eq!(p["amount"], "413.60", "10 x 33.335 + 1 x 80.25, in SQL");
    assert_eq!(p["lines"][0]["invoice_line_ext_id"], "10421");
    assert_eq!(p["lines"][0]["amount"], "333.35");
    assert_eq!(p["lines"][0]["invoiced_qty"], "30");
    assert_eq!(p["lines"][0]["item"]["label"], "Maize 50kg");
    assert_eq!(p["blocked_reasons"], json!([]));
    let receipt = step(p, "return_receipt");
    assert_eq!(receipt["entity_id"], w.stock.as_str());
    assert_eq!(receipt["status"], "pending");
    assert_eq!(receipt["gate"], json!({"id": "W2-L13", "passed": false}));
    let credit = step(p, "credit_note");
    assert_eq!(credit["entity_id"], w.sale.as_str());
    assert_eq!(credit["status"], "waiting");
    assert!(credit["execution"].is_null());
    assert_eq!(p["steps"][0]["step"], "return_receipt", "receipt first");
    let id = p["id"].as_str().unwrap().to_owned();

    // An Idempotency-Key replays the first answer.
    let uri = format!("/v1/workspace/{}/workflows/returns", w.api.ws);
    let key = [("idempotency-key", "ret-1")];
    let post = || {
        let body = Some(w.body(&w.stock, lines.clone()));
        send_raw(
            &w.api.app,
            Method::POST,
            &uri,
            body,
            Some(&w.api.owner),
            &key,
        )
    };
    let (s, first) = post().await;
    assert_eq!(s, StatusCode::CREATED);
    let (_, again) = post().await;
    assert_eq!(first, again);
    // The earlier draft of the same invoice gave way.
    assert_eq!(w.api.get(&id).await["status"], "superseded");
    assert_eq!(w.api.list("?status=draft").await["meta"]["total"], 1);
    assert_eq!(w.api.list("?status=superseded").await["meta"]["total"], 1);

    // Refused: more than invoiced, an unknown line, an unknown invoice, one entity twice.
    let (s, b) = w
        .create(
            &w.api.owner,
            json!([{"invoice_line_ext_id": "10421", "qty": "30.01"},
                   {"invoice_line_ext_id": "Rice", "qty": "1"},
                   {"invoice_line_ext_id": "10422", "qty": "0"}]),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["lines.2.qty"].is_array(), "{b}");
    let (s, b) = w
        .create(
            &w.api.owner,
            json!([{"invoice_line_ext_id": "10421", "qty": "30.01"},
                   {"invoice_line_ext_id": "Rice", "qty": "1"}]),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(
        b["errors"]["lines.0.qty"][0],
        "This is more than was invoiced and not yet returned."
    );
    assert!(b["errors"]["lines.1.invoice_line_ext_id"].is_array());
    let mut body = w.body(&w.stock, lines.clone());
    body["invoice_ext_id"] = json!("9999");
    let (s, b) = w.api.call(Method::POST, "", Some(body), &w.api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        b["errors"]["invoice_ext_id"][0],
        "No posted invoice with this number was found in Odoo."
    );
    let body = w.body(&w.sale, lines.clone());
    let (s, b) = w.api.call(Method::POST, "", Some(body), &w.api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["stock_entity_id"].is_array());
    let (s, _) = w
        .api
        .call(Method::GET, "?status=nope", None, &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // A depot on another connection without item links or a counterparty row: blocked, readable.
    let body = w.body(&w.apart, lines);
    let (s, b) = w.api.call(Method::POST, "", Some(body), &w.api.owner).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_eq!(b["data"]["status"], "blocked");
    let codes: Vec<&str> = b["data"]["blocked_reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["unmapped", "unmapped", "counterparty_not_set"]);
    assert!(b["data"]["lines"][0]["item"]["target_id"].is_null());
    let blocked = b["data"]["id"].as_str().unwrap().to_owned();
    let (s, b) = w.submit(&w.api.owner, &blocked, &[&w.apart, &w.sale]).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "proposal_state_changed");
}

#[sqlx::test]
async fn wf22_submit_needs_confirmation_gate_and_another_approver(pool: PgPool) {
    let w = w(pool).await;
    let (_, b) = w
        .create(
            &w.api.owner,
            json!([{"invoice_line_ext_id": "10421", "qty": "10"}]),
        )
        .await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    // The caller must repeat exactly the two entities it saw.
    let (s, b) = w.submit(&w.api.owner, &id, &[&w.stock, &w.apart]).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "proposal_state_changed");
    let (s, b) = w.submit(&w.api.owner, &id, &[&w.stock]).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    // Writing returns waits for gate W2-L13: nothing is requested, the draft stays.
    let (s, b) = w.submit(&w.api.owner, &id, &[&w.sale, &w.stock]).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "gate_not_passed");
    assert_eq!(
        b["message"],
        "Writing to Odoo for this workflow is not verified yet."
    );
    assert_eq!(w.api.get(&id).await["status"], "draft");
    assert_eq!(
        w.count("SELECT count(*) FROM approval_requests WHERE workspace_id = $1::uuid")
            .await,
        0
    );
}

#[sqlx::test]
async fn wf22_requester_cannot_approve(pool: PgPool) {
    let w = w(pool).await;
    let (_, b) = w
        .create(
            &w.api.owner,
            json!([{"invoice_line_ext_id": "10421", "qty": "10"}]),
        )
        .await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    // Past the gate (W2-L13 is open): the request as submit writes it, by the owner.
    let fp = "c".repeat(64);
    let req: String = sqlx::query_scalar(
        "WITH r AS (INSERT INTO approval_requests (workspace_id, workflow_key, subject_ref, revision,
                        fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                        required_permission, requester_user_id, status)
                    SELECT p.workspace_id, 'wf22_return', 'wf22:' || p.id, 1, $2, '{}', 33335, 'KES', 2,
                           'integration.approve', p.requested_by, 'pending'
                    FROM return_proposals p WHERE p.id = $1::uuid RETURNING id)
         UPDATE return_proposals p SET status = 'pending_approval', approval_request_id = r.id
         FROM r WHERE p.id = $1::uuid RETURNING r.id::text",
    )
    .bind(&id)
    .bind(&fp)
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    let approvals = w.api.with_base("/approvals/requests");
    let approve = |who: String| {
        let (approvals, req, fp) = (&approvals, &req, &fp);
        async move {
            let body = Some(json!({"fingerprint": fp}));
            approvals
                .call(Method::POST, &format!("/{req}/approve"), body, &who)
                .await
        }
    };
    let (s, r) = approve(w.api.owner.clone()).await;
    assert_eq!(
        (s, r["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("four_eyes_required"))
    );
    // Another person approves: exactly one execution, the return receipt in the stock entity.
    let bea = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "bea@example.com",
        APPROVE,
    )
    .await;
    let (s, r) = approve(bea).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let p = w.api.get(&id).await;
    assert_eq!(p["status"], "executing");
    assert_eq!(step(&p, "return_receipt")["status"], "executing");
    assert!(step(&p, "return_receipt")["execution"]["id"].is_string());
    assert_eq!(step(&p, "credit_note")["status"], "waiting");
    assert!(step(&p, "credit_note")["execution"].is_null());
    assert_eq!(
        w.count(
            "SELECT count(*) FROM workflow_executions
             WHERE workspace_id = $1::uuid AND target_step = 'return_receipt'"
        )
        .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM workflow_executions WHERE workspace_id = $1::uuid")
            .await,
        1
    );
    // While a return of this invoice runs, a second one is refused.
    let (s, b) = w
        .create(
            &w.api.owner,
            json!([{"invoice_line_ext_id": "10422", "qty": "1"}]),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["invoice_ext_id"].is_array());
}

#[sqlx::test]
async fn wf22_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let lines = json!([{"invoice_line_ext_id": "10421", "qty": "10"}]);
    let (_, b) = w.create(&w.api.owner, lines.clone()).await;
    let id = b["data"]["id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{id}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let body = json!({"target_entity_ids": [&w.sale, &w.stock]});
    let (s, _) = other
        .call(
            Method::POST,
            &format!("/{id}/submit"),
            Some(body),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // Another workspace's entities are unknown here.
    let (s, _) = other
        .call(
            Method::POST,
            "",
            Some(w.body(&w.stock, lines.clone())),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "foreign entities");
    assert_eq!(other.list("").await["meta"]["total"], 0);
    assert_eq!(
        w.count("SELECT count(*) FROM return_proposals WHERE workspace_id <> $1::uuid")
            .await,
        0
    );
    // A view-only member reads but cannot propose or submit; no rights: refused.
    let vic = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "vic@example.com",
        &["integration.view"],
    )
    .await;
    let (s, _) = w.api.call(Method::GET, &format!("/{id}"), None, &vic).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = w.create(&vic, lines).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = w.submit(&vic, &id, &[&w.sale, &w.stock]).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let bob = member_with(&w.api.app, &w.api.pool, &w.api.ws, "bob@example.com", &[]).await;
    let (s, _) = w.api.call(Method::GET, "", None, &bob).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

/// Two creates for the same invoice at the same moment: one draft, one readable refusal, never
/// a 500. A table lock holds both just before their insert, so they overlap for sure.
#[sqlx::test]
async fn wf22_two_creates_at_once_one_draft_one_refusal(pool: PgPool) {
    let w = w(pool).await;
    let lines = json!([{"invoice_line_ext_id": "10421", "qty": "10"}]);
    let uri = format!("/v1/workspace/{}/workflows/returns", w.api.ws);
    let mut hold = w.api.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE return_proposal_steps IN SHARE MODE")
        .execute(&mut *hold)
        .await
        .unwrap();
    let gate = Arc::new(Barrier::new(2));
    let mut tasks = vec![];
    for _ in 0..2 {
        let (app, gate, uri) = (w.api.app.clone(), gate.clone(), uri.clone());
        let (token, body) = (w.api.owner.clone(), w.body(&w.stock, lines.clone()));
        tasks.push(tokio::spawn(async move {
            gate.wait().await;
            send_raw(&app, Method::POST, &uri, Some(body), Some(&token), &[]).await
        }));
    }
    // Both have read the invoice and passed the open-return check once both wait for the lock.
    let mut tries = 0;
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks l JOIN pg_class c ON c.oid = l.relation
             WHERE c.relname = 'return_proposal_steps' AND NOT l.granted
               AND l.database = (SELECT oid FROM pg_database WHERE datname = current_database())",
        )
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
        if waiting == 2 {
            break;
        }
        tries += 1;
        assert!(tries < 500, "the two creates never reached the insert");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    hold.commit().await.unwrap();
    let mut answers = vec![];
    for t in tasks {
        let (status, bytes) = t.await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        answers.push((status, body));
    }
    answers.sort_by_key(|a| a.0);
    assert_eq!(answers[0].0, StatusCode::CREATED, "{}", answers[0].1);
    assert_eq!(answers[0].1["data"]["status"], "draft");
    assert_eq!(
        answers[1].0,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        answers[1].1
    );
    assert_eq!(
        answers[1].1["errors"]["invoice_ext_id"][0],
        "Another return of this invoice was saved at the same moment. Reload and check it."
    );
    assert_eq!(
        w.count("SELECT count(*) FROM return_proposals WHERE workspace_id = $1::uuid")
            .await,
        1
    );
}
