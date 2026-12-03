//! WF-21 engine (WAVE2-PLAN §4.13 tests): reads against fakes, normalisation of inverse rates in
//! SQL, tolerance compare in SQL, missing rates listed not cased, no ERP writes, workspaces never
//! mixed. HTTP rules live in `tests/api/wf21_fx_rates.rs`.

use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{dto::TolInput, fake_odoo, finish, read_source, repo, start};
use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    workflows::{wf09_ic_recon::Reader, wf14_vendor_dedupe::repo::pending},
};

struct T {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    odoo: Uuid,
    erp: Uuid,
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
}

fn p(b: &str, q: &str) -> (String, String) {
    (b.into(), q.into())
}

/// Retail (Odoo, KES) and Distribution (ERPNext, KES).
async fn t(pool: PgPool, name: &str) -> T {
    let (ws, user, odoo, erp): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ($1 || '@x.io', 'A', 'R', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT $1, id FROM u RETURNING id),
              co AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              ce AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, 'erpnext', 'e', '{}', u.id, 'active' FROM w, u RETURNING id),
              a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, co.id, '1', 'Retail', 'KES', u.id FROM co, u RETURNING id),
              b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, ce.id, 'Dist', 'Distribution', 'KES', u.id FROM co, ce, u RETURNING id)
         SELECT co.workspace_id, u.id, a.id, b.id FROM co, u, a, b",
    )
    .bind(name)
    .fetch_one(&pool)
    .await
    .unwrap();
    T {
        pool,
        ws,
        user,
        odoo,
        erp,
    }
}

