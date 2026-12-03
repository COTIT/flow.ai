//! WF-20 engine tests (WAVE2-PLAN §4.12): runs over the fake provider's open invoices and
//! unapplied payments in two entities; SQL match, case, ageing buckets, per-currency statement,
//! unconfirmed links, read-only provider calls.

use chrono::{Duration, Utc};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{begin, fetch, finish, read_source, repo};
use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    workflows::{
        testkit::kit, wf05_report::LIMITS, wf11_customer_view::sources::Source,
        wf14_vendor_dedupe::fake_odoo,
    },
};

struct W {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    odoo: (Uuid, Uuid),
    erp: (Uuid, Uuid),
    party: Uuid,
}

async fn conn_entity(
    pool: &PgPool,
    ws: Uuid,
    user: Uuid,
    provider: &str,
    scope: &str,
    name: &str,
) -> (Uuid, Uuid) {
    sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, status, created_by)
                    VALUES ($1, $2, $5, '{}', 'active', $4) RETURNING id)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT $1, c.id, $3, $5, 'KES', $4 FROM c RETURNING connection_id, id",
    )
    .bind(ws)
    .bind(provider)
    .bind(scope)
    .bind(user)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn link(
    pool: &PgPool,
    ws: Uuid,
    party: Uuid,
    entity: Uuid,
    ext: &str,
    status: &str,
    user: Uuid,
) {
    sqlx::query(
        "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
             status, decided_by, decided_at)
         VALUES ($1, $2, 'customer', $3, $4, 'manual', $5,
                 CASE WHEN $5 = 'suggested' THEN NULL ELSE $6 END,
                 CASE WHEN $5 = 'suggested' THEN NULL ELSE now() END)
         ON CONFLICT (workspace_id, party_id, entity_id, ext_id) DO UPDATE
         SET status = $5, decided_by = EXCLUDED.decided_by, decided_at = EXCLUDED.decided_at",
    )
    .bind(ws)
    .bind(party)
    .bind(entity)
    .bind(ext)
    .bind(status)
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
}

/// Odoo company 1 "Retail" and ERPNext company "Dist"; Duka Bora confirmed as Odoo 7 and
/// ERPNext CUST-0001.
async fn w(pool: PgPool, name: &str) -> W {
    let k = kit(&pool, name).await;
    let odoo = conn_entity(&pool, k.ws, k.requester, "odoo", "1", "Retail").await;
    let erp = conn_entity(&pool, k.ws, k.requester, "erpnext", "Dist", "Dist").await;
    let party: Uuid = sqlx::query_scalar(
        "INSERT INTO group_parties (workspace_id, kind, label) VALUES ($1, 'customer', 'Duka Bora') RETURNING id",
    )
    .bind(k.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    link(&pool, k.ws, party, odoo.1, "7", "confirmed", k.requester).await;
    link(
        &pool,
        k.ws,
        party,
        erp.1,
        "CUST-0001",
        "confirmed",
        k.requester,
    )
    .await;
    W {
        pool,
        ws: k.ws,
        user: k.requester,
        odoo,
        erp,
        party,
    }
}

impl W {
    /// One run over the fake rows; `erp_down` fails the ERPNext read. Returns (run, status).
    async fn run(&self, party: Option<Uuid>, erp_down: bool) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let run = begin(&mut c, self.ws, party, None, Some(self.user))
            .await
            .unwrap();
        let down = ProviderError {
            class: ErrorClass::Transient,
            detail: "down".into(),
            code: None,
            http_status: None,
        };
        for p in repo::pending(&self.pool, self.ws, run, party)
            .await
            .unwrap()
        {
            let src = Source::Fake(
                if p.connection_id == self.odoo.0 {
                    "odoo"
                } else {
                    "erpnext"
                }
                .into(),
            );
            let erp = if erp_down && p.connection_id == self.erp.0 {
                Err(&down)
            } else {
                Ok(&src)
            };
            read_source(&self.pool, self.ws, run, &p, erp)
                .await
                .unwrap();
        }
        let st = finish(&self.pool, self.ws, run, party).await.unwrap();
        (run, st)
    }

    async fn cases(&self) -> Vec<(String, String, String, Uuid)> {
        sqlx::query_as(
            "SELECT subject_ref, status, evidence->>'summary', entity_id FROM review_cases
             WHERE workspace_id = $1 AND workflow_key = 'wf20_group_ar' ORDER BY created_at, subject_ref",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf20_unapplied_payment_matches_other_entity_invoice_case(pool: PgPool) {
    let w = w(pool, "w20a").await;
    let (run, st) = w.run(None, false).await;
    assert_eq!(st, "succeeded");
    let m = repo::matches(&w.pool, w.ws, run).await.unwrap();
    // Odoo 500.00 KES unapplied = ERPNext ACC-SINV-2026-00001; 90.00 KES has no confirmed twin;
    // ERPNext's 75.00 KES matches nothing.
    assert_eq!(m.len(), 1);
    let (p, i) = repo::match_docs(&m[0]).unwrap();
    assert_eq!((m[0].state.as_str(), m[0].party_id), ("single", w.party));
    assert_eq!(
        (p.entity_id, p.ext_id.as_str(), p.unapplied.as_str()),
        (w.odoo.1, "11", "500.00")
    );
    assert_eq!(
        (i.len(), i[0].entity_id, i[0].ext_id.as_str()),
        (1, w.erp.1, "ACC-SINV-2026-00001")
    );
    let c = w.cases().await;
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].0, format!("pay:{}:11", w.odoo.1));
    assert_eq!(
        c[0].2,
        "Payment PBNK1/2026/00011 (500.00 KES) probably for Dist's invoice ACC-SINV-2026-00001"
    );
    assert_eq!(c[0].3, w.odoo.1, "the entity that received the money acts");
    assert!(m[0].case_id.is_some());
    // a second run keeps one open case; once the payment is gone the case resolves
    w.run(None, false).await;
    assert_eq!(w.cases().await.len(), 1);
    sqlx::query("DELETE FROM group_party_links WHERE workspace_id = $1 AND ext_id = 'CUST-0001'")
        .bind(w.ws)
        .execute(&w.pool)
        .await
        .unwrap();
    let (_, st) = w.run(None, false).await;
    assert_eq!(st, "succeeded");
    assert_eq!(w.cases().await[0].1, "resolved_verified");
}

