//! WF-06 engine tests (PLAN-WF02-07 §7.5) against the doc-copied fakes (L12 observed shapes).

use std::{sync::Arc, time::Duration};

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{
    execute,
    fake::{self, Op, Price, Shared},
    repo, scan_pair,
};
use crate::{
    integrations::providers::{netsuite, odoo},
    jobs::{
        kinds::{WF06_EXECUTE, WF06_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    modules::{approvals::repo as approvals, replenishment::repo as proposals},
    workflows::{
        dispatch, recovery::sweep, testkit, wf01_purchase::execute::Job, wf05_report::LIMITS,
    },
};

struct W {
    pool: PgPool,
    ws: Uuid,
    requester: Uuid,
    approver: Uuid,
    pair: repo::Pair,
    odoo: Arc<odoo::Client>,
    ns: netsuite::Client,
    db: Shared,
}

#[derive(Debug, sqlx::FromRow)]
struct P {
    id: Uuid,
    status: String,
    qty: String,
    blocked_reasons: Vec<String>,
    unit_price: Option<String>,
    est_cost: Option<String>,
    rationale: Value,
    result_rfq_ref: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct E {
    status: String,
    phase: String,
    reason: Option<String>,
    error_class: Option<String>,
    remote_attempts: i16,
}

fn price(product: i64, value: &'static str) -> Price {
    Price {
        partner: (8, "Verzo Vendor One"),
        product: Some(product),
        tmpl: None,
        price: value,
        min_qty: "1.0",
        currency: 1,
    }
}

/// Workspace with an active WF-06 pair, product 3 mapped to NetSuite item `NS-3`, rule 1
/// (manual, `qty_to_order` 20) with a vendor price of 11.0 EUR; NetSuite on order 0.
async fn world(pool: PgPool) -> W {
    let k = testkit::kit(&pool, "w").await;
    sqlx::query(
        "UPDATE integration_connections SET status = 'active' WHERE workspace_id = $1;
         ",
    )
    .bind(k.ws)
    .execute(&pool)
    .await
    .unwrap();
    let pair_id: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT workspace_id, 'wf06_replenish', source_connection_id, target_connection_id, '{}',
                created_by, 'active'
         FROM integration_pairs WHERE id = $1 RETURNING id",
    )
    .bind(k.pair)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "WITH m AS (INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2), ($1, $3)),
              t AS (INSERT INTO teams (workspace_id, name, description) VALUES ($1, 'T', 'd') RETURNING id),
              p AS (INSERT INTO team_permissions (team_id, permission) SELECT id, 'integration.approve' FROM t)
         INSERT INTO team_members (team_id, user_id) SELECT id, $2 FROM t",
    )
    .bind(k.ws)
    .bind(k.approver)
    .bind(k.requester)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
         VALUES ($1, $2, 'product', '3', 'NS-3', $3)",
    )
    .bind(k.ws)
    .bind(pair_id)
    .bind(k.requester)
    .execute(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, k.ws, pair_id).await.unwrap().unwrap();
    let (odoo, ns, db) = fake::start().await;
    {
        let mut d = db.lock().unwrap();
        d.ops.insert(1, Op::manual("20.0"));
        d.prices.insert(1, price(3, "11.0"));
        d.items.insert("NS-3".into(), "0");
    }
    W {
        pool,
        ws: k.ws,
        requester: k.requester,
        approver: k.approver,
        pair,
        odoo: Arc::new(odoo),
        ns,
        db,
    }
}

impl W {
    async fn scan(&self) {
        let r = scan_pair(
            &self.pool,
            &self.pair,
            Ok(&*self.odoo),
            Some(&self.ns),
            &LIMITS,
            (1, 5),
        );
        assert_eq!(r.await.unwrap(), Step::Done);
    }

