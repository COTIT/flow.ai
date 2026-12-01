//! WF-06 with Sayla Office (contracts §15.9): proposals from Office stock, one draft PO per
//! approved proposal in the execution's transaction.

use sqlx::PgPool;
use uuid::Uuid;

use super::{office, repo};
use crate::{
    jobs::runner::Step,
    modules::{approvals::repo as approvals, replenishment::repo as proposals},
    workflows::{dispatch, testkit, wf01_purchase::execute::Job},
};

struct W {
    pool: PgPool,
    ws: Uuid,
    requester: Uuid,
    approver: Uuid,
    pair: repo::Pair,
    product: Uuid,
    warehouse: Uuid,
    supplier: Uuid,
}

#[derive(Debug, sqlx::FromRow)]
struct P {
    id: Uuid,
    status: String,
    qty_ok: bool,
    blocked_reasons: Vec<String>,
    unit_price: Option<String>,
    est_cost: Option<String>,
    currency_ref: Option<String>,
    supplier_ref: Option<String>,
    result_rfq_ref: Option<String>,
}

/// Workspace with an Office-only WF-06 pair; product "Wax" in "Shop": stock 3, reserved 1, min
/// 5, max 20 (available 2 → order 18). `with_supplier`: a confirmed, fully received PO from
/// "Acme" at 2.50 per base unit (EUR).
async fn world(pool: PgPool, name: &str, with_supplier: bool) -> W {
    let k = testkit::kit(&pool, name).await;
    let (conn, pair): (Uuid, Uuid) = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config,
                        created_by, status)
                    VALUES ($1, 'office', 'Sayla Office', '{}', $2, 'active') RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1, 'wf06_replenish', c.id, c.id, '{}', $2, 'active' FROM c
         RETURNING source_connection_id, id",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_one(&pool)
    .await
    .unwrap();
    let _ = conn;
    sqlx::query(
        "WITH m AS (INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2), ($1, $3)),
              t AS (INSERT INTO teams (workspace_id, name, description) VALUES ($1, 'T', 'd') RETURNING id),
              p AS (INSERT INTO team_permissions (team_id, permission)
                    SELECT id, x FROM t, unnest(ARRAY['integration.approve', 'purchaseorder.create']) x)
         INSERT INTO team_members (team_id, user_id) SELECT id, $2 FROM t",
    )
    .bind(k.ws)
    .bind(k.approver)
    .bind(k.requester)
    .execute(&pool)
    .await
    .unwrap();
    let (product, warehouse, supplier, currency): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH c AS (INSERT INTO currencies (workspace_id, name, asset_type)
                    VALUES ($1, 'Euro', 'EUR') RETURNING id),
              p AS (INSERT INTO products (workspace_id, product_number, product_appendix,
                        product_nr_formatted, name, currency_id)
                    SELECT $1, 1, '{}', '1', 'Wax', c.id FROM c RETURNING id),
              w AS (INSERT INTO warehouses (workspace_id, name, slug)
                    VALUES ($1, 'Shop', 'shop') RETURNING id),
              s AS (INSERT INTO stocks (workspace_id, product_id, warehouse_id, stock_lvl, reserved,
                        minimal_stock_level, maximum_stock_level)
                    SELECT $1, p.id, w.id, 3, 1, 5, 20 FROM p, w),
              t AS (INSERT INTO custom_types (workspace_id, name, domain)
                    VALUES ($1, 'Supplier', 'relation') RETURNING id),
              r AS (INSERT INTO relations (workspace_id, relation_type_id, company_name)
                    SELECT $1, id, 'Acme' FROM t RETURNING id)
         SELECT p.id, w.id, r.id, c.id FROM p, w, r, c",
    )
    .bind(k.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    if with_supplier {
        sqlx::query(
            "WITH o AS (INSERT INTO purchase_orders (workspace_id, number, state, supplier_id,
                            currency_id, purchase_date, supplier_snapshot, created_by,
                            confirmed_by, confirmed_at)
                        VALUES ($1, 900000, 'confirmed', $2, $3, current_date, '{}', $5, $5, now())
                        RETURNING id)
             INSERT INTO purchase_order_lines (workspace_id, purchase_order_id, line_no,
                 product_id, input_quantity, ratio, base_quantity, unit_price, extension,
                 warehouse_id, received_quantity)
             SELECT $1, o.id, 1, $4, 10, 1, 10, 2.5, 2500, $6, 10 FROM o",
        )
        .bind(k.ws)
        .bind(supplier)
        .bind(currency)
        .bind(product)
        .bind(k.requester)
        .bind(warehouse)
        .execute(&pool)
        .await
        .unwrap();
    }
    let pair = repo::pair(&pool, k.ws, pair).await.unwrap().unwrap();
    W {
        pool,
        ws: k.ws,
        requester: k.requester,
        approver: k.approver,
        pair,
        product,
        warehouse,
        supplier,
    }
}

impl W {
    async fn scan(&self) {
        let r = office::scan_pair(&self.pool, &self.pair).await.unwrap();
        assert_eq!(r, Step::Done);
    }

