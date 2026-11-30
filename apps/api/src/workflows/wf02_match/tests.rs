//! WF-02 engine tests (PLAN-WF02-07 §3.5) against the doc-copied fake Odoo.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    execute,
    fake_odoo::{self, Bill, Order, Shared},
    repo, scan_pair,
};
use crate::{
    integrations::{capability::ProviderError, providers::odoo},
    workflows::wf05_report::{LIMITS, Limits},
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: repo::Pair,
    od: Shared,
    oc: odoo::Client,
}

async fn t(pool: PgPool) -> T {
    let (ws, pair_id): (Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('m@x.io', 'M', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w2', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              n AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'netsuite', 'n', '{}', u.id, 'active' FROM w, u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT s.workspace_id, 'wf02_match', s.id, n.id, '{\"triad_owner\":\"odoo\"}', u.id, 'active'
         FROM s, n, u RETURNING workspace_id, id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (oc, od) = fake_odoo::start().await;
    T {
        pool,
        ws,
        pair,
        od,
        oc,
    }
}

fn bill(state: &'static str, move_type: &'static str, currency: i64, qty: &'static str) -> Bill {
    Bill {
        move_type,
        state,
        currency,
        payment_state: "not_paid",
        lines: vec![(900, 70, qty, "40.00")],
    }
}

#[derive(Debug, sqlx::FromRow)]
struct L {
    result: String,
    reasons: Vec<String>,
    control: String,
    draft_billed: bool,
    billed_amount: Option<String>,
    n_records: i32,
}

impl T {
    fn put(&self, id: i64, o: Order, policy: &'static str) {
        let mut d = self.od.lock().unwrap();
        d.policies.insert(o.lines[0].product, policy);
        d.orders.insert(id, o);
    }

    async fn exec(&self, po: i64, lim: &Limits, attempt: i32) -> Result<(), String> {
        execute(
            &self.pool,
            self.ws,
            &self.pair,
            Ok::<_, &ProviderError>(&self.oc),
            po,
            lim,
            (attempt, 5),
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    async fn lines(&self) -> Vec<L> {
        sqlx::query_as(
            "SELECT ml.result, ml.reasons, ml.control, ml.draft_billed, ml.billed_amount::text,
                    cardinality(ml.record_ids) AS n_records
             FROM match_lines ml JOIN match_runs mr ON mr.id = ml.run_id
             WHERE ml.workspace_id = $1 ORDER BY mr.created_at DESC, ml.po_line_ref",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn latest(&self) -> L {
        self.lines().await.into_iter().next().expect("a match line")
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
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

#[sqlx::test]
async fn wf02_full_match_is_matched(pool: PgPool) {
    let t = t(pool).await;
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0");
    o.pickings.insert(5, "done");
    o.bills.insert(80, bill("posted", "in_invoice", 1, "10.0"));
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.control.as_str()),
        ("matched", "received")
    );
    // PO, line, policy, receipt, bill line, bill
    assert_eq!(l.n_records, 6);
    assert_eq!(l.billed_amount.as_deref(), Some("40.00"));
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf02_partial_receipt_receive_policy_awaits_receipt(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "4.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(t.latest().await.result, "awaiting_receipt");
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf02_billed_over_received_opens_case(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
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
async fn wf02_purchase_policy_bills_against_ordered(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "0.0", "10.0"),
        "purchase",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.control.as_str()),
        ("matched", "ordered")
    );
}

#[sqlx::test]
async fn wf02_draft_bill_counts_and_is_labelled(pool: PgPool) {
    let t = t(pool).await;
    // R2-O2: Odoo's qty_invoiced counts draft bills; the line is labelled draft.
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0");
    o.bills.insert(80, bill("draft", "in_invoice", 1, "10.0"));
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "matched");
    assert!(l.draft_billed);
}

#[sqlx::test]
async fn wf02_refund_reduces_billed(pool: PgPool) {
    let t = t(pool).await;
    // 6 billed, 2 refunded: Odoo's qty_invoiced = 4 (R2-O2); refund amount is subtracted in SQL.
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "4.0", "4.0");
    o.lines[0].ordered = "4.0";
    o.bills.insert(80, bill("posted", "in_invoice", 1, "6.0"));
    let mut r = bill("posted", "in_refund", 1, "2.0");
    r.lines = vec![(901, 70, "2.0", "15.00")];
    o.bills.insert(81, r);
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "matched");
    assert_eq!(l.billed_amount.as_deref(), Some("25.00"));
}

#[sqlx::test]
async fn wf02_return_reduces_received(pool: PgPool) {
    let t = t(pool).await;
    // 10 received, 3 returned: Odoo's qty_received = 7 (R2-O2); 10 billed is over-billed.
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "7.0", "10.0");
    o.pickings.insert(5, "done");
    o.pickings.insert(6, "done");
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.reasons.clone()),
        ("mismatch", vec!["over_billed".to_owned()])
    );
}