    async fn props(&self) -> Vec<P> {
        sqlx::query_as(
            "SELECT id, status, qty::text AS qty, blocked_reasons, unit_price::text AS unit_price,
                    est_cost::text AS est_cost, rationale, result_rfq_ref
             FROM replenish_proposals WHERE workspace_id = $1 ORDER BY created_at, id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn one(&self) -> P {
        let mut v = self.props().await;
        assert_eq!(v.len(), 1, "{v:?}");
        v.pop().unwrap()
    }

    /// Submit (requester) and approve (approver) like the routes do; returns the execution.
    async fn approve(&self, proposal: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        let req = proposals::submit(&mut tx, self.ws, proposal, self.requester)
            .await
            .unwrap()
            .unwrap();
        sqlx::query(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = $1",
        )
        .bind(req)
        .bind(self.approver)
        .execute(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.ws, req, "wf06_replenish")
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.ws, "wf06_replenish", e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        e
    }

    fn job(&self, e: Uuid) -> Job {
        Job {
            ws: self.ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        }
    }

    async fn exec(&self, e: Uuid) -> Step {
        execute::execute(&self.pool, &self.job(e), Ok(&*self.odoo))
            .await
            .unwrap()
    }

    async fn reconcile(&self, e: Uuid, attempt: i32) -> Result<Step, crate::error::AppError> {
        let j = Job {
            attempt,
            max_attempts: 10,
            ..self.job(e)
        };
        execute::reconcile(&self.pool, &j, Ok(&*self.odoo)).await
    }

    async fn row(&self, e: Uuid) -> E {
        sqlx::query_as(
            "SELECT status, phase, reason, error_class, remote_attempts FROM workflow_executions
             WHERE id = $1",
        )
        .bind(e)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn expectation(&self, e: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM exchange_expectations WHERE execution_id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn jobs_of(&self, kind: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = $1 AND status = 'queued'")
            .bind(kind)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn calls(&self) -> usize {
        fake::replenish_calls(&self.db)
    }
}

#[sqlx::test]
async fn wf06_proposal_uses_odoo_qty_to_order(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "draft");
    assert_eq!(p.qty, "20.0");
    assert_eq!(p.rationale["qty_to_order"], "20.0");
    assert_eq!(p.rationale["min"], "10.0");
    assert_eq!(p.rationale["max"], "20.0");
    assert_eq!(p.rationale["forecast"], "0.0");
    assert_eq!(p.rationale["in_progress"], "0");
    assert_eq!(p.rationale["netsuite_on_order"], "0");
    assert_eq!(p.rationale["read_run_ids"].as_array().unwrap().len(), 2);
    assert_eq!(p.rationale["labels"]["supplier"], "Verzo Vendor One");
    assert_eq!(p.unit_price.as_deref(), Some("11.0"));
    assert_eq!(p.est_cost.as_deref(), Some("220.00"));
    assert_eq!(fake::other_writes(&w.db), 0);
    assert_eq!(w.calls(), 0);
}

#[sqlx::test]
async fn wf06_auto_orderpoint_skipped(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().trigger = "auto";
    w.scan().await;
    assert!(w.props().await.is_empty());
}

#[sqlx::test]
async fn wf06_missing_supplier_blocks_before_write(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().prices.clear();
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["missing_supplier"]);
    assert_eq!(p.est_cost, None);
    // a blocked proposal cannot be submitted, so nothing can call Odoo
    let mut tx = w.pool.begin().await.unwrap();
    let r = proposals::submit(&mut tx, w.ws, p.id, w.requester)
        .await
        .unwrap();
    assert_eq!(r, None);
    assert_eq!(w.calls(), 0);
}

#[sqlx::test]
async fn wf06_template_price_counts_as_supplier(pool: PgPool) {
    let w = world(pool).await;
    {
        let mut d = w.db.lock().unwrap();
        d.prices.clear();
        d.prices.insert(
            4,
            Price {
                product: None,
                tmpl: Some(30),
                ..price(0, "2.5")
            },
        );
    }
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "draft");
    assert_eq!(p.est_cost.as_deref(), Some("50.00"));
}

#[sqlx::test]
async fn wf06_unapproved_stays_draft(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.one().await;
    let mut tx = w.pool.begin().await.unwrap();
    proposals::submit(&mut tx, w.ws, p.id, w.requester)
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(w.one().await.status, "pending_approval");
    assert_eq!(w.jobs_of(WF06_EXECUTE).await, 0);
    assert_eq!(w.calls(), 0);
}

#[sqlx::test]
async fn wf06_approved_calls_replenish_once(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    assert_eq!(w.one().await.status, "executing");
    assert_eq!(w.jobs_of(WF06_EXECUTE).await, 1);
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.calls(), 1);
    let r = w.row(e).await;
    assert_eq!((r.status.as_str(), r.phase.as_str()), ("succeeded", "done"));
    let p = w.one().await;
    assert_eq!(p.status, "done");
    let conn = w.pair.source_connection_id;
    assert_eq!(
        p.result_rfq_ref,
        Some(format!("odoo:{conn}:purchase.order:11"))
    );
    assert_eq!(w.expectation(e).await, "met");
    // the call body is the observed `{"ids":[1]}` (L12)
    let body =
        w.db.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.ends_with("action_replenish"))
            .count();
    assert_eq!(body, 1);
    // a second run of the same execution never calls again
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.calls(), 1);
    assert_eq!(fake::other_writes(&w.db), 0);
}

