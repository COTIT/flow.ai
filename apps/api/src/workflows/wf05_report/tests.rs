//! WF-05 engine against the doc-copied fake Odoo and fake NetSuite (PLAN-WF02-07 §6.5).
//! "Verified against the documented contract", not live.

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Limits, execute, repo};
use crate::{
    integrations::{
        fetch::encode,
        providers::{SinkClient, SourceClient, netsuite, odoo},
    },
    jobs::runner::Step,
    workflows::wf01_purchase::{
        fake_netsuite::{self, Shared as Ns, ns_error},
        fake_odoo::{self, Order, Picking, Sale, Shared as Od},
    },
};

const BIG: Limits = Limits {
    page: 1000,
    ceiling: 100_000,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: Uuid,
    src: Uuid,
    tgt: Uuid,
    od: Od,
    ns: Ns,
    oc: odoo::Client,
    nc: netsuite::Client,
}

async fn t(pool: PgPool) -> T {
    let ws: Uuid = sqlx::query_scalar(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('r@x.io', 'R', 'X', 'h') RETURNING id)
         INSERT INTO workspaces (name, created_by_user_id) SELECT 'w5', id FROM u RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (pair, src, tgt): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT $1, 'odoo', 'o', '{}', id, 'active' FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT $1, 'netsuite', 'n', '{}', id, 'active' FROM u RETURNING id),
              p AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                        target_connection_id, config, created_by, status)
                    SELECT $1, 'wf05_report', s.id, t.id, '{}', u.id, 'active' FROM s, t, u
                    RETURNING id, source_connection_id, target_connection_id)
         SELECT id, source_connection_id, target_connection_id FROM p",
    )
    .bind(ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO report_join_rules (workspace_id, pair_id, rule_key, template)
         VALUES ($1, $2, 'so_external_id_template', 'odoo-so-{source_id}')",
    )
    .bind(ws)
    .bind(pair)
    .execute(&pool)
    .await
    .unwrap();
    let (SourceClient::Odoo(oc), od) = fake_odoo::start().await else {
        unreachable!()
    };
    let (SinkClient::NetSuite(nc), ns) = fake_netsuite::start().await else {
        unreachable!()
    };
    {
        let mut d = od.lock().unwrap();
        d.picking_types.insert(1, "outgoing");
        d.picking_types.insert(2, "incoming");
    }
    T {
        pool,
        ws,
        pair,
        src,
        tgt,
        od,
        ns,
        oc,
        nc,
    }
}

fn pick(type_id: i64, state: &'static str, done: &str, sale: i64) -> Picking {
    Picking {
        type_id,
        state,
        date_done: Some(done.into()),
        sale: Some(sale),
        write_date: done.into(),
    }
}

fn sale(untaxed: &'static str) -> Sale {
    Sale {
        currency: 1,
        untaxed,
        state: "sale",
        write_date: "2026-11-02 08:00:00".into(),
    }
}

fn so(id: &str, sale: i64, tran: &str) -> Value {
    json!({"id": id, "externalId": format!("odoo-so-{sale}"), "tranDate": tran,
           "currency": {"id": "1", "refName": "EUR"}, "total": 120.0,
           "lastModifiedDate": "2026-11-03T10:00:00Z"})
}

fn inv(id: &str, so: &str, tran: &str) -> Value {
    json!({"id": id, "createdFrom": {"id": so, "refName": "Sales Order"}, "tranDate": tran,
           "currency": {"id": "1", "refName": "EUR"}, "total": 120.0,
           "lastModifiedDate": "2026-11-05T10:00:00Z"})
}

#[derive(Debug, sqlx::FromRow, PartialEq)]
struct Row {
    ext_id: String,
    match_state: String,
    rights: Vec<String>,
    currency_ref: Option<String>,
    amount: Option<String>,
}

