//! WF-12 engine (WAVE2-PLAN §4.4 tests): trial balances read per provider against fakes, sums,
//! balance and mapping checks in SQL, totals per currency, eliminations from WF-09, readiness and
//! staleness. HTTP rules and the CSV live in `tests/api/wf12_close_pack.rs`.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{Reader, Source, execute, execute_capped, repo};
use crate::{
    integrations::{group_runs, providers::SinkClient},
    workflows::{
        wf01_purchase::fake_netsuite,
        wf09_ic_recon::fake_odoo::{self, Line},
    },
};

const END: &str = "2026-10-31";

struct T {
    pool: PgPool,
    ws: Uuid,
    conn: Uuid,
    a: Uuid,
    b: Uuid,
}

async fn t(pool: PgPool) -> T {
    let (ws, conn, a, b): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('cp@x.io', 'C', 'P', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'cp', id FROM u RETURNING id),
              c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT c.workspace_id, c.id, '1', 'HQ', 'USD', u.id FROM c, u RETURNING id),
              b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT c.workspace_id, c.id, '2', 'Mfg', 'USD', u.id FROM c, u RETURNING id)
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

/// A posted line of company `company` on `account` (balance in company currency).
fn l(id: i64, company: i64, account: i64, date: &'static str, balance: &'static str) -> Line {
    Line {
        id,
        company,
        partner: 0,
        account,
        state: "posted",
        date,
        currency: (1, "USD"),
        amount_currency: balance,
        mv: "MV",
        r#ref: "",
    }
}

/// HQ: cash 101 = 100.10 + 200.20 − 50.05, revenue 400 = −250.25 (balanced). Mfg: cash 101
/// 80.00, payable 200 −80.00. Draft and after-period lines are never read.
fn ledger() -> Vec<Line> {
    vec![
        l(1, 1, 101, "2026-10-01", "100.10"),
        l(2, 1, 101, "2026-10-05", "200.20"),
        l(3, 1, 101, "2026-10-09", "-50.05"),
        l(4, 1, 400, "2026-10-09", "-250.25"),
        l(5, 2, 101, "2026-10-02", "80.00"),
        l(6, 2, 200, "2026-10-02", "-80.00"),
        Line {
            state: "draft",
            ..l(7, 1, 101, "2026-10-03", "999.00")
        },
        l(8, 1, 101, "2026-11-01", "777.00"),
    ]
}

impl T {
    fn src(&self, entity: Uuid, scope: &str, currency: &str) -> Source {
        Source {
            entity,
            connection: self.conn,
            connection_active: true,
            scope: scope.into(),
            currency: currency.into(),
        }
    }

    async fn pack(&self) -> repo::PackRow {
        let (gr, _) = group_runs::start(
            &self.pool,
            self.ws,
            super::WORKFLOW_KEY,
            Some(END.parse().unwrap()),
            &json!({ "n": Uuid::now_v7() }),
            None,
        )
        .await
        .unwrap();
        repo::insert_pack(&self.pool, self.ws, gr, END.parse().unwrap())
            .await
            .unwrap();
        repo::pack(&self.pool, self.ws, gr).await.unwrap().unwrap()
    }

    /// Run a pack over both entities with one reader each.
    async fn go(&self, ra: Reader<'_>, rb: Reader<'_>) -> (repo::PackRow, String) {
        let p = self.pack().await;
        let st = execute(
            &self.pool,
            self.ws,
            &p,
            vec![
                (self.src(self.a, "1", "USD"), ra),
                (self.src(self.b, "2", "USD"), rb),
            ],
        )
        .await
        .unwrap();
        (p, st)
    }