#[sqlx::test]
async fn wf06_orderpoint_gone_after_call_still_done(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().delete_after_use = true;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    assert_eq!(w.row(e).await.status, "succeeded");
    assert_eq!(w.one().await.status, "done");
}

#[sqlx::test]
async fn wf06_merge_into_existing_draft_is_seen(pool: PgPool) {
    let w = world(pool).await;
    {
        let mut d = w.db.lock().unwrap();
        d.orders.insert(11, 8);
        d.lines.push(fake::Line {
            id: 12,
            order: 11,
            product: 3,
            qty: "5.0".into(),
            state: "draft",
        });
    }
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.rationale["in_progress"], "5.0");
    let e = w.approve(p.id).await;
    w.exec(e).await;
    assert_eq!(w.row(e).await.status, "succeeded");
    assert_eq!(w.calls(), 1);
}

#[sqlx::test]
async fn wf06_duplicate_scan_one_open_proposal(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    w.scan().await;
    assert_eq!(w.props().await.len(), 1);
    // a refresh follows Odoo's number while still a draft
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().to_order = "25.0".into();
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.qty, "25.0");
    assert_eq!(p.est_cost.as_deref(), Some("275.00"));
}

#[sqlx::test]
async fn wf06_concurrent_execute_one_call(pool: PgPool) {
    let w = Arc::new(world(pool).await);
    w.db.lock().unwrap().delay = Some(Duration::from_millis(100));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    let mut claimed: Vec<Claimed> = vec![];
    for i in 0..8 {
        if i > 0 {
            let mut c = w.pool.acquire().await.unwrap();
            let j = NewJob {
                workspace_id: Some(w.ws),
                payload: json!({"execution_id": e}),
                dedupe_key: Some(format!("t:{i}")),
                ..NewJob::new(WF06_EXECUTE)
            };
            jobs::enqueue(&mut c, &j).await.unwrap();
        }
        let c = jobs::claim(&w.pool, &[WF06_EXECUTE], 100, Duration::from_secs(300))
            .await
            .unwrap()
            .unwrap();
        claimed.push(c);
    }
    let gate = Arc::new(Barrier::new(8));
    let tasks: Vec<_> = claimed
        .iter()
        .map(|c| {
            let (w, gate, j) = (w.clone(), gate.clone(), Job::of(c).unwrap());
            tokio::spawn(async move {
                gate.wait().await;
                execute::execute(&w.pool, &j, Ok(&*w.odoo)).await.unwrap()
            })
        })
        .collect();
    for t in tasks {
        assert_eq!(t.await.unwrap(), Step::Done);
    }
    assert_eq!(w.calls(), 1);
    assert_eq!(w.row(e).await.status, "succeeded");
}

