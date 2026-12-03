//! WF-22 engine tests (WAVE2-PLAN §4.14) on the doc-copied ERPNext fake: one site holds both
//! companies, "Shop Ltd" (sells and invoices) and "Depot Ltd" (holds the stock), as two group
//! entities on one connection. The invoice is the fake provider's 1042: line 10421 Maize 50kg
//! 30 × 33.335, line 10422 Beans 25kg 4 × 80.25.

use std::sync::Arc;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{
    WORKFLOW_KEY, execute, read,
    repo::{self, Built, New},
    service,
};
use crate::{
    integrations::{
        providers::erpnext::fake,
        snapshot::{self, End},
    },
    jobs::runner::Step,
    modules::approvals::repo as approvals,
    workflows::{
        dispatch,
        testkit::{self, Kit},
        wf01_purchase::execute::Job,
        wf15_item_onboard::erp::Client,
    },
};

struct W {
    pool: PgPool,
    k: Kit,
    conn: Uuid,
    sale: Uuid,
    stock: Uuid,
    base: String,
    erp: fake::Shared,
}

async fn world(pool: PgPool) -> W {
    let k = testkit::kit(&pool, "w22").await;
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
    let (conn, sale, stock): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config,
                        created_by, status)
                    VALUES ($1, 'erpnext', 'erp', '{}', $2, 'active') RETURNING id),
              sh AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'Shop Ltd', 'Shop Ltd', 'KES', $2 FROM c RETURNING id),
              dp AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'Depot Ltd', 'Depot Ltd', 'KES', $2 FROM c RETURNING id),
              cp AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id,
                        counterparty_entity_id, partner_ext_id, created_by)
                     SELECT $1, dp.id, sh.id, 'SHOP-CUST', $2 FROM sh, dp)
         SELECT c.id, sh.id, dp.id FROM c, sh, dp",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (base, erp) = fake::start().await;
    W {
        pool,
        k,
        conn,
        sale,
        stock,
        base,
        erp,
    }
}

impl W {
    fn client(&self) -> Client {
        Client::ErpNext(fake::client(&self.base))
    }

    /// The invoice as read, in a finished read run.
    async fn run(&self) -> Uuid {
        let run = snapshot::start_run(&self.pool, self.k.ws, self.conn, WORKFLOW_KEY)
            .await
            .unwrap();
        let rows = read::fake_invoice("1042").unwrap();
        snapshot::insert_records(&self.pool, self.k.ws, run, chrono::Utc::now(), &rows)
            .await
            .unwrap();
        snapshot::finish(&self.pool, self.k.ws, run, 1, 3, End::Succeeded)
            .await
            .unwrap();
        run
    }

    async fn build(&self, run: Uuid, lines: &[(&str, &str)]) -> Built {
        let refs: Vec<String> = lines.iter().map(|l| l.0.to_owned()).collect();
        let qtys: Vec<Decimal> = lines.iter().map(|l| l.1.parse().unwrap()).collect();
        let (ws, sale, stock) = (self.k.ws, self.sale, self.stock);
        repo::build(&self.pool, ws, run, &refs, &qtys, sale, stock, true)
            .await
            .unwrap()
            .unwrap()
    }

    /// A return of `lines`, submitted by the requester (past the gate); returns the proposal.
    async fn proposal(&self, lines: &[(&str, &str)]) -> Uuid {
        let run = self.run().await;
        let built = self.build(run, lines).await;
        assert!(built.reasons.is_empty(), "{:?}", built.reasons);
        let mut tx = self.pool.begin().await.unwrap();
        let new = New {
            sale: self.sale,
            stock: self.stock,
            run,
            built: &built,
            customer: built.customer_ext_id.as_deref().unwrap(),
            currency: built.currency_ref.as_deref().unwrap(),
            reasons: &[],
            user: self.k.requester,
        };
        let p = repo::insert(&mut *tx, self.k.ws, &new).await.unwrap();
        service::request(&mut tx, self.k.ws, p, self.k.requester)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        p
    }