    async fn group_account(&self, code: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO group_accounts (workspace_id, code, name, class) VALUES ($1, $2, 'G ' || $2, 'asset')
             RETURNING id",
        )
        .bind(self.ws)
        .bind(code)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn map(&self, entity: Uuid, ext: &str, acc: Uuid) {
        sqlx::query(
            "INSERT INTO group_account_maps (workspace_id, entity_id, account_ext_id, group_account_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(self.ws)
        .bind(entity)
        .bind(ext)
        .bind(acc)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Map every fixture account of both entities: 101 → G1000, 200 → G2000, 400 → G4000.
    async fn map_all(&self) {
        for (ext, code) in [("101", "1000"), ("200", "2000"), ("400", "4000")] {
            let g = self.group_account(code).await;
            for e in [self.a, self.b] {
                self.map(e, ext, g).await;
            }
        }
    }

    async fn lines(&self, p: &repo::PackRow, entity: Uuid) -> Vec<(String, String, String)> {
        sqlx::query_as(
            "SELECT account_ext_id, debit::text, credit::text FROM close_pack_lines
             WHERE workspace_id = $1 AND pack_id = $2 AND entity_id = $3 ORDER BY account_ext_id",
        )
        .bind(self.ws)
        .bind(p.id)
        .bind(entity)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn status_of(&self, p: &repo::PackRow, entity: Uuid) -> String {
        repo::entities(&self.pool, self.ws, p.id)
            .await
            .unwrap()
            .into_iter()
            .find(|e| e.entity_id == entity)
            .unwrap()
            .status
    }

    async fn totals(&self, p: &repo::PackRow) -> Vec<(Option<String>, String, String, String)> {
        repo::totals(&self.pool, self.ws, p.id)
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.code, r.currency_ref, r.debit, r.credit))
            .collect()
    }

    async fn pack_status(&self, p: &repo::PackRow) -> String {
        repo::pack(&self.pool, self.ws, p.group_run_id)
            .await
            .unwrap()
            .unwrap()
            .status
    }
}

#[sqlx::test]
async fn wf12_tb_sum_in_sql_matches_fixture(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let (p, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "ready");
    assert_eq!(
        t.lines(&p, t.a).await,
        vec![
            ("101".into(), "250.25".into(), "0".into()),
            ("400".into(), "0".into(), "250.25".into()),
        ]
    );
    assert_eq!(t.status_of(&p, t.a).await, "fetched");
    assert_eq!(
        t.totals(&p).await,
        vec![
            (
                Some("1000".into()),
                "USD".into(),
                "330.25".into(),
                "0".into()
            ),
            (
                Some("2000".into()),
                "USD".into(),
                "0".into(),
                "80.00".into()
            ),
            (
                Some("4000".into()),
                "USD".into(),
                "0".into(),
                "250.25".into()
            ),
        ]
    );
    // the read asked Odoo for posted lines of one company up to the period end
    let calls = odoo.lock().unwrap().calls.clone();
    let (_, body) = calls
        .iter()
        .find(|(m, _)| m == "account.move.line/search_read")
        .unwrap();
    assert!(body["domain"].to_string().contains("parent_state"));
    assert!(body["domain"].to_string().contains(END));
}

#[sqlx::test]
async fn wf12_unbalanced_entity_flagged(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (c, odoo) = fake_odoo::start().await;
    let mut rows = ledger();
    rows.push(l(9, 2, 101, "2026-10-03", "0.01"));
    odoo.lock().unwrap().lines = rows;
    let (p, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "collecting", "an unbalanced entity keeps the pack open");
    assert_eq!(t.status_of(&p, t.b).await, "unbalanced");
    // shown, not used: totals hold HQ only
    assert_eq!(
        t.totals(&p).await,
        vec![
            (
                Some("1000".into()),
                "USD".into(),
                "250.25".into(),
                "0".into()
            ),
            (
                Some("4000".into()),
                "USD".into(),
                "0".into(),
                "250.25".into()
            ),
        ]
    );
    assert_eq!(t.lines(&p, t.b).await.len(), 2, "its lines are kept");
}

#[sqlx::test]
async fn wf12_unmapped_account_listed_not_dropped(pool: PgPool) {
    let t = t(pool).await;
    let cash = t.group_account("1000").await;
    t.map(t.a, "101", cash).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let (p, st) = t.go(Reader::Odoo(&c), Reader::NotSupported).await;
    assert_eq!(st, "collecting");
    assert_eq!(t.status_of(&p, t.a).await, "unmapped");
    let ents = repo::entities(&t.pool, t.ws, p.id).await.unwrap();
    let a = ents.iter().find(|e| e.entity_id == t.a).unwrap();
    assert_eq!(a.unmapped_accounts, vec!["400".to_string()]);
    // the unmapped balance stays in the totals with no group account
    assert_eq!(
        t.totals(&p).await,
        vec![
            (
                Some("1000".into()),
                "USD".into(),
                "250.25".into(),
                "0".into()
            ),
            (None, "USD".into(), "0".into(), "250.25".into()),
        ]
    );
}

#[sqlx::test]
async fn wf12_group_totals_per_currency_no_fx(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let p = t.pack().await;
    let st = execute(
        &t.pool,
        t.ws,
        &p,
        vec![
            (t.src(t.a, "1", "USD"), Reader::Odoo(&c)),
            (t.src(t.b, "2", "KES"), Reader::Odoo(&c)),
        ],
    )
    .await
    .unwrap();
    assert_eq!(st, "ready");
    // cash: USD 250.25 and KES 80.00 side by side, never added together
    let cash: Vec<_> = t
        .totals(&p)
        .await
        .into_iter()
        .filter(|r| r.0.as_deref() == Some("1000"))
        .collect();
    assert_eq!(
        cash,
        vec![
            (
                Some("1000".into()),
                "KES".into(),
                "80.00".into(),
                "0".into()
            ),
            (
                Some("1000".into()),
                "USD".into(),
                "250.25".into(),
                "0".into()
            ),
        ]
    );
}

/// A finished WF-09 run between HQ and Mfg for `end` with lines (side, result, amount).
async fn ic_run(t: &T, end: &str, lines: &[(&str, &str, &str)]) -> Uuid {
    let (gr, _) = group_runs::start(
        &t.pool,
        t.ws,
        "wf09_ic_recon",
        Some(end.parse().unwrap()),
        &json!({ "end": end, "n": Uuid::now_v7() }),
        None,
    )
    .await
    .unwrap();
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ic_recon_runs (workspace_id, group_run_id, entity_id, counterparty_entity_id, period_end)
         VALUES ($1, $2, $3, $4, $5::date) RETURNING id",
    )
    .bind(t.ws)
    .bind(gr)
    .bind(t.a)
    .bind(t.b)
    .bind(end)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1, $2, 'wf09_ic_recon', 'succeeded', now()) RETURNING id",
    )
    .bind(t.ws)
    .bind(t.conn)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    for (i, (side, result, amount)) in lines.iter().enumerate() {
        sqlx::query(
            "WITH x AS (INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
                            fetched_at, raw)
                        VALUES ($1, $2, $3, 'gl_line', $4, now(), '{}') RETURNING id)
             INSERT INTO ic_recon_lines (workspace_id, run_id, side, record_id, currency_ref, amount,
                 doc_date, result, match_no)
             SELECT $1, $5, $6, x.id, 'USD', $7::numeric, '2026-10-10', $8,
                    CASE WHEN $8 IN ('matched', 'timing') THEN 1 END FROM x",
        )
        .bind(t.ws)
        .bind(t.conn)
        .bind(rr)
        .bind(format!("{end}-{i}"))
        .bind(run)
        .bind(*side)
        .bind(*amount)
        .bind(*result)
        .execute(&t.pool)
        .await
        .unwrap();
    }
    group_runs::add_source(&t.pool, t.ws, gr, t.a, None)
        .await
        .unwrap();
    group_runs::finish_source(&t.pool, t.ws, gr, t.a, Some(rr), "succeeded", None)
        .await
        .unwrap();
    group_runs::finish(&t.pool, t.ws, gr).await.unwrap();
    gr
}