#[sqlx::test]
async fn wf02_line_uom_needs_no_conversion(pool: PgPool) {
    let t = t(pool).await;
    // PO line in dozens: Odoo already converts receipt moves into the line UoM (R2-O2).
    let mut o = Order::one("2026-11-20 10:00:00", "2.0", "2.0", "2.0");
    o.lines[0].uom = (4, "Dozens");
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(t.latest().await.result, "matched");
    let uom: String =
        sqlx::query_scalar("SELECT uom_ref FROM ext_records WHERE kind = 'purchase_order_line'")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(uom, "4");
}

#[sqlx::test]
async fn wf02_currency_mismatch_opens_case(pool: PgPool) {
    let t = t(pool).await;
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0");
    o.currency = 2; // USD order
    o.bills.insert(80, bill("posted", "in_invoice", 1, "10.0")); // EUR bill
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.reasons, ["currency_mismatch"]);
    assert_eq!(l.billed_amount, None, "no FX: amounts are not compared");
    assert_eq!(t.cases().await[0].0, "currency_mismatch");
}

#[sqlx::test]
async fn wf02_tolerance_math_in_sql(pool: PgPool) {
    let t = t(pool).await;
    sqlx::query(
        "INSERT INTO match_tolerances (workspace_id, pair_id, currency_ref, qty_pct) VALUES ($1, $2, 'EUR', 2)",
    )
    .bind(t.ws)
    .bind(t.pair.id)
    .execute(&t.pool)
    .await
    .unwrap();
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "100.0", "100.0", "101.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(t.latest().await.result, "within_tolerance");
    t.put(
        2,
        Order::one("2026-11-20 10:00:00", "100.0", "100.0", "103.0"),
        "receive",
    );
    t.exec(2, &LIMITS, 1).await.unwrap();
    assert_eq!(t.latest().await.result, "mismatch");
}

#[sqlx::test]
async fn wf02_duplicate_event_no_second_run_or_case(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(
        t.count("SELECT count(*) FROM match_runs WHERE workspace_id = $1")
            .await,
        1
    );
    assert_eq!(
        t.count("SELECT count(*) FROM review_cases WHERE workspace_id = $1")
            .await,
        1
    );
}

#[sqlx::test]
async fn wf02_request_correction_then_verified(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    sqlx::query("UPDATE review_cases SET status = 'awaiting_correction' WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    // the rest arrived and the vendor corrected the bill: 10 / 10 / 10 matches
    t.put(
        1,
        Order::one("2026-11-21 10:00:00", "10.0", "10.0", "10.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(
        t.cases().await,
        [("over_billed".to_owned(), "resolved_verified".to_owned())]
    );
    let by: String = sqlx::query_scalar(
        "SELECT decision FROM review_case_decisions WHERE actor_kind = 'system'",
    )
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(by, "resolve_verified");
}

#[sqlx::test]
async fn wf02_cancelled_po_supersedes_case(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    let mut o = Order::one("2026-11-21 10:00:00", "10.0", "4.0", "6.0");
    o.state = "cancel";
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    assert_eq!(t.cases().await[0].1, "superseded");
}

#[sqlx::test]
async fn wf02_no_payment_or_write_calls(pool: PgPool) {
    let t = t(pool).await;
    let mut o = Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0");
    o.pickings.insert(5, "done");
    o.bills.insert(80, bill("posted", "in_invoice", 1, "10.0"));
    t.put(1, o, "receive");
    t.exec(1, &LIMITS, 1).await.unwrap();
    let calls = t.od.lock().unwrap().calls.clone();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|c| c.ends_with("/search_read")),
        "{calls:?}"
    );
}

#[sqlx::test]
async fn wf02_odoo_403_marks_unverifiable(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0"),
        "receive",
    );
    t.od.lock().unwrap().errors.push_back((
        "account.move.line/search_read".into(),
        403,
        json!({"name": "odoo.exceptions.AccessError", "message": "You are not allowed to access 'Journal Item'."}),
    ));
    t.exec(1, &LIMITS, 1).await.unwrap();
    // Q8: run failed with its class; no lines, no case
    let (status, class): (String, Option<String>) =
        sqlx::query_as("SELECT status, error_class FROM match_runs WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), class.as_deref()),
        ("failed", Some("permission"))
    );
    assert!(t.lines().await.is_empty());
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf02_429_retries_then_succeeds(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0"),
        "receive",
    );
    for _ in 0..2 {
        t.od.lock().unwrap().errors.push_back((
            "purchase.order/search_read".into(),
            429,
            json!({"name": "werkzeug.exceptions.TooManyRequests", "message": "Too many requests"}),
        ));
    }
    assert!(
        t.exec(1, &LIMITS, 1).await.is_err(),
        "transient: the rail retries"
    );
    assert!(t.exec(1, &LIMITS, 2).await.is_err());
    t.exec(1, &LIMITS, 3).await.unwrap();
    assert_eq!(t.latest().await.result, "matched");
    let failed = t
        .count("SELECT count(*) FROM ext_read_runs WHERE workspace_id = $1 AND error_class = 'transient'")
        .await;
    assert_eq!(failed, 2, "each attempt recorded");
}

