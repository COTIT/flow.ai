//! WF-16 engine tests (WAVE2-PLAN §4.8) on the doc-copied ERPNext fake: one site holds both
//! companies, "Mfg Ltd" (buyer: purchase orders) and "HQ Ltd" (seller: sales orders), as two group
//! entities on one connection.

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{WORKFLOW_KEY, execute, repo, scan_pair, target::Target};
use crate::{
    integrations::providers::erpnext::fake,
    modules::approvals::repo as approvals,
    workflows::{
        dispatch, testkit,
        wf01_purchase::execute::Job,
        wf11_customer_view::sources::Source,
        wf13_ic_bill::repo::{self as ic, Pair},
    },
};

struct W {
    pool: PgPool,
    ws: Uuid,
    requester: Uuid,
    approver: Uuid,
    pair: Pair,
    base: String,
    erp: fake::Shared,
}

fn n(s: &str) -> Value {
    Value::Number(s.parse().unwrap())
}

/// Purchase Order `name` from Mfg to HQ (supplier `HQ-SUPP`): ITEM-1 `qty1` × 100.00 and ITEM-2
/// 2 × 80.25; untaxed 1160.50 KES when `qty1` is 10.
fn po(name: &str, docstatus: i64, qty1: &str, total: &str, sub1: &str) -> Value {
    json!({"name": name, "company": "Mfg Ltd", "supplier": "HQ-SUPP", "currency": "KES",
           "docstatus": docstatus, "transaction_date": "2026-12-01", "net_total": n(total),
           "items": [
               {"name": format!("{name}-1"), "item_code": "ITEM-1", "item_name": "Maize 50kg",
                "uom": "Nos", "qty": n(qty1), "rate": n("100.00"), "net_amount": n(sub1)},
               {"name": format!("{name}-2"), "item_code": "ITEM-2", "item_name": "Beans 25kg",
                "uom": "Nos", "qty": n("2"), "rate": n("80.25"), "net_amount": n("160.50")}]})
}

fn confirmed() -> Value {
    po("PUR-ORD-1", 1, "10", "1160.50", "1000.00")
}

async fn world(pool: PgPool) -> W {
    let k = testkit::kit(&pool, "w16").await;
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
              mf AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'Mfg Ltd', 'Mfg Ltd', 'KES', $2 FROM c RETURNING id),
              hq AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                     SELECT $1, c.id, 'HQ Ltd', 'HQ Ltd', 'KES', $2 FROM c RETURNING id),
              cp AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id,
                        counterparty_entity_id, partner_ext_id, created_by)
                     SELECT $1, mf.id, hq.id, 'HQ-SUPP', $2 FROM hq, mf
                     UNION ALL SELECT $1, hq.id, mf.id, 'MFG-CUST', $2 FROM hq, mf)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1, 'wf16_ic_order', c.id, c.id, '{}', $2, 'active' FROM c RETURNING id",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (entity, s, t) in [
        ("product", "ITEM-1", "ITEM-1-H"),
        ("product", "ITEM-2", "ITEM-2-H"),
        ("uom", "Nos", "Nos"),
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
    let pair = ic::pair(&pool, k.ws, pair_id, WORKFLOW_KEY)
        .await
        .unwrap()
        .unwrap();
    let (base, erp) = fake::start().await;
    erp.lock()
        .unwrap()
        .docs
        .insert("Purchase Order".into(), vec![confirmed()]);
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

    fn set_pos(&self, docs: Vec<Value>) {
        self.erp
            .lock()
            .unwrap()
            .docs
            .insert("Purchase Order".into(), docs);
    }

    async fn proposals(&self) -> Vec<P> {
        sqlx::query_as(
            "SELECT id, status, amount::text AS amount, blocked_reasons, lines, result_ext_id
             FROM ic_order_proposals WHERE workspace_id = $1 ORDER BY created_at, id",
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

    async fn submit(&self, proposal: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        let req = repo::submit(&mut tx, self.ws, proposal, self.requester)
            .await
            .unwrap()
            .expect("draft");
        tx.commit().await.unwrap();
        req
    }

    async fn decide(&self, req: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        sqlx::query(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = $1",
        )
        .bind(req)
        .bind(self.approver)
        .execute(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.ws, req, WORKFLOW_KEY)
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.ws, WORKFLOW_KEY, e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        e
    }

    async fn approve(&self, proposal: Uuid) -> Uuid {
        let req = self.submit(proposal).await;
        self.decide(req).await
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

    fn orders(&self) -> Vec<Value> {
        self.erp
            .lock()
            .unwrap()
            .docs
            .get("Sales Order")
            .cloned()
            .unwrap_or_default()
    }

    fn posts(&self) -> usize {
        fake::calls(&self.erp)
            .iter()
            .filter(|c| c.method == "POST" && c.path.contains("Sales%20Order"))
            .count()
    }
}

#[sqlx::test]
async fn wf16_confirmed_ic_po_one_proposal(pool: PgPool) {
    let w = world(pool).await;
    // a confirmed PO to a vendor outside the group is not intercompany
    let mut other = confirmed();
    other["name"] = json!("PUR-ORD-2");
    other["supplier"] = json!("Acme Supplies");
    w.set_pos(vec![confirmed(), other]);
    w.scan().await;
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.status, "draft");
    assert!(p.blocked_reasons.is_empty());
    assert_eq!(p.lines[0]["item"]["target_id"], "ITEM-1-H");
    assert_eq!(p.lines[1]["uom"]["target_id"], "Nos");
    assert_eq!(
        w.proposals().await.len(),
        1,
        "a rescan keeps the same proposal"
    );
}

#[sqlx::test]
async fn wf16_rfq_draft_ignored(pool: PgPool) {
    let w = world(pool).await;
    w.set_pos(vec![po("PUR-ORD-9", 0, "10", "1160.50", "1000.00")]);
    w.scan().await;
    assert!(w.proposals().await.is_empty());
    assert_eq!(w.posts(), 0);
}

#[sqlx::test]
async fn wf16_price_from_source_po_exact(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let p = w.open().await;
    assert_eq!(p.amount, "1160.50");
    assert_eq!(p.lines[1]["price_unit"], "80.25");
    assert_eq!(p.lines[1]["subtotal"], "160.50");
    let e = w.approve(p.id).await;
    let (minor, dec): (i64, i16) = sqlx::query_as(
        "SELECT amount_minor, currency_decimals FROM approval_requests WHERE workspace_id = $1",
    )
    .bind(w.ws)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!((minor, dec), (116_050, 2));
    w.execute(e).await;
    assert_eq!(w.exec_status(e).await, "succeeded");
    let so = &w.orders()[0];
    assert_eq!(so["company"], "HQ Ltd");
    assert_eq!(so["customer"], "MFG-CUST");
    assert_eq!(so["po_no"], "PUR-ORD-1");
    assert_eq!(so["items"][1]["item_code"], "ITEM-2-H");
    assert_eq!(so["items"][1]["rate"].to_string(), "80.25");
    assert_eq!(so["docstatus"], 0, "stays a draft");
    let done = w.open().await;
    assert_eq!(done.status, "done");
    assert_eq!(done.result_ext_id.as_deref(), so["name"].as_str());
    // a second run of the same job creates nothing more
    w.execute(e).await;
    assert_eq!(w.posts(), 1);
}

#[sqlx::test]
async fn wf16_one_so_eight_workers(pool: PgPool) {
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
    assert_eq!(w.orders().len(), 1);
}

#[sqlx::test]
async fn wf16_existing_so_by_correlation_linked(pool: PgPool) {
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
        "Sales Order".into(),
        vec![
            json!({"name": "SAL-ORD-2026-00007", "docstatus": 0, "net_total": n("1160.5"),
                    "verzo_correlation_id": corr}),
        ],
    );
    w.execute(e).await;
    assert_eq!(w.posts(), 0);
    let p = w.open().await;
    assert_eq!(p.status, "done");
    assert_eq!(p.result_ext_id.as_deref(), Some("SAL-ORD-2026-00007"));
}

