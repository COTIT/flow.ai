//! WF-09 engine (WAVE2-PLAN §4.1 tests): reads per provider against fakes, SQL matching, cases,
//! group run status and data age. HTTP rules live in `tests/api/wf09_ic_recon.rs`.

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Reader, Side, execute, execute_capped, fake_odoo, repo};
use crate::{
    integrations::{group_runs, providers::SinkClient},
    workflows::wf01_purchase::fake_netsuite,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    conn: Uuid,
    a: Uuid,
    b: Uuid,
}

const END: &str = "2026-10-31";

async fn t(pool: PgPool) -> T {
    let (ws, conn, a, b): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('ic@x.io', 'I', 'C', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'ic', id FROM u RETURNING id),
              c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT c.workspace_id, c.id, '1', 'HQ', 'USD', u.id FROM c, u RETURNING id),
              b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT c.workspace_id, c.id, '2', 'Mfg', 'USD', u.id FROM c, u RETURNING id),
              x AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id, counterparty_entity_id,
                        partner_ext_id, receivable_account_ref, created_by)
                    SELECT c.workspace_id, a.id, b.id, '20', '121', u.id FROM c, a, b, u),
              y AS (INSERT INTO group_entity_counterparties (workspace_id, entity_id, counterparty_entity_id,
                        partner_ext_id, payable_account_ref, created_by)
                    SELECT c.workspace_id, b.id, a.id, '10', '221', u.id FROM c, a, b, u)
         SELECT c.workspace_id, c.id, a.id, b.id FROM c, a, b",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    T {
        pool,
        ws,
        conn,
        a,
        b,
    }
}

/// A line of A's books (company 1, partner 20, receivable 121).
fn la(
    id: i64,
    date: &'static str,
    cur: &'static str,
    amt: &'static str,
    mv: &'static str,
) -> fake_odoo::Line {
    fake_odoo::Line {
        id,
        company: 1,
        partner: 20,
        account: 121,
        state: "posted",
        date,
        currency: (if cur == "USD" { 1 } else { 2 }, cur),
        amount_currency: amt,
        mv,
        r#ref: "",
    }
}

/// A line of B's books (company 2, partner 10, payable 221) with the vendor ref.
fn lb(
    id: i64,
    date: &'static str,
    cur: &'static str,
    amt: &'static str,
    r: &'static str,
) -> fake_odoo::Line {
    fake_odoo::Line {
        company: 2,
        partner: 10,
        account: 221,
        r#ref: r,
        mv: "BILL",
        ..la(id, date, cur, amt, "")
    }
}

impl T {
    async fn run(&self) -> repo::RunRow {
        let (gr, _) = group_runs::start(
            &self.pool,
            self.ws,
            super::WORKFLOW_KEY,
            None,
            &json!({ "n": Uuid::now_v7() }),
            None,
        )
        .await
        .unwrap();
        let end: NaiveDate = END.parse().unwrap();
        repo::insert_run(&self.pool, self.ws, gr, self.a, self.b, end)
            .await
            .unwrap();
        repo::run(&self.pool, self.ws, gr).await.unwrap().unwrap()
    }

    fn side(
        &self,
        entity: Uuid,
        scope: &'static str,
        partner: &'static str,
        acct: &'static [String],
    ) -> Side<'static> {
        Side {
            entity,
            connection: self.conn,
            active: true,
            connection_active: true,
            scope,
            partner,
            accounts: acct,
            currency: "USD",
        }
    }

    async fn go(&self, ra: Reader<'_>, rb: Reader<'_>) -> (repo::RunRow, String) {
        let run = self.run().await;
        let (a, b) = (
            self.side(self.a, "1", "20", acct_a()),
            self.side(self.b, "2", "10", acct_b()),
        );
        let st = execute(&self.pool, self.ws, &run, (&a, ra), (&b, rb))
            .await
            .unwrap();
        (run, st)
    }

    async fn results(&self, run: &repo::RunRow) -> Vec<(String, String, Option<i32>)> {
        repo::lines(&self.pool, self.ws, run, None)
            .await
            .unwrap()
            .into_iter()
            .map(|l| (l.side, l.result, l.match_no))
            .collect()
    }

    async fn cases(&self, status: &str) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT reason, subject_ref FROM review_cases
             WHERE workspace_id = $1 AND workflow_key = 'wf09_ic_recon' AND status = $2 ORDER BY subject_ref",
        )
        .bind(self.ws)
        .bind(status)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn acct_a() -> &'static [String] {
    Box::leak(Box::new(["121".to_string()]))
}