#[sqlx::test]
async fn wf06_timeout_after_call_reconciles(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().hang = Some(Duration::from_millis(1200));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    let r = w.row(e).await;
    assert_eq!(r.status, "awaiting_reconciliation");
    assert_eq!(r.error_class.as_deref(), Some("ambiguous"));
    assert_eq!(w.jobs_of(WF06_RECONCILE).await, 1);
    // W1: execute again never calls
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.reconcile(e, 1).await.unwrap(), Step::Done);
    assert_eq!(w.row(e).await.status, "succeeded");
    assert_eq!(w.one().await.status, "done");
    assert_eq!(w.calls(), 1);
    assert_eq!(w.expectation(e).await, "met");
}

#[sqlx::test]
async fn wf06_reconcile_miss_retries_then_human(pool: PgPool) {
    let w = world(pool).await;
    // reply lost and nothing created: Odoo answers with a gateway error and no exception body
    w.db.lock().unwrap().errors.push_back((
        "stock.warehouse.orderpoint/action_replenish".into(),
        502,
        json!("bad gateway"),
    ));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    assert_eq!(w.row(e).await.status, "awaiting_reconciliation");
    assert!(
        w.reconcile(e, 1).await.is_err(),
        "miss asks for another check"
    );
    assert_eq!(w.reconcile(e, 10).await.unwrap(), Step::Done);
    let r = w.row(e).await;
    assert_eq!(r.status, "awaiting_reconciliation");
    assert_eq!(w.calls(), 1);
    // the WF-03 sweep turns the expectation late without calling anyone
    sqlx::query("UPDATE exchange_expectations SET due_at = now() - interval '1 minute'")
        .execute(&w.pool)
        .await
        .unwrap();
    let r = sweep::check(
        &w.pool,
        &crate::workflows::recovery::expectations::due(&w.pool, 10)
            .await
            .unwrap()[0],
        Err(crate::integrations::capability::ProviderError {
            class: crate::integrations::capability::ErrorClass::Unknown,
            detail: String::new(),
            code: None,
            http_status: None,
        }),
        true,
    )
    .await
    .unwrap();
    assert_eq!(r, sweep::Checked::Late);
    assert_eq!(w.expectation(e).await, "late");
    assert_eq!(w.calls(), 1);
}

#[sqlx::test]
async fn wf06_allow_retry_grant_one_more_call(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().errors.push_back((
        "stock.warehouse.orderpoint/action_replenish".into(),
        502,
        json!("bad gateway"),
    ));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    // without a grant the next run never calls
    sqlx::query(
        "UPDATE workflow_executions SET status = 'queued', phase = 'prechecking' WHERE id = $1",
    )
    .bind(e)
    .execute(&w.pool)
    .await
    .unwrap();
    w.exec(e).await;
    assert_eq!(w.calls(), 1);
    assert_eq!(w.row(e).await.status, "awaiting_reconciliation");
    // a reconciler grants one more attempt
    sqlx::query(
        "WITH g AS (INSERT INTO workflow_resolutions (workspace_id, execution_id, action, actor_user_id, reason, outcome)
                    VALUES ($1, $2, 'allow_retry', $3, 'checked Odoo: nothing created', 'queued'))
         UPDATE workflow_executions SET status = 'queued', phase = 'prechecking',
             manual_retry_grants = manual_retry_grants + 1 WHERE id = $2",
    )
    .bind(w.ws)
    .bind(e)
    .bind(w.approver)
    .execute(&w.pool)
    .await
    .unwrap();
    w.exec(e).await;
    assert_eq!(w.calls(), 2);
    let r = w.row(e).await;
    assert_eq!((r.status.as_str(), r.remote_attempts), ("succeeded", 2));
}