impl T {
    async fn run(&self, template: &str, tz: &str, from: &str, to: &str) -> repo::RunRow {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from, date_to)
             VALUES ($1, $2, $3, '{}', $4, $5, $6) RETURNING id",
        )
        .bind(self.ws)
        .bind(self.pair)
        .bind(template)
        .bind(tz)
        .bind(NaiveDate::parse_from_str(from, "%Y-%m-%d").unwrap())
        .bind(NaiveDate::parse_from_str(to, "%Y-%m-%d").unwrap())
        .fetch_one(&self.pool)
        .await
        .unwrap();
        repo::start(&self.pool, self.ws, id).await.unwrap().unwrap()
    }

    async fn exec(&self, r: &repo::RunRow, lim: &Limits, attempt: i32) -> Result<Step, String> {
        execute(
            &self.pool,
            self.ws,
            r,
            Ok(&self.oc),
            Ok(&self.nc),
            lim,
            (attempt, 5),
        )
        .await
        .map_err(|e| e.to_string())
    }

    async fn status(&self, run: Uuid) -> (String, bool) {
        sqlx::query_as("SELECT status, as_of IS NOT NULL FROM report_runs WHERE id = $1")
            .bind(run)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn rows(&self, run: Uuid) -> Vec<Row> {
        sqlx::query_as(
            "SELECT l.ext_id, r.match_state, r.currency_ref, r.amount::text AS amount,
                    coalesce((SELECT array_agg(x.ext_id ORDER BY x.ext_id) FROM ext_records x
                              WHERE x.id = ANY (r.right_record_ids)), '{}') AS rights
             FROM report_rows r JOIN ext_records l ON l.id = r.left_record_id
             WHERE r.workspace_id = $1 AND r.run_id = $2 ORDER BY l.ext_id",
        )
        .bind(self.ws)
        .bind(run)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn read_runs(&self) -> Vec<(String, Option<String>, Option<String>)> {
        sqlx::query_as(
            "SELECT status, partial_reason, error_class FROM ext_read_runs
             WHERE workspace_id = $1 ORDER BY started_at, id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// Deliveries 11, 12, 13 (sales 1, 2, 3) done in the week; 14 cancelled; 15 an incoming
    /// receipt. NetSuite has SOs for sales 1-3; sales 1 and 2 are invoiced.
    fn basic(&self) {
        let mut d = self.od.lock().unwrap();
        d.pickings
            .insert(11, pick(1, "done", "2026-11-03 10:00:00", 1));
        d.pickings
            .insert(12, pick(1, "done", "2026-11-04 10:00:00", 2));
        d.pickings
            .insert(13, pick(1, "done", "2026-11-05 10:00:00", 3));
        d.pickings
            .insert(14, pick(1, "cancel", "2026-11-05 11:00:00", 3));
        d.pickings
            .insert(15, pick(2, "done", "2026-11-05 12:00:00", 3));
        for (id, s) in [(1, "100.10"), (2, "200.20"), (3, "300.30")] {
            d.sales.insert(id, sale(s));
        }
        let mut n = self.ns.lock().unwrap();
        n.sales_orders = vec![
            so("701", 1, "2026-11-03"),
            so("702", 2, "2026-11-04"),
            so("703", 3, "2026-11-05"),
        ];
        n.invoices = vec![
            inv("901", "701", "2026-11-06"),
            inv("902", "702", "2026-11-06"),
            inv("903", "702", "2026-11-07"),
        ];
    }
}

fn row(ext: &str, state: &str, rights: &[&str], amount: &str) -> Row {
    Row {
        ext_id: ext.into(),
        match_state: state.into(),
        rights: rights.iter().map(|s| (*s).to_owned()).collect(),
        currency_ref: Some("EUR".into()),
        amount: Some(amount.into()),
    }
}

#[sqlx::test]
async fn wf05_fulfilled_without_invoice_basic(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    assert_eq!(t.exec(&r, &BIG, 1).await.unwrap(), Step::Done);
    assert_eq!(t.status(r.id).await, ("succeeded".into(), true));
    // cancelled 14 and incoming 15 never appear; 12 cites both invoices of its one SO.
    assert_eq!(
        t.rows(r.id).await,
        [
            row("11", "matched", &["901"], "100.10"),
            row("12", "matched", &["902", "903"], "200.20"),
            row("13", "unmatched", &[], "300.30"),
        ]
    );
}

#[sqlx::test]
async fn wf05_cancelled_delivery_excluded(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT ext_id FROM ext_records WHERE workspace_id = $1 AND kind = 'delivery' ORDER BY 1",
    )
    .bind(t.ws)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(stored, ["11", "12", "13"]);
}

#[sqlx::test]
async fn wf05_ambiguous_join_listed_not_picked(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    t.ns.lock()
        .unwrap()
        .sales_orders
        .push(so("704", 3, "2026-11-05"));
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    let rows = t.rows(r.id).await;
    assert_eq!(rows[2], row("13", "ambiguous", &["703", "704"], "300.30"));
    // matched totals (summed in SQL at read time) exclude the ambiguous row
    let matched: String = sqlx::query_scalar(
        "SELECT sum(amount)::text FROM report_rows WHERE run_id = $1 AND match_state = 'matched'",
    )
    .bind(r.id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(matched, "300.30");
}

#[sqlx::test]
async fn wf05_week_boundary_in_workspace_tz(pool: PgPool) {
    let t = t(pool).await;
    {
        let mut d = t.od.lock().unwrap();
        // Bucharest is UTC+2 in November: Monday 00:30 local, and Monday 01:30 local next week.
        d.pickings
            .insert(21, pick(1, "done", "2026-11-15 22:30:00", 1));
        d.pickings
            .insert(22, pick(1, "done", "2026-11-22 23:30:00", 1));
        d.sales.insert(1, sale("10.00"));
    }
    let r = t
        .run(
            super::FULFILLED,
            "Europe/Bucharest",
            "2026-11-16",
            "2026-11-22",
        )
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    let rows = t.rows(r.id).await;
    assert_eq!(
        rows.iter().map(|r| r.ext_id.as_str()).collect::<Vec<_>>(),
        ["21"]
    );
    let d = t.od.lock().unwrap();
    let (_, body) = d
        .bodies
        .iter()
        .find(|(p, _)| p == "stock.picking/search_read")
        .unwrap();
    assert_eq!(
        body["domain"][2],
        json!(["date_done", ">=", "2026-11-15 22:00:00"])
    );
    assert_eq!(
        body["domain"][3],
        json!(["date_done", "<", "2026-11-22 22:00:00"])
    );
}

#[sqlx::test]
async fn wf05_netsuite_date_field_not_shifted(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    let r = t
        .run(
            super::FULFILLED,
            "Pacific/Auckland",
            "2026-11-02",
            "2026-11-08",
        )
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    let dates: Vec<(String, NaiveDate)> = sqlx::query_as(
        "SELECT ext_id, doc_date FROM ext_records WHERE workspace_id = $1 AND kind = 'invoice'
         ORDER BY ext_id",
    )
    .bind(t.ws)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let day = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    assert_eq!(dates[0], ("901".into(), day("2026-11-06")));
    // invoice window starts at the earliest matched SO tranDate, in the q= form m/d/yyyy
    let want = encode("tranDate ON_OR_AFTER \"11/3/2026\"");
    let n = t.ns.lock().unwrap();
    assert!(n.seen.iter().any(|s| s.uri.contains(&want)), "{:?}", n.seen);
}

#[sqlx::test]
async fn wf05_partial_at_documented_ceiling(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    let lim = Limits {
        page: 2,
        ceiling: 2,
    };
    t.exec(&r, &lim, 1).await.unwrap();
    assert_eq!(t.status(r.id).await.0, "partial");
    assert_eq!(
        t.read_runs().await[0],
        ("partial".into(), Some("row_ceiling".into()), None)
    );
}

#[sqlx::test]
async fn wf05_pagination_offset_divisible_by_limit(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    {
        let mut n = t.ns.lock().unwrap();
        for i in 0..3 {
            n.invoices.push(inv(&format!("91{i}"), "703", "2026-11-07"));
        }
    }
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(
        &r,
        &Limits {
            page: 2,
            ceiling: 100,
        },
        1,
    )
    .await
    .unwrap();
    let offsets: Vec<String> =
        t.ns.lock()
            .unwrap()
            .seen
            .iter()
            .filter(|s| s.uri.contains("/invoice?"))
            .filter_map(|s| s.uri.split("offset=").nth(1).map(str::to_owned))
            .collect();
    assert_eq!(offsets, ["0", "2", "4"]);
    assert_eq!(t.status(r.id).await.0, "succeeded");
    assert_eq!(t.rows(r.id).await[2].match_state, "matched");
}

#[sqlx::test]
async fn wf05_429_retries_run_completes(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    t.ns.lock()
        .unwrap()
        .read_errors
        .push_back((429, ns_error(429, "TOO_MANY_REQUESTS", "Rate limit.")));
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    assert!(
        t.exec(&r, &BIG, 1).await.is_err(),
        "transient → job retries"
    );
    assert_eq!(t.status(r.id).await.0, "running");
    let r = repo::start(&t.pool, t.ws, r.id).await.unwrap().unwrap();
    t.exec(&r, &BIG, 2).await.unwrap();
    assert_eq!(t.status(r.id).await.0, "succeeded");
    let runs = t.read_runs().await;
    assert_eq!(runs[1], ("failed".into(), None, Some("transient".into())));
    assert_eq!(runs.len(), 4, "the retry reads afresh; old runs kept");
}

#[sqlx::test]
async fn wf05_odoo_permission_denied_readable(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    t.od.lock().unwrap().errors.push_back((
        "stock.picking/search_read".into(),
        403,
        json!({"name": "odoo.exceptions.AccessError", "message": "You are not allowed to access 'Transfer'."}),
    ));
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    assert_eq!(t.exec(&r, &BIG, 1).await.unwrap(), Step::Done);
    assert_eq!(t.status(r.id).await, ("failed".into(), false));
    assert_eq!(
        t.read_runs().await,
        [("failed".into(), None, Some("permission".into()))]
    );
}

#[sqlx::test]
async fn wf05_no_writes_either_side(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    assert!(
        t.od.lock()
            .unwrap()
            .calls
            .iter()
            .all(|c| c.ends_with("/search_read"))
    );
    assert!(t.ns.lock().unwrap().seen.iter().all(|s| s.method == "GET"));
}

#[sqlx::test]
async fn wf05_missing_join_rule_fails_readable(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    sqlx::query("DELETE FROM report_join_rules WHERE pair_id = $1")
        .bind(t.pair)
        .execute(&t.pool)
        .await
        .unwrap();
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    assert_eq!(t.status(r.id).await.0, "failed");
    assert_eq!(t.read_runs().await[1].2.as_deref(), Some("validation"));
}

#[sqlx::test]
async fn wf05_rfq_vs_po_uses_wf01_links(pool: PgPool) {
    let t = t(pool).await;
    {
        let mut d = t.od.lock().unwrap();
        d.currencies.insert(1, ("EUR", 2));
        d.orders.insert(31, Order::draft("2026-11-03 09:00:00", 1));
        d.orders.insert(32, Order::draft("2026-11-04 09:00:00", 2));
        d.orders.insert(33, Order::draft("2026-11-20 09:00:00", 3));
    }
    t.ns.lock()
        .unwrap()
        .stored
        .push(json!({"id": "100", "externalId": "vz-x", "tranDate": "2026-11-03", "total": 363.0}));
    sqlx::query(
        "INSERT INTO external_links (workspace_id, correlation_id, source_connection_id, source_model,
             source_id, target_connection_id, target_type, target_id, state)
         VALUES ($1, 'vz-' || repeat('a', 32), $2, 'purchase.order', '31', $3, 'purchaseOrder', '100', 'linked')",
    )
    .bind(t.ws)
    .bind(t.src)
    .bind(t.tgt)
    .execute(&t.pool)
    .await
    .unwrap();
    let r = t
        .run(super::RFQ_VS_PO, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    assert_eq!(
        t.rows(r.id).await,
        [
            row("31", "matched", &["100"], "300.00"),
            row("32", "unmatched", &[], "300.00"),
        ]
    );
}

#[sqlx::test]
async fn wf05_backorders_count_once_and_unsold_deliveries_left_out(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    {
        let mut d = t.od.lock().unwrap();
        // backorder of sale 3, and an outgoing picking with no sale order
        d.pickings
            .insert(16, pick(1, "done", "2026-11-06 10:00:00", 3));
        d.pickings.insert(
            17,
            Picking {
                sale: None,
                ..pick(1, "done", "2026-11-06 11:00:00", 0)
            },
        );
    }
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    let rows = t.rows(r.id).await;
    assert_eq!(
        rows.iter().map(|r| r.ext_id.as_str()).collect::<Vec<_>>(),
        ["11", "12", "13", "16"]
    );
    assert_eq!(
        rows[3].amount, None,
        "sale 3 is counted on its first delivery only"
    );
    let unmatched: String = sqlx::query_scalar(
        "SELECT sum(amount)::text FROM report_rows WHERE run_id = $1 AND match_state = 'unmatched'",
    )
    .bind(r.id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(unmatched, "300.30");
}

#[sqlx::test]
async fn wf05_unsafe_netsuite_id_never_reaches_a_url(pool: PgPool) {
    let t = t(pool).await;
    t.basic();
    t.ns.lock()
        .unwrap()
        .invoices
        .push(inv("..", "703", "2026-11-07"));
    let r = t
        .run(super::FULFILLED, "UTC", "2026-11-02", "2026-11-08")
        .await;
    t.exec(&r, &BIG, 1).await.unwrap();
    assert_eq!(t.status(r.id).await.0, "failed");
    assert!(
        !t.ns
            .lock()
            .unwrap()
            .seen
            .iter()
            .any(|s| s.uri.contains("/invoice/.."))
    );
}