fn acct_b() -> &'static [String] {
    Box::leak(Box::new(["221".to_string()]))
}

fn net(rows: &[repo::NetRow]) -> Vec<(String, String, String, String)> {
    rows.iter()
        .map(|n| {
            (
                n.currency_ref.clone(),
                n.side_a.clone(),
                n.side_b.clone(),
                n.difference.clone(),
            )
        })
        .collect()
}

#[sqlx::test]
async fn wf09_matched_pair_no_case(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![
        la(1, "2026-10-10", "USD", "100.00", "INV/2026/0001"),
        lb(2, "2026-10-11", "USD", "-100.00", "INV-2026-0001"),
        // other partner, draft and after the window: never read
        fake_odoo::Line {
            partner: 99,
            ..la(3, "2026-10-10", "USD", "5", "X")
        },
        fake_odoo::Line {
            state: "draft",
            ..la(4, "2026-10-10", "USD", "5", "Y")
        },
    ];
    let (run, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "succeeded");
    assert_eq!(
        t.results(&run).await,
        vec![
            ("a".into(), "matched".into(), Some(1)),
            ("b".into(), "matched".into(), Some(1))
        ]
    );
    assert!(t.cases("open").await.is_empty());
    let n = repo::net(&t.pool, t.ws, run.id).await.unwrap();
    assert_eq!(
        net(&n),
        vec![(
            "USD".into(),
            "100.00".into(),
            "-100.00".into(),
            "0.00".into()
        )]
    );
}

#[sqlx::test]
async fn wf09_amount_diff_opens_one_case_per_line(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![
        la(1, "2026-10-10", "USD", "41200.00", "INV/2"),
        lb(2, "2026-10-12", "USD", "-39950.00", "INV/2"),
    ];
    let (run, _) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    let r: Vec<String> = t.results(&run).await.into_iter().map(|x| x.1).collect();
    assert_eq!(r, vec!["unmatched", "unmatched"]);
    let cases = t.cases("open").await;
    assert_eq!(cases.len(), 2);
    assert!(cases.iter().all(|(reason, _)| reason == "ic_unmatched"));
    assert!(
        cases
            .iter()
            .any(|(_, s)| *s == format!("ic:{}:{}:1", t.a, t.b))
    );
    assert!(
        cases
            .iter()
            .any(|(_, s)| *s == format!("ic:{}:{}:2", t.b, t.a))
    );
    // wf09_net_difference_sum_in_sql: a + b per currency, exact
    let n = repo::net(&t.pool, t.ws, run.id).await.unwrap();
    assert_eq!(
        net(&n),
        vec![(
            "USD".into(),
            "41200.00".into(),
            "-39950.00".into(),
            "1250.00".into()
        )]
    );
    // the line view links each line to its case
    let lines = repo::lines(&t.pool, t.ws, &run, Some("unmatched"))
        .await
        .unwrap();
    assert!(lines.iter().all(|l| l.case_id.is_some()));
}

#[sqlx::test]
async fn wf09_timing_difference_labelled_not_error(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![
        la(1, "2026-10-30", "USD", "50.00", "INV/3"),
        lb(2, "2026-11-02", "USD", "-50.00", ""),
        // after the period, no partner line on A: dropped, not a difference (D3)
        lb(3, "2026-11-03", "USD", "-7.00", "LATE"),
    ];
    let (run, _) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    let r: Vec<(String, String, Option<i32>)> = t.results(&run).await;
    assert_eq!(
        r,
        vec![
            ("a".into(), "timing".into(), Some(1)),
            ("b".into(), "timing".into(), Some(1))
        ]
    );
    assert!(
        t.cases("open").await.is_empty(),
        "timing is listed, not cased"
    );
    let n = repo::net(&t.pool, t.ws, run.id).await.unwrap();
    assert_eq!(
        net(&n),
        vec![("USD".into(), "50.00".into(), "0".into(), "50.00".into())]
    );
}