#[sqlx::test]
async fn wf20_ageing_buckets_sql(pool: PgPool) {
    let w = w(pool, "w20b").await;
    let (run, _) = w.run(Some(w.party), false).await;
    let today = Utc::now().date_naive();
    let s = repo::statement(&w.pool, w.ws, run, w.party, today)
        .await
        .unwrap();
    let kes = s.iter().find(|c| c.currency_ref == "KES").unwrap();
    // Odoo 1160.50 is 15 days past due; ERPNext 500.00 is 70 days past due
    assert_eq!(
        (
            kes.buckets.d0_30.as_str(),
            kes.buckets.d31_60.as_str(),
            kes.buckets.d61_90.as_str(),
            kes.buckets.d91.as_str()
        ),
        ("1160.50", "0", "500.00", "0")
    );
    let days: Vec<i32> = kes.items.iter().map(|i| i.days).collect();
    assert_eq!(days, [70, 15], "oldest first");
    // 20 days later both move one bucket; bounds are inclusive (90 stays in 61-90)
    let s = repo::statement(&w.pool, w.ws, run, w.party, today + Duration::days(20))
        .await
        .unwrap();
    let kes = s.iter().find(|c| c.currency_ref == "KES").unwrap();
    assert_eq!(
        (
            kes.buckets.d0_30.as_str(),
            kes.buckets.d31_60.as_str(),
            kes.buckets.d61_90.as_str()
        ),
        ("0", "1160.50", "500.00")
    );
    // no due date: aged from the invoice date (USD invoice 120 days old)
    let usd = s.iter().find(|c| c.currency_ref == "USD").unwrap();
    assert_eq!(
        (usd.buckets.d91.as_str(), usd.items[0].due_date),
        ("120.00", None)
    );
    // an invoice dated after the ageing date is not on the statement yet
    let s = repo::statement(&w.pool, w.ws, run, w.party, today - Duration::days(50))
        .await
        .unwrap();
    let kes = s.iter().find(|c| c.currency_ref == "KES").unwrap();
    assert_eq!((kes.total.as_str(), kes.items.len()), ("500.00", 1));
}

#[sqlx::test]
async fn wf20_statement_per_currency(pool: PgPool) {
    let w = w(pool, "w20c").await;
    let (run, _) = w.run(None, false).await;
    let s = repo::statement(&w.pool, w.ws, run, w.party, Utc::now().date_naive())
        .await
        .unwrap();
    let cur: Vec<(&str, &str)> = s
        .iter()
        .map(|c| (c.currency_ref.as_str(), c.total.as_str()))
        .collect();
    // KES 1160.50 (Odoo) + 500.00 (ERPNext); USD on its own, never converted
    assert_eq!(cur, [("KES", "1660.50"), ("USD", "120.00")]);
    let kes = &s[0];
    let ents: Vec<Uuid> = kes.items.iter().map(|i| i.entity_id).collect();
    assert_eq!(ents, [w.erp.1, w.odoo.1], "open items per entity");
    // a failed entity's items are missing, not zero-filled: the source says why
    let (run, st) = w.run(None, true).await;
    assert_eq!(st, "partial");
    let s = repo::statement(&w.pool, w.ws, run, w.party, Utc::now().date_naive())
        .await
        .unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].total, "1160.50");
    let src = crate::integrations::group_runs::sources(&w.pool, w.ws, run)
        .await
        .unwrap();
    assert_eq!(
        src.iter()
            .find(|s| s.entity_id == w.erp.1)
            .unwrap()
            .reason
            .as_deref(),
        Some("read_failed")
    );
}

