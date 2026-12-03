//! WF-13 engine tests (WAVE2-PLAN §4.5) on the doc-copied ERPNext fake: one site holds both
//! companies, "HQ Ltd" (invoices) and "Mfg Ltd" (bills), as two group entities on one connection.

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{execute, repo, scan_pair, target::Target};
use crate::{
    integrations::providers::erpnext::fake,
    modules::approvals::repo as approvals,
    workflows::{
        dispatch, testkit, wf01_purchase::execute::Job, wf11_customer_view::sources::Source,
    },
};

struct W {
    pool: PgPool,
    ws: Uuid,
    requester: Uuid,
    approver: Uuid,
    pair: repo::Pair,
    base: String,
    erp: fake::Shared,
}

fn n(s: &str) -> Value {
    Value::Number(s.parse().unwrap())
}

/// Sales Invoice `name` from HQ to Mfg (customer `MFG-CUST`): ITEM-1 10 × 100.00 and ITEM-2
/// 2 × 80.25, untaxed 1160.50 KES.
fn invoice(name: &str, docstatus: i64, is_return: i64) -> Value {
    json!({"name": name, "company": "HQ Ltd", "customer": "MFG-CUST", "currency": "KES",
           "docstatus": docstatus, "is_return": is_return, "posting_date": "2026-12-01",
           "net_total": n("1160.50"),
           "items": [
               {"name": format!("{name}-1"), "item_code": "ITEM-1", "item_name": "Maize 50kg",
                "uom": "Nos", "qty": n("10"), "rate": n("100.00"), "net_amount": n("1000.00"),
                "income_account": "Sales - HQ"},
               {"name": format!("{name}-2"), "item_code": "ITEM-2", "item_name": "Beans 25kg",
                "uom": "Nos", "qty": n("2"), "rate": n("80.25"), "net_amount": n("160.50"),
                "income_account": "Sales - HQ"}]})
}

async fn world(pool: PgPool) -> W {
    let k = testkit::kit(&pool, "w13").await;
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
    let pair_id: Uuid = sqlx::query_scalar(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config,
                        created_by, status)
                    VALUES ($1, 'erpnext', 'erp', '{}', $2, 'active') RETURNING id),
              hq AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'HQ Ltd', 'HQ Ltd', 'KES', $2 FROM c RETURNING id),
              mf AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'Mfg Ltd', 'Mfg Ltd', 'KES', $2 FROM c RETURNING id),
              cp AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id,
                        counterparty_entity_id, partner_ext_id, created_by)
                     SELECT $1, hq.id, mf.id, 'MFG-CUST', $2 FROM hq, mf
                     UNION ALL SELECT $1, mf.id, hq.id, 'HQ-SUPP', $2 FROM hq, mf)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1, 'wf13_ic_bill', c.id, c.id, '{}', $2, 'active' FROM c RETURNING id",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (entity, s, t) in [
        ("product", "ITEM-1", "ITEM-1-M"),
        ("product", "ITEM-2", "ITEM-2-M"),
        ("uom", "Nos", "Nos"),
        ("account", "Sales - HQ", "Purchases - MF"),
    ] {
        sqlx::query(
            "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(k.ws)
        .bind(pair_id)
        .bind(entity)
        .bind(s)
        .bind(t)
        .bind(k.requester)
        .execute(&pool)
        .await
        .unwrap();
    }
    let pair = repo::pair(&pool, k.ws, pair_id, super::WORKFLOW_KEY)
        .await
        .unwrap()
        .unwrap();
    let (base, erp) = fake::start().await;
    erp.lock()
        .unwrap()
        .docs
        .insert("Sales Invoice".into(), vec![invoice("ACC-SINV-1", 1, 0)]);
    W {
        pool,
        ws: k.ws,
        requester: k.requester,
        approver: k.approver,
        pair,
        base,
        erp,
    }
}

#[derive(Debug, sqlx::FromRow)]
struct P {
    id: Uuid,
    status: String,
    amount: String,
    blocked_reasons: Vec<String>,
    lines: Value,
    result_ext_id: Option<String>,
}