#[sqlx::test]
async fn wf09_currency_differs_never_converted(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![
        la(1, "2026-10-10", "USD", "100.00", "INV/4"),
        lb(2, "2026-10-10", "EUR", "-92.00", "INV/4"),
    ];
    let (run, _) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    let r: Vec<String> = t.results(&run).await.into_iter().map(|x| x.1).collect();
    assert_eq!(r, vec!["currency_differs", "currency_differs"]);
    assert!(
        t.cases("open")
            .await
            .iter()
            .all(|(r, _)| r == "ic_currency_differs")
    );
    let n = repo::net(&t.pool, t.ws, run.id).await.unwrap();
    assert_eq!(
        net(&n),
        vec![
            ("EUR".into(), "0".into(), "-92.00".into(), "-92.00".into()),
            ("USD".into(), "100.00".into(), "0".into(), "100.00".into())
        ]
    );
}

#[sqlx::test]
async fn wf09_duplicate_run_one_open_case_then_resolved(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![la(1, "2026-10-10", "USD", "10.00", "INV/5")];
    t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(t.cases("open").await.len(), 1, "one open case per subject");
    // B books the bill: the next succeeded run no longer shows the subject
    odoo.lock()
        .unwrap()
        .lines
        .push(lb(2, "2026-10-11", "USD", "-10.00", "INV/5"));
    t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert!(t.cases("open").await.is_empty());
    assert_eq!(t.cases("resolved_verified").await.len(), 1);
    let sys: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_case_decisions WHERE workspace_id = $1 AND actor_kind = 'system'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(sys, 1);
}

#[sqlx::test]
async fn wf09_each_entity_as_of_shown_and_failed_side_partial(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![la(1, "2026-10-10", "USD", "10.00", "INV/6")];
    let (run, st) = t.go(Reader::Odoo(&c), Reader::NotSupported).await;
    assert_eq!(st, "partial");
    let src = group_runs::sources(&t.pool, t.ws, run.group_run_id)
        .await
        .unwrap();
    let a = src.iter().find(|s| s.entity_id == t.a).unwrap();
    let b = src.iter().find(|s| s.entity_id == t.b).unwrap();
    assert!(a.as_of.is_some() && a.status == "succeeded");
    assert_eq!(
        (b.status.as_str(), b.reason.as_deref()),
        ("skipped", Some("not_supported"))
    );
    // a failed read: source failed with its reason, the other side still shown
    odoo.lock().unwrap().fail = Some(503);
    let (run, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "partial");
    let src = group_runs::sources(&t.pool, t.ws, run.group_run_id)
        .await
        .unwrap();
    assert!(
        src.iter()
            .any(|s| s.status == "failed" && s.reason.as_deref() == Some("read_failed"))
    );
}

#[sqlx::test]
async fn wf09_no_writes_any_side(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![la(1, "2026-10-10", "USD", "10.00", "INV/7")];
    t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|(p, _)| p.ends_with("/search_read")),
        "{calls:?}"
    );
}

#[sqlx::test]
async fn wf09_zoho_entity_open_docs_only_labelled(pool: PgPool) {
    use crate::integrations::providers::zoho::fake as zf;
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![la(1, "2026-10-10", "USD", "75.00", "INV/8")];
    let (base, z) = zf::start().await;
    let zc = zf::client(&base);
    {
        let mut s = z.lock().unwrap();
        s.api_replies.push_back((
            200,
            json!({"code": 0, "invoices": [], "page_context": {"has_more_page": false}}),
        ));
        s.api_replies.push_back((
            200,
            json!({"code": 0, "bills": [
                {"bill_id": "900", "bill_number": "INV/8", "date": "2026-10-11", "status": "open",
                 "currency_code": "USD", "balance": 75.0, "reference_number": "PO-1"},
                {"bill_id": "901", "bill_number": "OLD", "date": "2026-10-01", "status": "paid",
                 "currency_code": "USD", "balance": 0}
            ], "page_context": {"has_more_page": false}}),
        ));
    }
    let (run, st) = t.go(Reader::Odoo(&c), Reader::Zoho(&zc)).await;
    assert_eq!(st, "partial");
    let src = group_runs::sources(&t.pool, t.ws, run.group_run_id)
        .await
        .unwrap();
    let b = src.iter().find(|s| s.entity_id == t.b).unwrap();
    assert_eq!(
        (b.status.as_str(), b.reason.as_deref()),
        ("partial", Some("not_supported"))
    );
    // the open bill still matches A's invoice; nothing left over is called an error
    let r = t.results(&run).await;
    assert_eq!(r.len(), 2);
    assert!(r.iter().all(|x| x.1 == "matched"), "{r:?}");
    let calls = zf::api_calls(&z);
    assert!(calls.iter().all(|s| s.method == "GET"));
    assert!(calls.iter().any(|s| s.query.contains("vendor_id=10")));
}