#[sqlx::test]
async fn wf02_pagination_over_bill_lines(pool: PgPool) {
    let t = t(pool).await;
    let mut o = Order::one("2026-11-20 10:00:00", "250.0", "250.0", "250.0");
    let mut b = bill("posted", "in_invoice", 1, "1.0");
    b.lines = (0..250).map(|i| (1000 + i, 70, "1.0", "1.00")).collect();
    o.bills.insert(80, b);
    t.put(1, o, "receive");
    t.exec(
        1,
        &Limits {
            page: 100,
            ceiling: 100_000,
        },
        1,
    )
    .await
    .unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "matched");
    assert_eq!(l.billed_amount.as_deref(), Some("250.00"));
    let pages =
        t.od.lock()
            .unwrap()
            .bodies
            .iter()
            .filter(|(p, _)| p == "account.move.line/search_read")
            .count();
    assert_eq!(pages, 3);
}

#[sqlx::test]
async fn wf02_scan_enqueues_changed_pos_and_moves_cursor(pool: PgPool) {
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "1.0", "1.0", "1.0"),
        "receive",
    );
    t.put(
        2,
        Order::one("2026-11-20 11:00:00", "1.0", "1.0", "1.0"),
        "receive",
    );
    scan_pair(&t.pool, t.ws, &t.pair, &t.oc, &LIMITS)
        .await
        .unwrap();
    let jobs: Vec<(String, String)> = sqlx::query_as(
        "SELECT dedupe_key, concurrency_key FROM jobs WHERE kind = 'wf02_match_po' ORDER BY dedupe_key",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let conn = t.pair.source_connection_id;
    assert_eq!(jobs.len(), 2);
    assert_eq!(
        jobs[0].0,
        format!("{}:odoo:{conn}:purchase.order:1", t.pair.id)
    );
    assert_eq!(jobs[0].1, format!("wf02:{}", t.pair.id));
    // second scan: nothing newer than the cursor
    scan_pair(&t.pool, t.ws, &t.pair, &t.oc, &LIMITS)
        .await
        .unwrap();
    let last = t.od.lock().unwrap().bodies.last().unwrap().1.clone();
    assert_eq!(
        last["domain"][1],
        json!(["write_date", ">", "2026-11-20 11:00:00"])
    );
}

#[sqlx::test]
async fn wf02_fan_out_skips_netsuite_owner(pool: PgPool) {
    let t = t(pool).await;
    assert_eq!(super::fan_out(&t.pool).await.unwrap(), 1);
    sqlx::query(
        "UPDATE integration_pairs SET config = '{\"triad_owner\":\"netsuite\"}' WHERE id = $1",
    )
    .bind(t.pair.id)
    .execute(&t.pool)
    .await
    .unwrap();
    assert_eq!(super::fan_out(&t.pool).await.unwrap(), 0);
}

#[sqlx::test]
async fn wf02_stale_snapshot_decision_409(pool: PgPool) {
    use crate::{
        error::AppError,
        modules::matching::{repo as mrepo, service},
    };
    let t = t(pool).await;
    t.put(
        1,
        Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0"),
        "receive",
    );
    t.exec(1, &LIMITS, 1).await.unwrap();
    let (case, seen): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, read_run_id FROM review_cases WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    let src = mrepo::case_source(&t.pool, t.ws, case, seen)
        .await
        .unwrap()
        .unwrap();
    // unchanged PO: the decision may go ahead
    let now = super::read::po_write_date(&t.oc, 1).await;
    assert!(service::check(&src, seen, Some(now)).is_ok());
    // PO edited in Odoo after the check
    t.od.lock().unwrap().orders.get_mut(&1).unwrap().write_date = "2026-11-22 09:00:00".into();
    let now = super::read::po_write_date(&t.oc, 1).await;
    let err = service::check(&src, seen, Some(now)).unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Reason {
                code: "snapshot_stale",
                ..
            }
        ),
        "{err:?}"
    );
    // a newer snapshot than the one seen
    assert!(matches!(
        service::check(&src, Uuid::now_v7(), None),
        Err(AppError::Reason {
            code: "snapshot_stale",
            ..
        })
    ));
}