impl T {
    async fn tolerance(&self, rows: &[(&str, &str, &str)]) {
        let rows: Vec<TolInput> = rows
            .iter()
            .map(|(b, q, pct)| TolInput {
                base_ref: (*b).into(),
                quote_ref: (*q).into(),
                tolerance_pct: Decimal::from_str(pct).unwrap(),
            })
            .collect();
        let mut tx = self.pool.begin().await.unwrap();
        repo::replace(&mut tx, self.ws, &rows, self.user)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    async fn go_with<'a>(
        &self,
        pairs: Option<&[(String, String)]>,
        pick: impl Fn(Uuid) -> Reader<'a>,
    ) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, new, any) = start(&mut c, self.ws, day(), pairs, None).await.unwrap();
        assert!(new && any);
        for s in pending(&self.pool, self.ws, gr).await.unwrap() {
            read_source(&self.pool, self.ws, gr, day(), &s, pick(s.entity_id))
                .await
                .unwrap();
        }
        (gr, finish(&self.pool, self.ws, gr).await.unwrap())
    }

    /// Fake Odoo for Retail, fake ERPNext for Distribution.
    async fn go(&self, pairs: Option<&[(String, String)]>) -> (Uuid, String) {
        let odoo = self.odoo;
        self.go_with(pairs, move |e| {
            if e == odoo {
                Reader::Fake("odoo")
            } else {
                Reader::Fake("erpnext")
            }
        })
        .await
    }

    /// `(pair, entity name, rate, state)` of a run.
    async fn lines(&self, gr: Uuid) -> Vec<(String, String, Option<String>, String)> {
        sqlx::query_as(
            "SELECT l.base_ref || '/' || l.quote_ref, e.legal_name, trim_scale(l.rate)::text, l.state
             FROM fx_rate_lines l JOIN group_entities e ON e.id = l.entity_id
             WHERE l.workspace_id = $1 AND l.group_run_id = $2
             ORDER BY l.base_ref, l.quote_ref, e.legal_name",
        )
        .bind(self.ws)
        .bind(gr)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn cases(&self) -> Vec<(String, String, Uuid, Value)> {
        sqlx::query_as(
            "SELECT subject_ref, status, entity_id, evidence FROM review_cases
             WHERE workspace_id = $1 AND workflow_key = 'wf21_fx_rates' ORDER BY created_at, subject_ref",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn line(
    pair: &str,
    who: &str,
    rate: Option<&str>,
    state: &str,
) -> (String, String, Option<String>, String) {
    (pair.into(), who.into(), rate.map(Into::into), state.into())
}

#[sqlx::test]
async fn wf21_same_rate_no_case(pool: PgPool) {
    let t = t(pool, "fx").await;
    let (gr, status) = t.go(Some(&[p("USD", "KES")])).await;
    assert_eq!(status, "succeeded");
    assert_eq!(
        t.lines(gr).await,
        [
            line("USD/KES", "Distribution", Some("125"), "equal"),
            line("USD/KES", "Retail", Some("125"), "equal"),
        ]
    );
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf21_inverse_orientation_normalized_sql(pool: PgPool) {
    let t = t(pool, "fx").await;
    // Odoo keeps "1 KES = 0.008 USD" as read; ERPNext "1 USD = 125 KES"
    let (gr, _) = t.go(Some(&[p("KES", "USD")])).await;
    let read: Vec<(String, String)> = sqlx::query_as(
        "SELECT item_ref, amount::text FROM ext_records
         WHERE workspace_id = $1 AND kind = 'currency_rate' AND item_ref LIKE '%USD%' ORDER BY item_ref",
    )
    .bind(t.ws)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        read,
        [p("KES/USD", "0.008"), p("USD/KES", "125")],
        "stored as read"
    );
    // asked the other way round: ERPNext's 125 is inverted in SQL, exactly 0.008
    assert_eq!(
        t.lines(gr).await,
        [
            line("KES/USD", "Distribution", Some("0.008"), "equal"),
            line("KES/USD", "Retail", Some("0.008"), "equal"),
        ]
    );
    // no pairs asked: every pair read, base = the code that is not a functional currency
    let (gr, _) = t.go(None).await;
    let pairs: Vec<String> = t.lines(gr).await.into_iter().map(|l| l.0).collect();
    assert!(pairs.contains(&"USD/KES".into()), "{pairs:?}");
    assert!(pairs.contains(&"JPY/KES".into()), "{pairs:?}");
    assert!(!pairs.contains(&"KES/USD".into()), "{pairs:?}");
}

#[sqlx::test]
async fn wf21_tolerance_in_sql(pool: PgPool) {
    let t = t(pool, "fx").await;
    // KES/JPY: 1.2 vs 1.212 = exactly 1 %; EUR: 1/0.007 = 142.857… vs 140 = 2.0408… %
    let asked = [p("KES", "JPY"), p("EUR", "KES")];
    t.tolerance(&[("JPY", "KES", "1"), ("EUR", "KES", "2")])
        .await;
    let (gr, _) = t.go(Some(&asked)).await;
    let lines = t.lines(gr).await;
    assert_eq!(
        lines.iter().map(|l| (&*l.0, &*l.3)).collect::<Vec<_>>(),
        [
            ("EUR/KES", "differs"),
            ("EUR/KES", "differs"),
            ("KES/JPY", "within_tolerance"),
            ("KES/JPY", "within_tolerance"),
        ],
        "the boundary is inside; a tolerance set for the other orientation applies"
    );
    assert_eq!(lines[1].2.as_deref(), Some("142.8571428571428571"));
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    let (subject, status, entity, ev) = &cases[0];
    assert_eq!(subject, "fx:EUR/KES:2026-11-30");
    assert_eq!(status, "open");
    assert_eq!(*entity, t.erp, "first entity by name acts");
    assert_eq!(ev["summary"], "EUR/KES · 2026-11-30");
    assert_eq!(ev["rates"].as_array().unwrap().len(), 2);
    assert_eq!(ev["record_ids"].as_array().unwrap().len(), 2);
    // the view: spread in SQL, rounded for display
    let pairs = repo::pairs(&t.pool, t.ws, gr).await.unwrap();
    assert_eq!(pairs[0].spread_pct.as_deref(), Some("2.0408"));
    assert!(pairs[0].case_id.is_some());
    assert_eq!(pairs[1].spread_pct.as_deref(), Some("1"));
    // just under the boundary differs; a second run keeps one open case per subject
    t.tolerance(&[("JPY", "KES", "0.99"), ("EUR", "KES", "2")])
        .await;
    let (gr, _) = t.go(Some(&asked)).await;
    assert!(t.lines(gr).await.iter().all(|l| l.3 == "differs"));
    assert_eq!(t.cases().await.len(), 2);
    // a failed read: partial run, cases stay open (a missing entity proves nothing)
    let odoo = t.odoo;
    let broken = ProviderError {
        class: ErrorClass::Transient,
        detail: "down".into(),
        code: None,
        http_status: Some(503),
    };
    let (_, status) = t
        .go_with(Some(&asked), |e| {
            if e == odoo {
                Reader::Broken(broken.clone())
            } else {
                Reader::Fake("erpnext")
            }
        })
        .await;
    assert_eq!(status, "partial");
    assert!(t.cases().await.iter().all(|c| c.1 == "open"));
    // tolerance raised: a fully succeeded run resolves both
    t.tolerance(&[("JPY", "KES", "1"), ("EUR", "KES", "2.05")])
        .await;
    let (_, status) = t.go(Some(&asked)).await;
    assert_eq!(status, "succeeded");
    assert!(
        t.cases().await.iter().all(|c| c.1 == "resolved_verified"),
        "{:?}",
        t.cases().await
    );
}

#[sqlx::test]
async fn wf21_missing_date_rate_listed(pool: PgPool) {
    let t = t(pool, "fx").await;
    // GBP only in ERPNext; CHF in neither
    let (gr, status) = t.go(Some(&[p("GBP", "KES"), p("CHF", "KES")])).await;
    assert_eq!(status, "succeeded");
    assert_eq!(
        t.lines(gr).await,
        [
            line("CHF/KES", "Distribution", None, "missing"),
            line("CHF/KES", "Retail", None, "missing"),
            line("GBP/KES", "Distribution", Some("160"), "equal"),
            line("GBP/KES", "Retail", None, "missing"),
        ]
    );
    assert!(
        t.cases().await.is_empty(),
        "missing rates are listed, not cased"
    );
    let pairs = repo::pairs(&t.pool, t.ws, gr).await.unwrap();
    assert!(
        pairs
            .iter()
            .all(|p| p.state == "missing" && p.spread_pct.is_none())
    );
    // a rate of another date is not this date's rate
    let other: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ext_records WHERE workspace_id = $1 AND kind = 'currency_rate'
           AND doc_date <> $2",
    )
    .bind(t.ws)
    .bind(day())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(other, 0);
}

#[sqlx::test]
async fn wf21_no_writes(pool: PgPool) {
    let t = t(pool, "fx").await;
    let (c, odoo) = fake_odoo::start().await;
    {
        let mut d = odoo.lock().unwrap();
        d.models.insert(
            "res.company".into(),
            vec![json!({"id": 1, "currency_id": [1, "KES"]})],
        );
        d.models.insert(
            "res.currency".into(),
            vec![
                json!({"id": 1, "name": "KES"}),
                json!({"id": 2, "name": "USD"}),
            ],
        );
        d.models.insert(
            "res.currency.rate".into(),
            vec![json!({"id": 9, "name": "2026-11-30", "rate": 0.008,
                        "currency_id": [2, "USD"], "company_id": [1, "Retail"]})],
        );
    }
    let o = t.odoo;
    let (gr, _) = t
        .go_with(Some(&[p("USD", "KES")]), |e| {
            if e == o {
                Reader::Odoo(&c)
            } else {
                Reader::Fake("erpnext")
            }
        })
        .await;
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|(p, _)| p.ends_with("/search_read")),
        "{calls:?}"
    );
    let rates = &calls
        .iter()
        .find(|(p, _)| p == "res.currency.rate/search_read")
        .unwrap()
        .1;
    assert!(rates["domain"].to_string().contains("2026-11-30"));
    assert!(rates["domain"].to_string().contains("company_id"));
    // the real Odoo read feeds the same SQL
    assert_eq!(
        t.lines(gr).await,
        [
            line("USD/KES", "Distribution", Some("125"), "equal"),
            line("USD/KES", "Retail", Some("125"), "equal"),
        ]
    );
    // nothing but Sayla rows changed: no job, no execution, no outbound write
    let execs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM workflow_executions WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(execs, 0);
}

#[sqlx::test]
async fn wf21_other_workspace_never_mixed(pool: PgPool) {
    let t1 = t(pool.clone(), "fx").await;
    t1.go(Some(&[p("EUR", "KES")])).await;
    assert_eq!(t1.cases().await.len(), 1);
    t1.tolerance(&[("EUR", "KES", "5")]).await;
    let t2 = t(pool, "other").await;
    assert!(repo::tolerances(&t2.pool, t2.ws).await.unwrap().is_empty());
    let (gr, _) = t2.go(Some(&[p("EUR", "KES")])).await;
    // t1's 5 % tolerance does not apply in t2: still differs there, with its own case
    assert!(t2.lines(gr).await.iter().all(|l| l.3 == "differs"));
    assert_eq!(t2.cases().await.len(), 1);
    assert_eq!(t1.cases().await.len(), 1);
    assert!(repo::run(&t2.pool, t2.ws, gr).await.unwrap().is_some());
    assert!(repo::run(&t1.pool, t1.ws, gr).await.unwrap().is_none());
}