#[sqlx::test]
async fn wf16_timeout_reconciles_by_correlation(pool: PgPool) {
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
    assert_eq!(w.orders().len(), 1);
    assert_eq!(w.posts(), 1, "reconcile only reads");
    assert_eq!(w.open().await.status, "done");
}

#[sqlx::test]
async fn wf16_link_used_by_wf10(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let e = w.approve(w.open().await.id).await;
    w.execute(e).await;
    let so = w.orders()[0]["name"].as_str().unwrap().to_owned();
    // the PO → SO link Sayla recorded: what WF-10's `sayla_link` rule and WF-13 read
    let (model, source, kind, target, state): (String, String, String, Option<String>, String) =
        sqlx::query_as(
            "SELECT l.source_model, l.source_id, l.target_type, l.target_id, l.state
             FROM external_links l JOIN workflow_executions e
               ON e.workspace_id = l.workspace_id AND e.correlation_id = l.correlation_id
             WHERE l.workspace_id = $1 AND e.id = $2",
        )
        .bind(w.ws)
        .bind(e)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(
        (
            model.as_str(),
            source.as_str(),
            kind.as_str(),
            state.as_str()
        ),
        ("purchase_order", "PUR-ORD-1", "Sales Order", "linked")
    );
    assert_eq!(target.as_deref(), Some(so.as_str()));
}

#[sqlx::test]
async fn wf16_po_changed_after_proposal_stale(pool: PgPool) {
    let w = world(pool).await;
    w.scan().await;
    let first = w.open().await;
    let req = w.submit(first.id).await;
    // the buyer edits the confirmed PO: 12 instead of 10 maize
    w.set_pos(vec![po("PUR-ORD-1", 1, "12", "1360.50", "1200.00")]);
    w.scan().await;
    let all = w.proposals().await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[0].status, "superseded");
    let now = w.open().await;
    assert_eq!(
        (now.status.as_str(), now.amount.as_str()),
        ("draft", "1360.50")
    );
    // the old request approved late creates nothing
    let e = w.decide(req).await;
    w.execute(e).await;
    assert_eq!(w.exec_status(e).await, "cancelled");
    assert_eq!(w.posts(), 0);
}