/// Every stored output of the Odoo path for a mixed set of POs (draft, refund, currency mismatch,
/// over-billed, ordered policy, tolerance), ids masked. ZW3 (Zoho) must leave it unchanged.
async fn odoo_golden(t: &T) -> String {
    sqlx::query_scalar(
        "SELECT string_agg(row, E'\n' ORDER BY row) FROM (
             SELECT concat_ws(' | ', mr.po_ref, mr.inputs_hash, mr.status, ml.po_line_ref,
                    ml.ordered_qty::text, ml.received_qty::text, ml.billed_qty::text,
                    ml.ordered_amount::text, ml.billed_amount::text, ml.currency_ref, ml.control,
                    ml.result, array_to_string(ml.reasons, ','), ml.draft_billed::text,
                    cardinality(ml.record_ids)::text) AS row
             FROM match_runs mr JOIN match_lines ml ON ml.run_id = mr.id
             WHERE mr.workspace_id = $1
             UNION ALL
             SELECT concat_ws(' | ', 'case', reason, status, evidence->>'summary')
             FROM review_cases WHERE workspace_id = $1) g",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf02_odoo_results_unchanged_golden(pool: PgPool) {
    let t = t(pool).await;
    let mut a = Order::one("2026-11-20 10:00:00", "10.0", "10.0", "10.0");
    a.bills.insert(80, bill("draft", "in_invoice", 1, "10.0"));
    t.put(1, a, "receive");
    let mut b = Order::one("2026-11-20 10:00:00", "4.0", "4.0", "4.0");
    b.bills.insert(81, bill("posted", "in_invoice", 1, "6.0"));
    let mut r = bill("posted", "in_refund", 1, "2.0");
    r.lines = vec![(901, 70, "2.0", "15.00")];
    b.bills.insert(82, r);
    t.put(2, b, "receive");
    let mut c = Order::one("2026-11-20 10:00:00", "10.0", "4.0", "6.0");
    c.bills.insert(83, bill("posted", "in_invoice", 2, "6.0"));
    t.put(3, c, "receive");
    t.put(
        4,
        Order::one("2026-11-20 10:00:00", "10.0", "0.0", "10.0"),
        "purchase",
    );
    sqlx::query(
        "INSERT INTO match_tolerances (workspace_id, pair_id, currency_ref, qty_pct, qty_abs,
             amount_pct, amount_abs_minor) VALUES ($1, $2, 'EUR', 2, 0, 0, 0)",
    )
    .bind(t.ws)
    .bind(t.pair.id)
    .execute(&t.pool)
    .await
    .unwrap();
    t.put(
        5,
        Order::one("2026-11-20 10:00:00", "100.0", "101.0", "101.0"),
        "receive",
    );
    for po in 1..=5 {
        t.exec(po, &LIMITS, 1).await.unwrap();
    }
    let got = odoo_golden(&t)
        .await
        .replace(&t.pair.source_connection_id.to_string(), "C");
    assert_eq!(got, GOLDEN, "\n--- actual ---\n{got}\n");
}

/// Captured from the Odoo matcher before ZW3 (tip 952060a61). The fake shares line 70 and
/// product 9 across POs, so later runs move earlier cases; that is part of the recorded output.
const GOLDEN: &str = "\
case | currency_mismatch | resolved_verified | A bill for this line is in another currency than the order.
case | over_billed | resolved_verified | Ordered 10, received 0, billed 10.
odoo:C:purchase.order:1 | 54635de633d7962d6b178bd3071bbfc1fd7f4d5796270c13542d726f176c9658 | done | odoo:C:purchase.order.line:70 | 10.0 | 10.0 | 10.0 | 100.00 | 40.00 | EUR | received | matched |  | true | 5
odoo:C:purchase.order:2 | 32f816eb03e7f14479045b2d69507e8ea49cd770ed992f7f4b7c5ae9582a263a | done | odoo:C:purchase.order.line:70 | 4.0 | 4.0 | 4.0 | 100.00 | 25.00 | EUR | received | matched |  | false | 7
odoo:C:purchase.order:3 | 014a40c5e430d1c9ba51a3ec417bb0ac48cb3d195162605b182f4bd0def56812 | done | odoo:C:purchase.order.line:70 | 10.0 | 4.0 | 6.0 | 100.00 | EUR | received | mismatch | currency_mismatch,over_billed | false | 5
odoo:C:purchase.order:4 | 3fcf156d3bf60a73abfb23ba3bc9eaf89d1c32bf95bf2a7c617846313093ff10 | done | odoo:C:purchase.order.line:70 | 10.0 | 0.0 | 10.0 | 100.00 | EUR | received | mismatch | over_billed | false | 3
odoo:C:purchase.order:5 | 3ca4dcf9ab27b252dc551c5988f564dd156b25fef08ed66cb45eef84f69537ec | done | odoo:C:purchase.order.line:70 | 100.0 | 101.0 | 101.0 | 100.00 | EUR | received | within_tolerance |  | false | 3";
