//! WF-02 single-system Zoho triad (contracts §12.8) against the doc-copied fake Zoho: PO with
//! `purchasereceives[]` and `bills[]`, bills by id, list rows for the scan. Read only.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{execute_zoho, repo, scan_zoho};
use crate::integrations::{
    capability::ProviderError,
    providers::zoho::{self, fake},
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: repo::Pair,
    z: fake::Shared,
    c: zoho::Client,
}

/// A workspace with one active Zoho connection and its single-system WF-02 pair (target = source).
async fn t(pool: PgPool) -> T {
    let (ws, pair_id): (Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('z@x.io', 'Z', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'wz', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{\"daily_call_budget\": 500}', u.id, 'active'
                    FROM w, u RETURNING id, workspace_id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT s.workspace_id, 'wf02_match', s.id, s.id, '{\"triad_owner\":\"zoho_inventory\"}', u.id, 'active'
         FROM s, u RETURNING workspace_id, id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (base, z) = fake::start().await;
    T {
        pool,
        ws,
        pair,
        c: fake::client(&base),
        z,
    }
}

/// ZI/purchaseorders "Retrieve" example shape: ids as JSON numbers, one line of 10.
fn po(id: u64, status: &str, received: &str, bills: &[u64]) -> Value {
    let q: Value = serde_json::from_str(received).unwrap();
    json!({"purchaseorder_id": id, "purchaseorder_number": "PO-00002", "status": status,
        "currency_code": "USD", "price_precision": 2, "total": 350,
        "last_modified_time": "2026-11-20T10:00:00.000Z",
        "line_items": [{"line_item_id": 4815000000044897u64, "item_id": 4815000000044100u64,
            "name": "Laptop-white/15inch/dell", "quantity": 10, "quantity_received": q,
            "unit": "qty", "purchase_rate": 12.5, "item_total": 125}],
        "purchasereceives": [{"receive_id": 4815000000045035u64, "receive_number": "PR-00002",
            "date": "2026-11-21"}],
        "bills": bills.iter().map(|b| json!({"bill_id": b, "status": "open"})).collect::<Vec<_>>()})
}

/// ZI/bills "Retrieve" example shape: one line on PO line 4815000000044897.
fn bill(id: u64, status: &str, currency: &str, qty: &str) -> Value {
    let q: Value = serde_json::from_str(qty).unwrap();
    json!({"bill_id": id, "bill_number": "BL-00002", "status": status, "currency_code": currency,
        "line_items": [{"line_item_id": id + 1, "purchaseorder_item_id": 4815000000044897u64,
            "item_id": 4815000000044100u64, "name": "Laptop-white/15inch/dell",
            "quantity": q, "rate": 12.5, "item_total": 62.5}]})
}

#[derive(Debug, sqlx::FromRow)]
struct L {
    po_line_ref: String,
    received_qty: String,
    billed_qty: String,
    billed_amount: Option<String>,
    control: String,
    result: String,
    reasons: Vec<String>,
    draft_billed: bool,
}

impl T {
    fn put_po(&self, id: u64, body: Value) {
        self.z.lock().unwrap().records.insert(
            format!("purchaseorders/{id}"),
            fake::one("purchase_order", body),
        );
    }

    fn put_bill(&self, b: Value) {
        let id = b["bill_id"].to_string();
        self.z
            .lock()
            .unwrap()
            .records
            .insert(format!("bills/{id}"), fake::one("bill", b));
    }

    async fn exec(&self, po: u64, attempt: i32) -> Result<(), String> {
        execute_zoho(
            &self.pool,
            self.ws,
            &self.pair,
            Ok::<_, &ProviderError>((&self.c, 500)),
            &po.to_string(),
            (attempt, 5),
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    async fn latest(&self) -> L {
        sqlx::query_as(
            "SELECT ml.po_line_ref, ml.received_qty::text AS received_qty,
                    ml.billed_qty::text AS billed_qty, ml.billed_amount::text AS billed_amount,
                    ml.control, ml.result, ml.reasons, ml.draft_billed
             FROM match_lines ml JOIN match_runs mr ON mr.id = ml.run_id
             WHERE ml.workspace_id = $1 ORDER BY mr.created_at DESC LIMIT 1",
        )
        .bind(self.ws)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn cases(&self) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT reason, status FROM review_cases WHERE workspace_id = $1 ORDER BY created_at",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

const PO: u64 = 4815000000044972;

#[sqlx::test]
async fn wf02_zoho_full_match_is_matched(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Billed", "10", &[1001, 1003]));
    t.put_bill(bill(1001, "paid", "USD", "4"));
    t.put_bill(bill(1003, "open", "USD", "6"));
    t.exec(PO, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        l.po_line_ref,
        format!(
            "zoho_inventory:{}:purchaseorder.line:4815000000044897",
            t.pair.source_connection_id
        )
    );
    assert_eq!(
        (l.result.as_str(), l.control.as_str()),
        ("matched", "received")
    );
    assert_eq!(
        (l.received_qty.as_str(), l.billed_qty.as_str()),
        ("10", "10")
    );
    // amounts summed in SQL: 62.5 + 62.5
    assert_eq!(l.billed_amount.as_deref(), Some("125.0"));
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf02_zoho_partial_receive_awaits_receipt(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Partially_Received", "4", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "4"));
    t.exec(PO, 1).await.unwrap();
    assert_eq!(t.latest().await.result, "awaiting_receipt");
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf02_zoho_billed_over_received_opens_case(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Partially_Received", "4", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "6"));
    t.exec(PO, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.reasons.clone()),
        ("mismatch", vec!["over_billed".to_owned()])
    );
    assert_eq!(
        t.cases().await,
        [("over_billed".to_owned(), "open".to_owned())]
    );
}

#[sqlx::test]
async fn wf02_zoho_void_bill_not_counted_and_draft_labelled(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Received", "10", &[1001, 1003]));
    t.put_bill(bill(1001, "VOID", "USD", "10"));
    t.put_bill(bill(1003, "draft", "USD", "10"));
    t.exec(PO, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        l.billed_qty, "10",
        "void bill left out, draft counted (D-Z7)"
    );
    assert_eq!(l.result, "matched");
    assert!(l.draft_billed);
}

#[sqlx::test]
async fn wf02_zoho_currency_mismatch_opens_case(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Received", "10", &[1001]));
    t.put_bill(bill(1001, "open", "EUR", "10"));
    t.exec(PO, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.reasons, ["currency_mismatch"]);
    assert_eq!(l.billed_amount, None, "no FX");
}

#[sqlx::test]
async fn wf02_zoho_decimals_stay_exact(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Received", "2.125", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "2.125"));
    let mut b = t.z.lock().unwrap().records[&format!("purchaseorders/{PO}")].clone();
    b["purchase_order"]["line_items"][0]["quantity"] = serde_json::from_str("2.125").unwrap();
    t.put_po(PO, b["purchase_order"].clone());
    t.exec(PO, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.received_qty.as_str(), l.billed_qty.as_str()),
        ("2.125", "2.125")
    );
    assert_eq!(l.result, "matched");
}

#[sqlx::test]
async fn wf02_zoho_reads_only(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Received", "10", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "10"));
    t.exec(PO, 1).await.unwrap();
    let calls = fake::api_calls(&t.z);
    assert!(calls.iter().all(|s| s.method == "GET"), "{calls:?}");
    let paths: Vec<&str> = calls.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/inventory/v1/purchaseorders/4815000000044972",
            "/inventory/v1/bills/1001"
        ]
    );
}

#[sqlx::test]
async fn wf02_zoho_po_gone_supersedes_cases(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Partially_Received", "4", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "6"));
    t.exec(PO, 1).await.unwrap();
    assert_eq!(t.cases().await[0].1, "open");
    t.z.lock()
        .unwrap()
        .records
        .remove(&format!("purchaseorders/{PO}"));
    t.exec(PO, 1).await.unwrap();
    // no lines this run: the open case on a vanished line is superseded
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM match_runs WHERE workspace_id = $1 AND status = 'done'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(n, 2);
    assert_eq!(t.cases().await[0].1, "superseded");
}

#[sqlx::test]
async fn wf02_zoho_429_retries_then_fails_unverifiable(pool: PgPool) {
    let t = t(pool).await;
    t.z.lock()
        .unwrap()
        .api_replies
        .push_back((429, json!({"code": 44, "message": "blocked"})));
    assert!(
        t.exec(PO, 1).await.is_err(),
        "transient with attempts left: the rail retries"
    );
    t.z.lock()
        .unwrap()
        .api_replies
        .push_back((429, json!({"code": 45, "message": "daily"})));
    t.exec(PO, 5).await.unwrap();
    let (status, class): (String, Option<String>) =
        sqlx::query_as("SELECT status, error_class FROM match_runs WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), class.as_deref()),
        ("failed", Some("transient"))
    );
}

#[sqlx::test]
async fn wf02_zoho_budget_used_skips_read(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Received", "10", &[]));
    let conn = t.pair.source_connection_id;
    let run = crate::integrations::snapshot::start_run(&t.pool, t.ws, conn, "wf02_match")
        .await
        .unwrap();
    crate::integrations::snapshot::finish(
        &t.pool,
        t.ws,
        run,
        490,
        0,
        crate::integrations::snapshot::End::Succeeded,
    )
    .await
    .unwrap();
    t.exec(PO, 5).await.unwrap();
    assert!(fake::api_calls(&t.z).is_empty(), "no Zoho call over budget");
    let class: Option<String> =
        sqlx::query_scalar("SELECT error_class FROM match_runs WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(class.as_deref(), Some("transient"));
}

#[sqlx::test]
async fn wf02_zoho_scan_enqueues_changed_and_open_pos(pool: PgPool) {
    let t = t(pool).await;
    let row = |id: u64, status: &str, at: &str| json!({"purchaseorder_id": id, "status": status, "last_modified_time": at});
    t.z.lock().unwrap().lists.insert(
        "purchaseorders".into(),
        vec![
            row(11, "issued", "2026-11-20T10:00:00.000Z"),
            row(12, "closed", "2026-11-19T10:00:00.000Z"),
            row(13, "Partially_Received", "2026-11-18T10:00:00.000Z"),
        ],
    );
    scan_zoho(&t.pool, t.ws, &t.pair, &t.c, 500).await.unwrap();
    let jobs = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'po_id' FROM jobs WHERE workspace_id = $1 AND kind = 'wf02_match_po'
             ORDER BY 1",
        )
        .bind(t.ws)
        .fetch_all(&t.pool)
        .await
        .unwrap()
    };
    // first scan: no cursor, every row with a time is new
    assert_eq!(jobs().await, ["11", "12", "13"]);
    sqlx::query("DELETE FROM jobs WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    // nothing changed since: only open POs come back (no match run yet), closed 12 does not
    scan_zoho(&t.pool, t.ws, &t.pair, &t.c, 500).await.unwrap();
    assert_eq!(jobs().await, ["11", "13"]);
    // the scan's list call counts against the budget
    let pages: i64 =
        sqlx::query_scalar("SELECT sum(pages) FROM ext_read_runs WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(pages, 2);
}

#[sqlx::test]
async fn wf02_zoho_inputs_unchanged_no_second_run(pool: PgPool) {
    let t = t(pool).await;
    t.put_po(PO, po(PO, "Partially_Received", "4", &[1001]));
    t.put_bill(bill(1001, "open", "USD", "6"));
    t.exec(PO, 1).await.unwrap();
    t.exec(PO, 1).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM match_runs WHERE workspace_id = $1")
        .bind(t.ws)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    // a new receive changes quantity_received only: that is a new input, so a second run
    t.put_po(PO, po(PO, "Received", "10", &[1001]));
    t.exec(PO, 1).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM match_runs WHERE workspace_id = $1")
        .bind(t.ws)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(n, 2);
    assert_eq!(t.latest().await.result, "awaiting_bill");
}
