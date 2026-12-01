//! WF-08 on NetSuite (PLAN-WF08-DISPATCH §9, D9) against the doc-copied fake: reads and options
//! work; a write option is refused (`gate_not_passed`) until live gate L18 passes.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Erp, check, repo, submit, tests::d};
use crate::{
    error::AppError,
    integrations::providers::{SinkClient, netsuite},
    workflows::{
        wf01_purchase::fake_netsuite::{self, Shared},
        wf05_report::LIMITS,
    },
};

struct N {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    pair: repo::Pair,
    ns: Shared,
    nc: netsuite::Client,
}

async fn n(pool: PgPool) -> N {
    let (ws, user, pair_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('req@x.io', 'R', 'X', 'h') RETURNING id),
              a AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('apr@x.io', 'A', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w8n', id FROM a RETURNING id),
              m AS (INSERT INTO workspace_members (workspace_id, user_id)
                    SELECT w.id, x.id FROM w, (SELECT id FROM u UNION ALL SELECT id FROM a) x),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'netsuite', 'n', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              p AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                        target_connection_id, config, created_by, status)
                    SELECT s.workspace_id, 'wf08_dispatch', s.id, s.id, '{}', u.id, 'active'
                    FROM s, u RETURNING workspace_id, id)
         SELECT p.workspace_id, u.id, p.id FROM p, u",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (SinkClient::NetSuite(nc), ns) = fake_netsuite::start().await else {
        unreachable!()
    };
    N {
        pool,
        ws,
        user,
        pair,
        ns,
        nc,
    }
}

/// An RAB `salesOrder-itemElement` line (R2-N7 fields).
fn line(no: i64, item: &str, qty: i64, committed: i64, fulfilled: i64) -> Value {
    json!({
        "line": no, "item": {"id": item, "refName": format!("Item {item}")},
        "quantity": qty, "quantityCommitted": committed, "quantityFulfilled": fulfilled,
        "quantityBackOrdered": qty - fulfilled - committed, "quantityAvailable": committed,
        "quantityPicked": 0, "isClosed": false
    })
}

impl N {
    fn order(&self, tran: &str, lines: Vec<Value>) {
        self.ns.lock().unwrap().sales_orders.push(json!({
            "id": "42", "tranId": tran, "shipDate": "2026-12-03",
            "item": {"items": lines, "count": 1, "hasMore": false}
        }));
    }

    async fn check(&self, tran: &str) -> Result<Uuid, AppError> {
        check(
            &self.pool,
            self.ws,
            &self.pair,
            Erp::NetSuite(&self.nc),
            tran,
            self.user,
            &LIMITS,
        )
        .await
    }

    async fn submit(&self, id: Uuid, option: &str) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await.unwrap();
        submit(&mut tx, self.ws, id, option, self.user).await?;
        tx.commit().await.unwrap();
        Ok(())
    }
}

fn code(e: AppError) -> (&'static str, String) {
    match e {
        AppError::Reason { code, message, .. } => (code, message),
        other => panic!("unexpected {other:?}"),
    }
}

#[sqlx::test]
async fn wf08_ns_check_offers_split_of_committed_quantity(pool: PgPool) {
    let t = n(pool).await;
    t.order("SO42", vec![line(1, "7", 80, 56, 0)]);
    let id = t.check("SO42").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    let l = repo::lines(&t.pool, t.ws, id).await.unwrap();
    assert_eq!(
        p.order_ref,
        format!("netsuite:{}:salesOrder:42", t.pair.source_connection_id)
    );
    assert_eq!(p.order_name, "SO42");
    assert_eq!(p.options, ["split", "wait"]);
    assert!(p.blocked_reasons.is_empty());
    assert_eq!(
        (p.open_qty, p.ship_now_qty, p.backorder_qty),
        (d("80"), d("56"), d("24"))
    );
    assert_eq!(l[0].product_label, "Item 7");
    assert_eq!(l[0].reserved_qty, d("56"));
    // The lookup is by order number, then the order with its lines (reads only).
    let seen = t.ns.lock().unwrap().seen.clone();
    assert!(seen.iter().all(|s| s.method == "GET"));
    assert!(seen[0].uri.contains("tranId"));
    assert!(seen[1].uri.contains("expandSubResources=true"));
}

#[sqlx::test]
async fn wf08_ns_partly_fulfilled_closed_lines_count_only_the_open_rest(pool: PgPool) {
    let t = n(pool).await;
    let mut closed = line(2, "8", 5, 0, 0);
    closed["isClosed"] = json!(true);
    t.order(
        "SO43",
        vec![line(1, "7", 10, 6, 4), closed, line(3, "9", 3, 0, 3)],
    );
    let id = t.check("SO43").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(
        (p.open_qty, p.ship_now_qty, p.backorder_qty),
        (d("6"), d("6"), d("0"))
    );
    assert_eq!(p.options, ["ship_all"]);
}

#[sqlx::test]
async fn wf08_ns_nothing_open_is_blocked(pool: PgPool) {
    let t = n(pool).await;
    t.order("SO44", vec![line(1, "7", 3, 0, 3)]);
    let id = t.check("SO44").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(p.blocked_reasons, ["no_open_delivery"]);
    assert!(p.options.is_empty());
}

#[sqlx::test]
async fn wf08_ns_write_option_refused_until_l18_wait_works(pool: PgPool) {
    let t = n(pool).await;
    t.order("SO42", vec![line(1, "7", 80, 56, 0)]);
    let id = t.check("SO42").await.unwrap();
    let (c, m) = code(t.submit(id, "split").await.unwrap_err());
    assert_eq!(c, "gate_not_passed");
    assert_eq!(m, "Preparing NetSuite orders is not verified yet.");
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(
        (p.status.as_str(), p.approval_request_id),
        ("proposed", None)
    );
    t.submit(id, "wait").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(p.status, "waiting");
    let posts =
        t.ns.lock()
            .unwrap()
            .seen
            .iter()
            .filter(|s| s.method != "GET")
            .count();
    assert_eq!(posts, 0);
}

#[sqlx::test]
async fn wf08_ns_unknown_order_says_netsuite(pool: PgPool) {
    let t = n(pool).await;
    let (c, m) = code(t.check("SO99").await.unwrap_err());
    assert_eq!(c, "order_not_found");
    assert_eq!(m, "No sales order with that number in NetSuite.");
}

#[sqlx::test]
async fn wf08_ns_error_says_netsuite(pool: PgPool) {
    let t = n(pool).await;
    t.ns.lock().unwrap().read_errors.push_back((
        403,
        fake_netsuite::ns_error(403, "INSUFFICIENT_PERMISSION", "Permission Violation."),
    ));
    let (c, m) = code(t.check("SO42").await.unwrap_err());
    assert_eq!(c, "erp_unreachable");
    assert!(m.starts_with("NetSuite could not answer: "), "{m}");
}