#[sqlx::test]
async fn wf12_elimination_list_from_wf09_matched_only(pool: PgPool) {
    let t = t(pool).await;
    let oct = ic_run(
        &t,
        END,
        &[
            ("a", "matched", "1000.00"),
            ("b", "matched", "-1000.00"),
            ("a", "timing", "250.00"),
            ("b", "timing", "-250.00"),
            ("a", "unmatched", "400.00"),
        ],
    )
    .await;
    ic_run(
        &t,
        "2026-09-30",
        &[("a", "matched", "5.00"), ("b", "matched", "-5.00")],
    )
    .await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let (p, _) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    let el = repo::eliminations(&t.pool, t.ws, p.period_end)
        .await
        .unwrap();
    assert_eq!(el.len(), 1, "{el:?}");
    assert_eq!(
        (
            el[0].ic_recon_run_id,
            el[0].entity_id,
            el[0].currency_ref.as_str(),
            el[0].amount.as_str()
        ),
        (oct, t.a, "USD", "1000.00")
    );
    // nothing is posted anywhere: only Odoo reads were sent
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(calls.iter().all(|(m, _)| m.ends_with("/search_read")));
}

#[sqlx::test]
async fn wf12_missing_entity_pack_not_ready(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    odoo.lock().unwrap().fail = Some(503);
    let (p, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "collecting");
    // the first read failed: that entity is missing, the other one is in
    let mut s = vec![t.status_of(&p, t.a).await, t.status_of(&p, t.b).await];
    s.sort();
    assert_eq!(s, vec!["fetched", "missing"]);
    let g: String = sqlx::query_scalar("SELECT status FROM group_runs WHERE id = $1")
        .bind(p.group_run_id)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(g, "partial");
    let src = group_runs::sources(&t.pool, t.ws, p.group_run_id)
        .await
        .unwrap();
    assert!(
        src.iter()
            .any(|s| s.reason.as_deref() == Some("read_failed"))
    );
    // a paused-in-ERP / unsupported entity is missing too, never assumed zero
    let (p, st) = t.go(Reader::Odoo(&c), Reader::NotSupported).await;
    assert_eq!(st, "collecting");
    assert_eq!(t.status_of(&p, t.b).await, "missing");
}