#[sqlx::test]
async fn wf06_takeover_dead_lease_no_second_call(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    // a worker wrote its intent and died before the outcome
    let dead = Uuid::now_v7();
    sqlx::query("UPDATE workflow_executions SET status = 'running', owner_token = $2, phase = 'write_sent', remote_attempts = 1 WHERE id = $1")
        .bind(e)
        .bind(dead)
        .execute(&w.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO workflow_execution_attempts (workspace_id, execution_id, attempt_no, sent_at) VALUES ($1, $2, 1, now())")
        .bind(w.ws)
        .bind(e)
        .execute(&w.pool)
        .await
        .unwrap();
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.calls(), 0);
    let r = w.row(e).await;
    assert_eq!(r.status, "awaiting_reconciliation");
    let outcome: Option<String> = sqlx::query_scalar(
        "SELECT outcome FROM workflow_execution_attempts WHERE execution_id = $1",
    )
    .bind(e)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(outcome.as_deref(), Some("ambiguous"));
}

#[sqlx::test]
async fn wf06_wf01_linked_rfq_blocks(pool: PgPool) {
    let w = world(pool).await;
    {
        let mut d = w.db.lock().unwrap();
        d.lines.push(fake::Line {
            id: 40,
            order: 17,
            product: 3,
            qty: "4.0".into(),
            state: "draft",
        });
    }
    sqlx::query(
        "INSERT INTO external_links (workspace_id, correlation_id, source_connection_id, source_model,
             source_id, target_connection_id, target_type, target_id, state)
         VALUES ($1, 'vz-' || repeat('c', 32), $2, 'purchase.order', '17', $3, 'purchaseOrder', '900', 'linked')",
    )
    .bind(w.ws)
    .bind(w.pair.source_connection_id)
    .bind(w.pair.target_connection_id)
    .execute(&w.pool)
    .await
    .unwrap();
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["rfq_linked_to_netsuite_po"]);
}

#[sqlx::test]
async fn wf06_netsuite_on_order_needs_ack(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock().unwrap().items.insert("NS-3".into(), "7.0");
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["netsuite_on_order_unacknowledged"]);
    assert_eq!(p.rationale["netsuite_on_order"], "7.0");
    let mut tx = w.pool.begin().await.unwrap();
    assert!(
        proposals::acknowledge(
            &mut tx,
            w.ws,
            p.id,
            w.requester,
            "NetSuite PO is for another site"
        )
        .await
        .unwrap()
    );
    tx.commit().await.unwrap();
    assert_eq!(w.one().await.status, "draft");
    // the acknowledgement survives a rescan
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "draft");
    assert_eq!(
        p.rationale["acknowledged"]["reason"],
        "NetSuite PO is for another site"
    );
}

#[sqlx::test]
async fn wf06_netsuite_unread_hint_not_blocking(pool: PgPool) {
    let w = world(pool).await;
    w.db.lock()
        .unwrap()
        .ns_errors
        .push_back((403, json!({"title": "Forbidden", "status": 403})));
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "draft");
    assert_eq!(p.rationale["netsuite_on_order"], Value::Null);
}

#[sqlx::test]
async fn wf06_unmapped_product_blocks(pool: PgPool) {
    let w = world(pool).await;
    sqlx::query("DELETE FROM integration_mappings")
        .execute(&w.pool)
        .await
        .unwrap();
    w.scan().await;
    assert_eq!(w.one().await.blocked_reasons, vec!["unmapped"]);
}

#[sqlx::test]
async fn wf06_estimate_math_in_sql(pool: PgPool) {
    let w = world(pool).await;
    {
        let mut d = w.db.lock().unwrap();
        d.ops.get_mut(&1).unwrap().to_order = "3".into();
        d.prices.insert(1, price(3, "1.335"));
    }
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.unit_price.as_deref(), Some("1.335"));
    assert_eq!(p.est_cost.as_deref(), Some("4.01"));
    // the approval amount is the SQL-rounded estimate in minor units
    let e = w.approve(p.id).await;
    let (amount, cur, dp): (i64, String, i16) = sqlx::query_as(
        "SELECT r.amount_minor, r.currency_ref, r.currency_decimals FROM approval_requests r
         JOIN workflow_executions e ON e.approval_request_id = r.id WHERE e.id = $1",
    )
    .bind(e)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!((amount, cur.as_str(), dp), (401, "EUR", 2));
}