impl W {
    async fn scan(&self) {
        let src = Source::ErpNext(fake::client(&self.base));
        scan_pair(&self.pool, &self.pair, Ok(&src)).await.unwrap();
    }

    async fn proposals(&self) -> Vec<P> {
        sqlx::query_as(
            "SELECT id, status, amount::text AS amount, blocked_reasons, lines, result_ext_id
             FROM ic_bill_proposals WHERE workspace_id = $1 ORDER BY created_at, id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn open(&self) -> P {
        let mut ps = self.proposals().await;
        ps.retain(|p| p.status != "superseded");
        assert_eq!(ps.len(), 1, "{ps:?}");
        ps.pop().unwrap()
    }

    async fn approve(&self, proposal: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        let req = repo::submit(&mut tx, self.ws, proposal, self.requester)
            .await
            .unwrap()
            .expect("draft");
        sqlx::query(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = $1",
        )
        .bind(req)
        .bind(self.approver)
        .execute(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.ws, req, "wf13_ic_bill")
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.ws, "wf13_ic_bill", e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        e
    }

    fn job(&self, e: Uuid, attempt: i32) -> Job {
        Job {
            ws: self.ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt,
            max_attempts: 5,
        }
    }

    fn target(&self) -> Target {
        Target::ErpNext(fake::client(&self.base))
    }

    async fn execute(&self, e: Uuid) {
        let t = self.target();
        execute::execute(&self.pool, &self.job(e, 1), Ok(&t))
            .await
            .unwrap();
    }

    async fn exec_status(&self, e: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn bills(&self) -> Vec<Value> {
        self.erp
            .lock()
            .unwrap()
            .docs
            .get("Purchase Invoice")
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|d| d.get("verzo_correlation_id").is_some())
            .collect()
    }

    fn posts(&self) -> usize {
        fake::calls(&self.erp)
            .iter()
            .filter(|c| c.method == "POST" && c.path.contains("Purchase%20Invoice"))
            .count()
    }
}

#[sqlx::test]
async fn wf13_posted_ic_invoice_creates_one_proposal(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.status, "draft");
    assert!(p.blocked_reasons.is_empty());
    assert_eq!(p.lines[0]["item"]["target_id"], "ITEM-1-M");
    assert_eq!(p.lines[0]["account"]["target_id"], "Purchases - MF");
    assert_eq!(
        w.proposals().await.len(),
        1,
        "a rescan keeps the same proposal"
    );
}

#[sqlx::test]
async fn wf13_draft_invoice_ignored(pool: PgPool) {
    let w = world(pool).await;
    w.erp
        .lock()
        .unwrap()
        .docs
        .insert("Sales Invoice".into(), vec![invoice("ACC-SINV-9", 0, 0)]);
    w.scan().await;
    assert!(w.proposals().await.is_empty());
}

#[sqlx::test]
async fn wf13_unmapped_line_blocks_before_write(pool: PgPool) {
    let w = world(pool).await;
    sqlx::query(
        "DELETE FROM integration_mappings WHERE workspace_id = $1 AND source_id = 'ITEM-2'",
    )
    .bind(w.ws)
    .execute(&w.pool)
    .await
    .unwrap();
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["unmapped:item:ITEM-2"]);
    let mut tx = w.pool.begin().await.unwrap();
    assert!(
        repo::submit(&mut tx, w.ws, p.id, w.requester)
            .await
            .unwrap()
            .is_none()
    );
    drop(tx);
    sqlx::query(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
         VALUES ($1, $2, 'product', 'ITEM-2', 'ITEM-2-M', $3)",
    )
    .bind(w.ws)
    .bind(w.pair.id)
    .bind(w.requester)
    .execute(&w.pool)
    .await
    .unwrap();
    w.scan().await;
    let q = w.open().await;
    assert_eq!(
        (q.id, q.status.as_str()),
        (p.id, "draft"),
        "same proposal, now clear"
    );
    assert_eq!(w.posts(), 0);
}