    /// Approve as the decide does: CAS + one execution + the dispatch arm. Returns the receipt's
    /// execution.
    async fn approve(&self, p: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        let req: Uuid = sqlx::query_scalar(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = (SELECT approval_request_id FROM return_proposals WHERE id = $1) RETURNING id",
        )
        .bind(p)
        .bind(self.k.approver)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.k.ws, req, WORKFLOW_KEY)
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.k.ws, WORKFLOW_KEY, e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        e
    }

    fn job(&self, e: Uuid) -> Job {
        Job {
            ws: self.k.ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        }
    }

    async fn exec(&self, e: Uuid) -> Step {
        execute::execute(&self.pool, &self.job(e), Ok(&self.client()))
            .await
            .unwrap()
    }

    /// One reconcile check; `false` = "check again later".
    async fn recon(&self, e: Uuid) -> bool {
        execute::reconcile(&self.pool, &self.job(e), Ok(&self.client()))
            .await
            .is_ok()
    }

    async fn status(&self, p: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM return_proposals WHERE id = $1")
            .bind(p)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// `(status, execution, result)` of a step.
    async fn step(&self, p: Uuid, step: &str) -> (String, Option<Uuid>, Option<String>) {
        sqlx::query_as(
            "SELECT status, execution_id, result_ext_id FROM return_proposal_steps
             WHERE proposal_id = $1 AND step = $2",
        )
        .bind(p)
        .bind(step)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn execution(&self, e: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.k.ws)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Creates the fake received for `doctype`.
    fn posts(&self, doctype: &str) -> usize {
        let path = format!("/api/resource/{}", doctype.replace(' ', "%20"));
        fake::calls(&self.erp)
            .iter()
            .filter(|c| c.method == "POST" && c.path == path)
            .count()
    }

    fn docs(&self, doctype: &str) -> Vec<Value> {
        let s = self.erp.lock().unwrap();
        s.docs.get(doctype).cloned().unwrap_or_default()
    }

    /// The warehouse books the returned goods in (submits the return Delivery Note).
    fn receive(&self) {
        let mut s = self.erp.lock().unwrap();
        for d in s.docs.get_mut("Delivery Note").unwrap() {
            d["docstatus"] = json!(1);
        }
    }

    /// Receipt created, booked in and verified; returns the credit note's execution.
    async fn receipt_done(&self, p: Uuid, receipt: Uuid) -> Uuid {
        self.exec(receipt).await;
        self.receive();
        assert!(self.recon(receipt).await);
        self.step(p, "credit_note").await.1.unwrap()
    }
}

const NO_CREDIT: &str = "SELECT count(*) FROM workflow_executions
     WHERE workspace_id = $1 AND target_step = 'credit_note'";

#[sqlx::test]
async fn wf22_credit_waits_for_verified_return_receipt(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&[("10421", "10")]).await;
    assert_eq!(w.status(p).await, "pending_approval");
    let receipt = w.approve(p).await;
    // One approval starts the receipt only: no credit execution, no credit job.
    assert_eq!(w.status(p).await, "executing");
    assert_eq!(
        w.step(p, "return_receipt").await,
        ("executing".into(), Some(receipt), None)
    );
    assert_eq!(
        w.step(p, "credit_note").await,
        ("waiting".into(), None, None)
    );
    assert_eq!(
        w.count("SELECT count(*) FROM workflow_executions WHERE workspace_id = $1")
            .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE workspace_id = $1 AND kind = 'wf22_execute'")
            .await,
        1
    );

    // The return Delivery Note is made as a draft: goods are not in yet, so no credit.
    assert_eq!(w.exec(receipt).await, Step::Done);
    assert_eq!(w.posts("Delivery Note"), 1);
    let dn = &w.docs("Delivery Note")[0];
    assert_eq!(dn["is_return"], 1);
    assert_eq!(dn["customer"], "SHOP-CUST");
    assert_eq!(dn["company"], "Depot Ltd");
    assert_eq!(dn["items"][0]["item_code"], "3");
    assert_eq!(dn["items"][0]["qty"].to_string(), "-10");
    assert_eq!(w.execution(receipt).await, "awaiting_reconciliation");
    assert_eq!(w.step(p, "credit_note").await.0, "waiting");
    assert_eq!(w.count(NO_CREDIT).await, 0);
    assert!(!w.recon(receipt).await, "still a draft: check again later");
    assert_eq!(w.count(NO_CREDIT).await, 0);
    assert_eq!(w.posts("Sales Invoice"), 0);

    // The warehouse books the goods in: the receipt verifies and only now the credit starts.
    w.receive();
    assert!(w.recon(receipt).await);
    assert_eq!(w.execution(receipt).await, "succeeded");
    let (status, credit, _) = w.step(p, "credit_note").await;
    assert_eq!(status, "executing");
    let credit = credit.unwrap();
    assert_eq!(w.count(NO_CREDIT).await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE workspace_id = $1 AND kind = 'wf22_execute'")
            .await,
        2
    );
    assert_eq!(w.status(p).await, "executing");

    assert_eq!(w.exec(credit).await, Step::Done);
    assert_eq!(w.posts("Sales Invoice"), 1);
    let cn = &w.docs("Sales Invoice")[0];
    assert_eq!(cn["is_return"], 1);
    assert_eq!(cn["return_against"], "1042");
    assert_eq!(cn["customer"], "77");
    assert_eq!(cn["company"], "Shop Ltd");
    assert_eq!(cn["items"][0]["rate"].to_string(), "33.335");
    assert_eq!(cn["docstatus"], 0, "a draft a person can still change");
    // 10 × 33.335 read back equals the approved 333.35: no variance.
    assert_eq!(w.execution(credit).await, "succeeded");
    assert_eq!(w.step(p, "credit_note").await.0, "done");
    assert_eq!(w.status(p).await, "done");
    assert_eq!(
        w.count(
            "SELECT count(*) FROM exchange_expectations
             WHERE workspace_id = $1 AND workflow_key = 'wf22_return' AND status = 'met'"
        )
        .await,
        2
    );
    assert_eq!(
        w.count("SELECT count(*) FROM ext_records WHERE workspace_id = $1 AND kind = 'return_doc'")
            .await,
        2
    );
}