    async fn props(&self) -> Vec<P> {
        sqlx::query_as(
            "SELECT id, status, qty = 18 AS qty_ok, blocked_reasons, unit_price::text AS unit_price,
                    est_cost::text AS est_cost, currency_ref, supplier_ref, result_rfq_ref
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

    async fn exec(&self, e: Uuid) -> Step {
        let j = Job {
            ws: self.ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        };
        office::execute(&self.pool, &j).await.unwrap()
    }

    async fn status(&self, e: Uuid) -> (String, Option<String>) {
        sqlx::query_as("SELECT status, reason FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// (state, external_ref, quantity, unit price, supplier) of the workspace's draft orders.
    async fn drafts(&self) -> Vec<(String, Option<String>, String, String, Uuid)> {
        sqlx::query_as(
            "SELECT o.state, o.external_ref, l.input_quantity::text, l.unit_price::text,
                    o.supplier_id
             FROM purchase_orders o JOIN purchase_order_lines l ON l.purchase_order_id = o.id
             WHERE o.workspace_id = $1 AND o.state = 'draft' ORDER BY o.id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf06_office_proposes_from_stock_and_last_supplier(pool: PgPool) {
    let w = world(pool, "a", true).await;
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "draft");
    assert!(p.qty_ok, "20 max − 2 available − 0 on order");
    assert_eq!(p.unit_price.as_deref(), Some("2.50000000"));
    // 18 × 2.50 rounded to EUR in SQL
    assert_eq!(p.est_cost.as_deref(), Some("45.00"));
    assert_eq!(p.currency_ref.as_deref(), Some("EUR"));
    let conn = w.pair.source_connection_id;
    assert_eq!(
        p.supplier_ref,
        Some(format!("office:{conn}:relation:{}", w.supplier))
    );
    // a second scan refreshes the same open proposal
    w.scan().await;
    assert_eq!(w.one().await.id, p.id);
}

#[sqlx::test]
async fn wf06_office_without_supplier_is_blocked(pool: PgPool) {
    let w = world(pool, "b", false).await;
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, ["missing_supplier"]);
    assert_eq!(p.est_cost, None);
}

#[sqlx::test]
async fn wf06_office_approved_creates_one_draft_po(pool: PgPool) {
    let w = world(pool, "c", true).await;
    w.scan().await;
    let p = w.one().await;
    let e = w.approve(p.id).await;
    assert_eq!(w.exec(e).await, Step::Done);
    let detail: Option<String> =
        sqlx::query_scalar("SELECT error_detail FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(w.status(e).await.0, "succeeded", "{detail:?}");
    let drafts = w.drafts().await;
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    let (state, ext, qty, price, supplier) = &drafts[0];
    assert_eq!(state, "draft");
    assert_eq!(ext.as_deref(), Some(p.id.to_string().as_str()));
    assert_eq!((qty.as_str(), price.as_str()), ("18.00", "2.50000000"));
    assert_eq!(*supplier, w.supplier);
    let done = w.one().await;
    assert_eq!(done.status, "done");
    let conn = w.pair.source_connection_id;
    assert!(
        done.result_rfq_ref
            .as_deref()
            .is_some_and(|r| r.starts_with(&format!("office:{conn}:purchase_order:"))),
        "{done:?}"
    );
    // running again never writes twice
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.drafts().await.len(), 1);
    // the draft now counts as on order: nothing new to propose, the done one stays
    w.scan().await;
    assert_eq!(w.one().await.status, "done");
}

#[sqlx::test]
async fn wf06_office_approver_without_po_grant_is_blocked(pool: PgPool) {
    let w = world(pool, "d", true).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    sqlx::query(
        "DELETE FROM team_permissions WHERE permission = 'purchaseorder.create'
           AND team_id IN (SELECT id FROM teams WHERE workspace_id = $1)",
    )
    .bind(w.ws)
    .execute(&w.pool)
    .await
    .unwrap();
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(
        w.status(e).await,
        ("blocked".into(), Some("approver_revoked".into()))
    );
    assert!(w.drafts().await.is_empty());
}

#[sqlx::test]
async fn wf06_office_changed_stock_cancels_before_write(pool: PgPool) {
    let w = world(pool, "e", true).await;
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    sqlx::query("UPDATE stocks SET stock_lvl = 4 WHERE workspace_id = $1 AND product_id = $2")
        .bind(w.ws)
        .bind(w.product)
        .execute(&w.pool)
        .await
        .unwrap();
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(
        w.status(e).await,
        ("cancelled".into(), Some("source_changed".into()))
    );
    assert_eq!(w.one().await.status, "superseded");
    assert!(w.drafts().await.is_empty());
}

#[sqlx::test]
async fn wf06_office_need_gone_supersedes(pool: PgPool) {
    let w = world(pool, "f", true).await;
    w.scan().await;
    sqlx::query("UPDATE stocks SET stock_lvl = 30 WHERE workspace_id = $1 AND warehouse_id = $2")
        .bind(w.ws)
        .bind(w.warehouse)
        .execute(&w.pool)
        .await
        .unwrap();
    w.scan().await;
    assert_eq!(w.one().await.status, "superseded");
}

#[sqlx::test]
async fn wf06_office_never_reads_another_workspace(pool: PgPool) {
    let w = world(pool.clone(), "g", true).await;
    let other = world(pool, "h", true).await;
    w.scan().await;
    assert_eq!(w.props().await.len(), 1);
    assert!(
        other.props().await.is_empty(),
        "the other workspace was not scanned"
    );
    // the other workspace's approver cannot write into this one
    let p = w.one().await;
    let e = w.approve(p.id).await;
    sqlx::query("UPDATE approval_requests SET decided_by = $2 WHERE workspace_id = $1")
        .bind(w.ws)
        .bind(other.approver)
        .execute(&w.pool)
        .await
        .unwrap();
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.status(e).await.0, "blocked");
    assert!(w.drafts().await.is_empty());
    assert!(other.drafts().await.is_empty());
}