#[sqlx::test]
async fn wf13_approved_creates_one_draft_bill(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.open().await;
    let e = w.approve(p.id).await;
    w.execute(e).await;
    assert_eq!(w.exec_status(e).await, "succeeded");
    let bills = w.bills();
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0]["company"], "Mfg Ltd");
    assert_eq!(bills[0]["supplier"], "HQ-SUPP");
    assert_eq!(bills[0]["items"][1]["item_code"], "ITEM-2-M");
    let done = w.open().await;
    assert_eq!(done.status, "done");
    assert_eq!(done.result_ext_id.as_deref(), bills[0]["name"].as_str());
    // A second run of the same job creates nothing more.
    w.execute(e).await;
    assert_eq!(w.posts(), 1);
}

#[sqlx::test]
async fn wf13_eight_workers_one_post(pool: PgPool) {
    let w = Arc::new(world(pool).await);
    w.scan().await;
    let e = w.approve(w.open().await.id).await;
    let gate = Arc::new(Barrier::new(8));
    let mut all = vec![];
    for _ in 0..8 {
        let (w, gate) = (w.clone(), gate.clone());
        all.push(tokio::spawn(async move {
            gate.wait().await;
            w.execute(e).await;
        }));
    }
    for h in all {
        h.await.unwrap();
    }
    assert_eq!(w.posts(), 1);
    assert_eq!(w.bills().len(), 1);
}

#[sqlx::test]
async fn wf13_timeout_reconciles_by_correlation(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.open().await.id).await;
    w.erp.lock().unwrap().slow_insert = true;
    w.execute(e).await;
    assert_eq!(w.exec_status(e).await, "awaiting_reconciliation");
    let t = w.target();
    execute::reconcile(&w.pool, &w.job(e, 1), Ok(&t))
        .await
        .unwrap();
    assert_eq!(w.exec_status(e).await, "succeeded");
    assert_eq!(w.bills().len(), 1);
    assert_eq!(w.posts(), 1, "reconcile only reads");
    assert_eq!(w.open().await.status, "done");
}

#[sqlx::test]
async fn wf13_existing_bill_linked_not_created(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.open().await.id).await;
    let corr: String =
        sqlx::query_scalar("SELECT correlation_id FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    w.erp.lock().unwrap().docs.insert(
        "Purchase Invoice".into(),
        vec![
            json!({"name": "ACC-PINV-2026-00007", "docstatus": 0, "net_total": n("1160.5"),
                    "verzo_correlation_id": corr}),
        ],
    );
    w.execute(e).await;
    assert_eq!(w.posts(), 0);
    let p = w.open().await;
    assert_eq!(p.status, "done");
    assert_eq!(p.result_ext_id.as_deref(), Some("ACC-PINV-2026-00007"));
}

#[sqlx::test]
async fn wf13_source_credit_note_listed_not_mirrored(pool: PgPool) {
    let w = world(pool).await;
    w.erp.lock().unwrap().docs.insert(
        "Sales Invoice".into(),
        vec![invoice("ACC-SINV-RET-1", 1, 1)],
    );
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["credit_note"]);
    let mut tx = w.pool.begin().await.unwrap();
    assert!(
        repo::submit(&mut tx, w.ws, p.id, w.requester)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test]
async fn wf13_amount_copied_exact_numeric(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.amount, "1160.50");
    assert_eq!(p.lines[1]["subtotal"], "160.50");
    w.approve(p.id).await;
    let (minor, dec): (i64, i16) = sqlx::query_as(
        "SELECT amount_minor, currency_decimals FROM approval_requests WHERE workspace_id = $1",
    )
    .bind(w.ws)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!((minor, dec), (116_050, 2));
}

#[sqlx::test]
async fn wf13_bill_stays_draft_never_posted(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.open().await.id).await;
    w.execute(e).await;
    assert_eq!(w.bills()[0]["docstatus"], 0);
    assert!(
        fake::calls(&w.erp)
            .iter()
            .all(|c| !c.body.contains("run_method")),
        "no submit call"
    );
}