#[sqlx::test]
async fn wf22_one_receipt_one_credit_eight_workers(pool: PgPool) {
    let w = Arc::new(world(pool).await);
    let p = w.proposal(&[("10421", "10"), ("10422", "1")]).await;
    let receipt = w.approve(p).await;
    let race = |e: Uuid, reconcile: bool| {
        let w = w.clone();
        async move {
            let gate = Arc::new(Barrier::new(8));
            let mut tasks = vec![];
            for _ in 0..8 {
                let (w, gate) = (w.clone(), gate.clone());
                tasks.push(tokio::spawn(async move {
                    gate.wait().await;
                    if reconcile {
                        w.recon(e).await;
                    } else {
                        w.exec(e).await;
                    }
                }));
            }
            for t in tasks {
                t.await.unwrap();
            }
        }
    };
    race(receipt, false).await;
    assert_eq!(w.posts("Delivery Note"), 1, "one receipt");
    w.receive();
    race(receipt, true).await;
    assert_eq!(w.execution(receipt).await, "succeeded");
    assert_eq!(w.count(NO_CREDIT).await, 1, "one credit execution");
    let credit = w.step(p, "credit_note").await.1.unwrap();
    race(credit, false).await;
    assert_eq!(w.posts("Sales Invoice"), 1, "one credit note");
    assert_eq!(w.posts("Delivery Note"), 1);
    assert_eq!(w.status(p).await, "done");
    assert_eq!(
        w.count("SELECT count(*) FROM workflow_execution_attempts WHERE workspace_id = $1")
            .await,
        2,
        "one write intent per step"
    );
}

#[sqlx::test]
async fn wf22_partial_return_credit_qty_sql(pool: PgPool) {
    let w = world(pool).await;
    let run = w.run().await;
    // A line by id and a line by its item name; amounts are qty × invoiced price in SQL.
    let b = w.build(run, &[("10421", "10"), ("beans 25kg", "1")]).await;
    assert_eq!(b.amount.to_string(), "413.60");
    assert_eq!(b.invoice_label, "INV/2026/1042");
    assert_eq!(b.stock_partner_ext_id.as_deref(), Some("SHOP-CUST"));
    assert_eq!(b.lines[0]["amount"], "333.35");
    assert_eq!(b.lines[0]["invoiced_qty"], "30");
    assert_eq!(b.lines[0]["item"]["target_id"], "3");
    assert_eq!(b.lines[1]["invoice_line_ext_id"], "10422");
    assert_eq!(b.lines[1]["amount"], "80.25");
    assert!(b.unknown.is_empty() && b.over.is_empty() && b.twice.is_empty());
    // 3 × 33.335 = 100.005 rounds half away from zero.
    assert_eq!(
        w.build(run, &[("3", "3")]).await.amount.to_string(),
        "100.01"
    );
    // More than invoiced, an unknown line, and one line named twice are flagged by position.
    let bad = w
        .build(
            run,
            &[("10421", "30.5"), ("nope", "1"), ("10422", "1"), ("4", "1")],
        )
        .await;
    assert_eq!(bad.over, vec![1]);
    assert_eq!(bad.unknown, vec![2]);
    assert_eq!(bad.twice, vec![3, 4]);

    // 25 of the 30 bags are in a return waiting for approval: only 5 are left to return.
    w.proposal(&[("10421", "25")]).await;
    assert_eq!(w.build(run, &[("10421", "10")]).await.over, vec![1]);
    let rest = w.build(run, &[("10421", "5")]).await;
    assert!(rest.over.is_empty());
    assert_eq!(rest.amount.to_string(), "166.68");

    // Without a Y2 item link the other connection's item is unknown; without a counterparty row
    // the stock ERP has no partner: both block.
    let other = w.build_apart(run).await;
    assert_eq!(
        other.reasons,
        vec![
            "unmapped:item:3".to_owned(),
            "counterparty_not_set".to_owned()
        ]
    );
    assert_eq!(other.lines[0]["item"]["target_id"], Value::Null);
}