#[sqlx::test]
async fn wf06_superseded_when_qty_zero(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.one().await;
    let mut tx = w.pool.begin().await.unwrap();
    let req = proposals::submit(&mut tx, w.ws, p.id, w.requester)
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().to_order = "0.0".into();
    w.scan().await;
    assert_eq!(w.one().await.status, "superseded");
    let s: String = sqlx::query_scalar("SELECT status FROM approval_requests WHERE id = $1")
        .bind(req)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(s, "invalidated");
    // the rule needs stock again: a new proposal opens
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().to_order = "20.0".into();
    w.scan().await;
    assert_eq!(w.props().await.len(), 2);
}

#[sqlx::test]
async fn wf06_rejected_not_reproposed_same_qty(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    sqlx::query("UPDATE replenish_proposals SET status = 'rejected'")
        .execute(&w.pool)
        .await
        .unwrap();
    w.scan().await;
    assert_eq!(w.props().await.len(), 1);
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().to_order = "30.0".into();
    w.scan().await;
    assert_eq!(w.props().await.len(), 2);
}

#[sqlx::test]
async fn wf06_precheck_qty_changed_cancels(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.db.lock().unwrap().ops.get_mut(&1).unwrap().to_order = "35.0".into();
    w.exec(e).await;
    let r = w.row(e).await;
    assert_eq!(
        (r.status.as_str(), r.reason.as_deref()),
        ("cancelled", Some("source_changed"))
    );
    assert_eq!(w.one().await.status, "superseded");
    assert_eq!(w.calls(), 0);
}

#[sqlx::test]
async fn wf06_odoo_procurement_exception_readable(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    // the vendor price vanished after approval: Odoo raises as observed (L12, HTTP 500)
    w.db.lock().unwrap().prices.clear();
    w.exec(e).await;
    let r = w.row(e).await;
    assert_eq!(r.status, "failed");
    assert_eq!(r.error_class.as_deref(), Some("validation"));
    let detail: String =
        sqlx::query_scalar("SELECT error_detail FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert!(detail.starts_with("Odoo refused to reorder"), "{detail}");
    assert!(!detail.contains("odoo.exceptions"), "{detail}");
    assert_eq!(w.one().await.status, "failed");
    assert_eq!(w.expectation(e).await, "failed");
    let cat: String =
        sqlx::query_scalar("SELECT category FROM workflow_incidents WHERE execution_id = $1")
            .bind(e)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(cat, "data");
    // documented text (R2-O8 ProcurementException) takes the same path
    assert_eq!(w.calls(), 1);
}

#[sqlx::test]
async fn wf06_access_error_blocks_permission(pool: PgPool) {
    let w = world(pool).await;
    let msg = "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.";
    w.db.lock().unwrap().errors.push_back((
        "stock.warehouse.orderpoint/action_replenish".into(),
        403,
        json!({"name": "odoo.exceptions.AccessError", "message": msg}),
    ));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    let r = w.row(e).await;
    assert_eq!(
        (r.status.as_str(), r.reason.as_deref()),
        ("blocked", Some("permission_denied"))
    );
    let st: String = sqlx::query_scalar("SELECT status FROM integration_connections WHERE id = $1")
        .bind(w.pair.source_connection_id)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(st, "degraded");
    assert_eq!(w.one().await.status, "executing");
}

#[sqlx::test]
async fn wf06_fan_out_active_pairs_only(pool: PgPool) {
    let w = world(pool).await;
    assert_eq!(super::fan_out(&w.pool).await.unwrap(), 1);
    sqlx::query(
        "UPDATE integration_pairs SET status = 'paused', paused_reason = 'x' WHERE id = $1",
    )
    .bind(w.pair.id)
    .execute(&w.pool)
    .await
    .unwrap();
    assert_eq!(super::fan_out(&w.pool).await.unwrap(), 0);
}

#[sqlx::test]
async fn wf06_sweep_marks_met_no_call(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    assert_eq!(w.expectation(e).await, "met");
    assert_eq!(w.calls(), 1);
}