#[sqlx::test]
async fn wf09_ns_suiteql_partial_at_ceiling(pool: PgPool) {
    let t = t(pool).await;
    let (sink, ns) = fake_netsuite::start().await;
    let SinkClient::NetSuite(nc) = sink else {
        panic!("netsuite client")
    };
    let row = |txn: i64, amt: &str| {
        json!({"txn": txn.to_string(), "line": "1", "tranid": format!("INV{txn}"),
               "trandate": "2026-10-10", "account": "221", "debit": "0", "credit": amt})
    };
    ns.lock().unwrap().suiteql.push_back((
        200,
        json!({"items": [row(1, "10.00"), row(2, "20.00")], "hasMore": true}),
    ));
    let (c, _odoo) = fake_odoo::start().await;
    let run = t.run().await;
    let (a, b) = (
        t.side(t.a, "1", "20", acct_a()),
        t.side(t.b, "2", "10", acct_b()),
    );
    let st = execute_capped(
        &t.pool,
        t.ws,
        &run,
        (&a, Reader::Odoo(&c)),
        (&b, Reader::NetSuite(&nc)),
        2,
    )
    .await
    .unwrap();
    assert_eq!(st, "partial");
    let src = group_runs::sources(&t.pool, t.ws, run.group_run_id)
        .await
        .unwrap();
    let b = src.iter().find(|s| s.entity_id == t.b).unwrap();
    assert_eq!(
        (b.status.as_str(), b.reason.as_deref()),
        ("partial", Some("row_ceiling"))
    );
    // credit read as a negative amount, set in SQL
    let amounts: Vec<String> = sqlx::query_scalar(
        "SELECT amount::text FROM ext_records WHERE workspace_id = $1 AND kind = 'gl_line' ORDER BY ext_id",
    )
    .bind(t.ws)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(amounts, vec!["-10.00", "-20.00"]);
    let seen = ns.lock().unwrap().seen.clone();
    let q: Value = serde_json::from_str(&seen[0].body).unwrap();
    assert!(
        q["q"]
            .as_str()
            .unwrap()
            .contains("tl.subsidiary = 2 AND tl.entity = 10")
    );
    assert!(
        seen.iter()
            .all(|s| s.method == "POST" && s.uri.contains("/query/v1/suiteql"))
    );
}

#[sqlx::test]
async fn wf09_erpnext_gl_entries_read(pool: PgPool) {
    use crate::integrations::providers::erpnext::fake as ef;
    let t = t(pool).await;
    let (base, e) = ef::start().await;
    let ec = ef::client(&base);
    ef::script(
        &e,
        200,
        json!({"data": [{"name": "ACC-GLE-1", "posting_date": "2026-10-11", "account": "IC - R",
            "party": "HQ", "voucher_type": "Purchase Invoice", "voucher_no": "INV/9",
            "debit_in_transaction_currency": 0, "credit_in_transaction_currency": 33.5,
            "transaction_currency": "USD", "debit": 0, "credit": 33.5}]}),
    );
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = vec![la(1, "2026-10-10", "USD", "33.50", "INV/9")];
    let (run, st) = t.go(Reader::Odoo(&c), Reader::ErpNext(&ec)).await;
    assert_eq!(st, "succeeded");
    let r: Vec<String> = t.results(&run).await.into_iter().map(|x| x.1).collect();
    assert_eq!(r, vec!["matched", "matched"]);
    let calls = ef::calls(&e);
    assert!(calls.iter().all(|s| s.method == "GET"));
}

#[sqlx::test]
async fn wf09_fake_ledger_gives_matched_timing_and_one_difference(pool: PgPool) {
    let t = t(pool).await;
    let (run, st) = t.go(Reader::Fake("odoo"), Reader::Fake("erpnext")).await;
    assert_eq!(st, "succeeded");
    let mut r: Vec<String> = t.results(&run).await.into_iter().map(|x| x.1).collect();
    r.sort();
    assert_eq!(
        r,
        vec!["matched", "matched", "timing", "timing", "unmatched"]
    );
    assert_eq!(t.cases("open").await.len(), 1);
    let n = repo::net(&t.pool, t.ws, run.id).await.unwrap();
    assert_eq!(
        net(&n),
        vec![(
            "USD".into(),
            "1650.00".into(),
            "-1000.00".into(),
            "650.00".into()
        )]
    );
}