#[sqlx::test]
async fn wf12_stale_when_ledger_changed_after_fetch(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let (first, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "ready");
    // same ledger read again: the first pack is still good
    let (second, _) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(t.pack_status(&first).await, "ready");
    // a back-dated posting lands after the fetch: earlier packs of the period go stale
    odoo.lock().unwrap().lines.extend([
        l(10, 1, 101, "2026-10-20", "10.00"),
        l(11, 1, 400, "2026-10-20", "-10.00"),
    ]);
    let (third, st) = t.go(Reader::Odoo(&c), Reader::Odoo(&c)).await;
    assert_eq!(st, "ready");
    assert_eq!(t.pack_status(&first).await, "stale");
    assert_eq!(t.pack_status(&second).await, "stale");
    assert_eq!(t.pack_status(&third).await, "ready");
}

#[sqlx::test]
async fn wf12_erpnext_gl_entries_summed(pool: PgPool) {
    use crate::integrations::providers::erpnext::fake as ef;
    let t = t(pool).await;
    t.map_all().await;
    let (base, e) = ef::start().await;
    let ec = ef::client(&base);
    ef::script(
        &e,
        200,
        json!({"data": [
            {"name": "ACC-GLE-1", "account": "101", "debit": 80.5, "credit": 0},
            {"name": "ACC-GLE-2", "account": "200", "debit": 0, "credit": 80.5}
        ]}),
    );
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let (p, st) = t.go(Reader::Odoo(&c), Reader::ErpNext(&ec)).await;
    assert_eq!(st, "ready");
    assert_eq!(
        t.lines(&p, t.b).await,
        vec![
            ("101".into(), "80.5".into(), "0".into()),
            ("200".into(), "0".into(), "80.5".into()),
        ]
    );
    let calls = ef::calls(&e);
    assert!(calls.iter().all(|s| s.method == "GET"));
    assert!(calls[0].path.contains("GL%20Entry"), "{}", calls[0].path);
}

#[sqlx::test]
async fn wf12_netsuite_lines_partial_at_ceiling_is_missing(pool: PgPool) {
    let t = t(pool).await;
    t.map_all().await;
    let (sink, ns) = fake_netsuite::start().await;
    let SinkClient::NetSuite(nc) = sink else {
        panic!("netsuite client")
    };
    let row = |txn: i64, acct: &str, d: &str, c: &str| json!({"txn": txn.to_string(), "line": acct, "account": acct, "debit": d, "credit": c});
    ns.lock().unwrap().suiteql.push_back((
        200,
        json!({"items": [row(1, "101", "12.00", "0"), row(1, "200", "0", "12.00")], "hasMore": false}),
    ));
    ns.lock().unwrap().suiteql.push_back((
        200,
        json!({"items": [row(2, "101", "1.00", "0"), row(2, "200", "0", "1.00")], "hasMore": true}),
    ));
    let (c, odoo) = fake_odoo::start().await;
    odoo.lock().unwrap().lines = ledger();
    let p = t.pack().await;
    let st = execute(
        &t.pool,
        t.ws,
        &p,
        vec![
            (t.src(t.a, "1", "USD"), Reader::Odoo(&c)),
            (t.src(t.b, "2", "USD"), Reader::NetSuite(&nc)),
        ],
    )
    .await
    .unwrap();
    let src = group_runs::sources(&t.pool, t.ws, p.group_run_id)
        .await
        .unwrap();
    assert_eq!(st, "ready", "{src:?}");
    assert_eq!(
        t.lines(&p, t.b).await,
        vec![
            ("101".into(), "12.00".into(), "0".into()),
            ("200".into(), "0".into(), "12.00".into()),
        ]
    );
    let seen = ns.lock().unwrap().seen.clone();
    let q: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert!(q["q"].as_str().unwrap().contains("tl.subsidiary = 2"));
    assert!(
        seen.iter()
            .all(|s| s.method == "POST" && s.uri.contains("/query/v1/suiteql"))
    );
    // truncated at the row ceiling: the entity is missing, never a partial trial balance
    let p = t.pack().await;
    let st = execute_capped(
        &t.pool,
        t.ws,
        &p,
        vec![(t.src(t.b, "2", "USD"), Reader::NetSuite(&nc))],
        2,
    )
    .await
    .unwrap();
    assert_eq!(st, "collecting");
    assert_eq!(t.status_of(&p, t.b).await, "missing");
}

#[sqlx::test]
async fn wf12_fake_ledger_balanced_per_provider(pool: PgPool) {
    let t = t(pool).await;
    let (p, _) = t.go(Reader::Fake("odoo"), Reader::Fake("erpnext")).await;
    for e in [t.a, t.b] {
        assert_eq!(
            t.status_of(&p, e).await,
            "unmapped",
            "balanced, nothing mapped yet"
        );
    }
    let rows: (String, String) = sqlx::query_as(
        "SELECT sum(debit)::text, sum(credit)::text FROM close_pack_lines WHERE pack_id = $1",
    )
    .bind(p.id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(rows.0, rows.1);
}