impl W {
    /// The same build as if the stock entity sat on another connection, seen from the selling
    /// side (no counterparty row that way round, no item links).
    async fn build_apart(&self, run: Uuid) -> Built {
        let (ws, sale, stock) = (self.k.ws, self.sale, self.stock);
        let refs = ["10421".to_owned()];
        repo::build(
            &self.pool,
            ws,
            run,
            &refs,
            &[Decimal::ONE],
            stock,
            sale,
            false,
        )
        .await
        .unwrap()
        .unwrap()
    }
}

#[sqlx::test]
async fn wf22_receipt_failed_no_credit(pool: PgPool) {
    let w = world(pool).await;
    // The ERP refuses the return receipt (after the existence read finds nothing).
    let p = w.proposal(&[("10421", "10")]).await;
    let receipt = w.approve(p).await;
    fake::script(&w.erp, 200, json!({"data": []}));
    let refused = fake::error_body("ValidationError", Some("Stock is frozen."));
    fake::script(&w.erp, 417, refused);
    w.exec(receipt).await;
    assert_eq!(w.execution(receipt).await, "failed");
    assert_eq!(w.step(p, "return_receipt").await.0, "failed");
    assert_eq!(
        w.step(p, "credit_note").await,
        ("skipped".into(), None, None)
    );
    assert_eq!(w.status(p).await, "failed");
    assert_eq!(w.count(NO_CREDIT).await, 0);
    assert_eq!(w.posts("Sales Invoice"), 0);

    // A blocked receipt (connection down) skips the credit note too, and for good: after the
    // connection is back and a person retries the receipt, the goods come in but no credit note
    // is ever made under this approval.
    let p = w.proposal(&[("10421", "5")]).await;
    let receipt = w.approve(p).await;
    let conn = |status: &'static str| {
        sqlx::query("UPDATE integration_connections SET status = $2 WHERE id = $1")
            .bind(w.conn)
            .bind(status)
            .execute(&w.pool)
    };
    conn("disconnected").await.unwrap();
    w.exec(receipt).await;
    assert_eq!(w.execution(receipt).await, "blocked");
    assert_eq!(w.step(p, "credit_note").await.0, "skipped");
    assert_eq!(w.status(p).await, "failed");
    conn("active").await.unwrap();
    let mut tx = w.pool.begin().await.unwrap();
    sqlx::query("UPDATE workflow_executions SET status = 'queued', reason = NULL WHERE id = $1")
        .bind(receipt)
        .execute(&mut *tx)
        .await
        .unwrap();
    dispatch::enqueue_execution(&mut tx, w.k.ws, WORKFLOW_KEY, receipt)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    w.exec(receipt).await;
    w.receive();
    assert!(w.recon(receipt).await);
    assert_eq!(w.step(p, "return_receipt").await.0, "done");
    assert_eq!(
        w.step(p, "credit_note").await,
        ("skipped".into(), None, None)
    );
    assert_eq!(w.status(p).await, "partially_done");
    assert_eq!(w.count(NO_CREDIT).await, 0);
    assert_eq!(w.posts("Sales Invoice"), 0);
}

#[sqlx::test]
async fn wf22_existing_credit_linked(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&[("10421", "10")]).await;
    let receipt = w.approve(p).await;
    let credit = w.receipt_done(p, receipt).await;
    // The selling ERP already holds the credit note under this execution's reference.
    let reference: String =
        sqlx::query_scalar("SELECT correlation_id FROM workflow_executions WHERE id = $1")
            .bind(credit)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    w.erp.lock().unwrap().docs.insert(
        "Sales Invoice".into(),
        vec![
            json!({"name": "ACC-SINV-RET-00007", "verzo_correlation_id": reference,
                    "docstatus": 0, "is_return": 1, "net_total": -333.35,
                    "items": [{"qty": -10.0}]}),
        ],
    );
    w.exec(credit).await;
    assert_eq!(w.posts("Sales Invoice"), 0, "never created again");
    assert_eq!(
        w.step(p, "credit_note").await,
        (
            "linked".into(),
            Some(credit),
            Some("ACC-SINV-RET-00007".into())
        )
    );
    assert_eq!(w.execution(credit).await, "succeeded");
    assert_eq!(w.status(p).await, "done");
}

#[sqlx::test]
async fn wf22_credit_never_runs_before_its_receipt(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&[("10421", "10")]).await;
    let receipt = w.approve(p).await;
    w.exec(receipt).await;
    // Someone forces a credit execution into the tables while the receipt still waits.
    let mut tx = w.pool.begin().await.unwrap();
    let forced = crate::workflows::fanout::add(&mut tx, w.k.ws, receipt, w.sale, "credit_note")
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo::start_credit(&mut *tx, w.k.ws, p, forced)
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    w.exec(forced).await;
    assert_eq!(w.execution(forced).await, "blocked");
    assert_eq!(w.posts("Sales Invoice"), 0);
}