#[sqlx::test]
async fn wf20_unconfirmed_party_excluded(pool: PgPool) {
    let w = w(pool, "w20d").await;
    // ERPNext CUST-0002 (open 90.00 KES = Odoo payment 13) is only suggested for Duka Bora
    link(
        &w.pool,
        w.ws,
        w.party,
        w.erp.1,
        "CUST-0002",
        "suggested",
        w.user,
    )
    .await;
    let mut c = w.pool.acquire().await.unwrap();
    let open = begin(&mut c, w.ws, Some(w.party), None, None)
        .await
        .unwrap();
    let p = repo::pending(&w.pool, w.ws, open, Some(w.party))
        .await
        .unwrap();
    let erp = p.iter().find(|p| p.connection_id == w.erp.0).unwrap();
    assert_eq!(erp.customers, ["CUST-0001"], "suggested links are not read");
    let (run, _) = w.run(None, false).await;
    let m = repo::matches(&w.pool, w.ws, run).await.unwrap();
    assert_eq!(m.len(), 1, "no match on an unconfirmed record");
    let s = repo::statement(&w.pool, w.ws, run, w.party, Utc::now().date_naive())
        .await
        .unwrap();
    assert_eq!(s[0].total, "1660.50");
    // confirmed: the 90.00 payment now matches, the statement grows
    link(
        &w.pool,
        w.ws,
        w.party,
        w.erp.1,
        "CUST-0002",
        "confirmed",
        w.user,
    )
    .await;
    let (run, _) = w.run(None, false).await;
    let m = repo::matches(&w.pool, w.ws, run).await.unwrap();
    assert_eq!(m.len(), 2);
    let s = repo::statement(&w.pool, w.ws, run, w.party, Utc::now().date_naive())
        .await
        .unwrap();
    assert_eq!(s[0].total, "1750.50");
}

#[sqlx::test]
async fn wf20_ambiguous_match_listed_without_case(pool: PgPool) {
    let w = w(pool, "w20e").await;
    // a third entity with another 500.00 KES open invoice of the same customer
    let third = conn_entity(&w.pool, w.ws, w.user, "erpnext", "North", "North").await;
    link(
        &w.pool,
        w.ws,
        w.party,
        third.1,
        "CUST-0001",
        "confirmed",
        w.user,
    )
    .await;
    let mut c = w.pool.acquire().await.unwrap();
    let run = begin(&mut c, w.ws, None, None, None).await.unwrap();
    for p in repo::pending(&w.pool, w.ws, run, None).await.unwrap() {
        let src = Source::Fake(
            if p.connection_id == w.odoo.0 {
                "odoo"
            } else {
                "erpnext"
            }
            .into(),
        );
        read_source(&w.pool, w.ws, run, &p, Ok(&src)).await.unwrap();
    }
    finish(&w.pool, w.ws, run, None).await.unwrap();
    let m = repo::matches(&w.pool, w.ws, run).await.unwrap();
    let odoo = m
        .iter()
        .find(|m| repo::match_docs(m).unwrap().0.ext_id == "11")
        .unwrap();
    assert_eq!((odoo.state.as_str(), odoo.case_id), ("ambiguous", None));
    assert!(
        w.cases().await.iter().all(|c| !c.0.ends_with(":11")),
        "never picked"
    );
}

#[sqlx::test]
async fn wf20_no_writes(pool: PgPool) {
    let w = w(pool, "w20f").await;
    let (c, db) = fake_odoo::start().await;
    db.lock().unwrap().bills = vec![json!({"id": 5, "name": "INV/5", "partner_id": [7, "Duka"],
        "currency_id": [1, "KES"], "amount_residual": "1160.50", "company_id": [1, "C"],
        "invoice_date": "2026-11-01", "invoice_date_due": "2026-11-15"})];
    let f = fetch::odoo_open(&c, "1", &["7".into()], &LIMITS)
        .await
        .unwrap();
    let inv = f.records.iter().find(|r| r.kind == "invoice").unwrap();
    assert_eq!(
        (
            inv.amount.unwrap().to_string(),
            inv.doc_date.unwrap().to_string(),
            inv.raw["due_date"].clone()
        ),
        ("1160.50".into(), "2026-11-01".into(), json!("2026-11-15"))
    );
    let calls = db.lock().unwrap().calls.clone();
    assert!(
        calls
            .iter()
            .any(|(m, _)| m == "account.payment/search_read"),
        "{calls:?}"
    );
    assert!(
        calls.iter().all(|(m, _)| m.ends_with("/search_read")),
        "{calls:?}"
    );
    // a whole run with a case writes nothing outside Sayla (no ERP client in the fake path) and
    // the case is a Sayla row only
    let (_, st) = w.run(None, false).await;
    assert_eq!(st, "succeeded");
    assert_eq!(db.lock().unwrap().calls.len(), calls.len());
}
