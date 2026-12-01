//! WF-17 engine tests (WAVE2-PLAN §4.9): runs over the fake provider's open documents in two
//! entities, SQL sums per currency against the group limit, unconfirmed links, stale entities,
//! read-only provider calls.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{begin, dto::state, fetch, finish, read_source, repo};
use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    workflows::{
        testkit::kit,
        wf05_report::LIMITS,
        wf11_customer_view::{
            repo::{Pending, pending},
            sources::Source,
        },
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
) -> (Uuid, Uuid) {
    sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, status, created_by)
                    VALUES ($1, $2, $2, '{}', 'active', $4) RETURNING id)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT $1, c.id, $3, $2 || ' co', 'KES', $4 FROM c RETURNING connection_id, id",
    )
    .bind(ws)
    .bind(provider)
    .bind(scope)
    .bind(user)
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
                 CASE WHEN $5 = 'suggested' THEN NULL ELSE now() END)",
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

/// Odoo company 1 and ERPNext company "Dist"; Duka Bora confirmed as Odoo 7 and ERPNext CUST-0001.
async fn w(pool: PgPool, name: &str) -> W {
    let k = kit(&pool, name).await;
    let odoo = conn_entity(&pool, k.ws, k.requester, "odoo", "1").await;
    let erp = conn_entity(&pool, k.ws, k.requester, "erpnext", "Dist").await;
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
    async fn limit(&self, minor: i64) {
        sqlx::query(
            "INSERT INTO group_credit_limits (workspace_id, party_id, currency_ref, limit_minor, currency_decimals)
             VALUES ($1, $2, 'KES', $3, 2)
             ON CONFLICT (workspace_id, party_id, currency_ref) DO UPDATE SET limit_minor = $3",
        )
        .bind(self.ws)
        .bind(self.party)
        .bind(minor)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// One run; `erp_down` fails the ERPNext read. Returns (run, status).
    async fn run(&self, erp_down: bool) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let run = begin(&mut c, self.ws, self.party, Some(self.user))
            .await
            .unwrap();
        let down = ProviderError {
            class: ErrorClass::Transient,
            detail: "down".into(),
            code: None,
            http_status: None,
        };
        for p in pending(&self.pool, self.ws, run, self.party).await.unwrap() {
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
        let st = finish(&self.pool, self.ws, run, self.party).await.unwrap();
        (run, st)
    }

    async fn view(&self, run: Uuid, complete: bool) -> Vec<super::dto::CreditExposureCurrency> {
        repo::per_currency(&self.pool, self.ws, Some(run), self.party, complete)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn wf17_exposure_sum_per_currency_sql(pool: PgPool) {
    let w = w(pool, "w17a").await;
    w.limit(300_000).await;
    let (run, st) = w.run(false).await;
    assert_eq!(st, "succeeded");
    let v = w.view(run, true).await;
    let kes = v.iter().find(|c| c.currency_ref == "KES").unwrap();
    // 1000.00 + 1160.50 (Odoo) + 500.00 + 800.00 × 50 % (ERPNext) = 3060.50 > 3000.00
    assert_eq!(
        (kes.exposure.as_str(), kes.over, kes.decimals),
        ("3060.50", Some(true), 2)
    );
    let odoo = kes
        .entities
        .iter()
        .find(|e| e.entity_id == w.odoo.1)
        .unwrap();
    assert_eq!(
        (
            odoo.open_invoices.as_str(),
            odoo.open_orders.as_str(),
            odoo.fresh,
            odoo.erp_limit.as_deref()
        ),
        ("1160.50", "1000.00", true, Some("2000.00"))
    );
    let erp = kes
        .entities
        .iter()
        .find(|e| e.entity_id == w.erp.1)
        .unwrap();
    assert_eq!(
        (erp.open_invoices.as_str(), erp.open_orders.as_str()),
        ("500.00", "400.00")
    );
    let usd = v.iter().find(|c| c.currency_ref == "USD").unwrap();
    assert_eq!(
        (usd.exposure.as_str(), usd.limit_minor, usd.over),
        ("120.00", None, None)
    );
    assert_eq!(state(true, &v), "over");
    // exactly at the limit is within; USD has no limit, so the answer stays unknown
    w.limit(306_050).await;
    let v = w.view(run, true).await;
    assert_eq!(
        v.iter().find(|c| c.currency_ref == "KES").unwrap().over,
        Some(false)
    );
    assert_eq!(state(true, &v), "unknown");
}

#[sqlx::test]
async fn wf17_unconfirmed_party_link_excluded(pool: PgPool) {
    let w = w(pool, "w17b").await;
    link(&w.pool, w.ws, w.party, w.odoo.1, "8", "suggested", w.user).await;
    let mut c = w.pool.acquire().await.unwrap();
    let run = begin(&mut c, w.ws, w.party, None).await.unwrap();
    let p = pending(&w.pool, w.ws, run, w.party).await.unwrap();
    let odoo = p.iter().find(|p| p.connection_id == w.odoo.0).unwrap();
    assert_eq!(odoo.customers, ["7"], "suggested links are not read");
    // even when customer 8's invoice is in the read, SQL counts confirmed records only
    let both = Pending {
        entity_id: odoo.entity_id,
        connection_id: odoo.connection_id,
        scope_ref: odoo.scope_ref.clone(),
        customers: vec!["7".into(), "8".into()],
    };
    read_source(&w.pool, w.ws, run, &both, Ok(&Source::Fake("odoo".into())))
        .await
        .unwrap();
    finish(&w.pool, w.ws, run, w.party).await.unwrap();
    let v = w.view(run, false).await;
    let kes = v.iter().find(|c| c.currency_ref == "KES").unwrap();
    assert_eq!(kes.entities.len(), 1);
    assert_eq!(kes.entities[0].open_invoices, "1160.50");
}

#[sqlx::test]
async fn wf17_stale_entity_marked_and_not_assumed_zero(pool: PgPool) {
    let w = w(pool, "w17c").await;
    w.limit(300_000).await;
    w.run(false).await;
    let (run, st) = w.run(true).await;
    assert_eq!(st, "partial");
    let v = w.view(run, false).await;
    let kes = v.iter().find(|c| c.currency_ref == "KES").unwrap();
    let erp = kes
        .entities
        .iter()
        .find(|e| e.entity_id == w.erp.1)
        .unwrap();
    assert_eq!(
        (erp.open_invoices.as_str(), erp.fresh),
        ("500.00", false),
        "last good figures"
    );
    assert_eq!(kes.exposure, "3060.50");
    // fresh Odoo 2160.50 ≤ 3000.00, ERPNext unknown now: not "within"
    assert_eq!(kes.over, None);
    assert_eq!(state(true, &v), "unknown");
    w.limit(200_000).await;
    assert_eq!(
        w.view(run, false).await[0].over,
        Some(true),
        "fresh part alone is over"
    );
    // a first run that fails has nothing to carry: the source says why, nothing is zeroed
    let src = crate::integrations::group_runs::sources(&w.pool, w.ws, run)
        .await
        .unwrap();
    let e = src.iter().find(|s| s.entity_id == w.erp.1).unwrap();
    assert_eq!(e.reason.as_deref(), Some("read_failed"));
}

#[sqlx::test]
async fn wf17_no_writes_to_erp_limits(pool: PgPool) {
    let w = w(pool, "w17d").await;
    let (c, db) = fake_odoo::start().await;
    {
        let mut d = db.lock().unwrap();
        d.partners = vec![json!({"id": 7, "credit_limit": 2000})];
        d.bills = vec![json!({"id": 5, "name": "INV/5", "partner_id": [7, "Duka"],
            "currency_id": [1, "KES"], "amount_residual": "1160.50", "company_id": [1, "C"]})];
    }
    let f = fetch::odoo_open(&c, "1", &["7".into()], &LIMITS)
        .await
        .unwrap();
    let inv = f.records.iter().find(|r| r.kind == "invoice").unwrap();
    assert_eq!(inv.amount.unwrap().to_string(), "1160.50");
    assert_eq!(inv.currency_ref.as_deref(), Some("KES"));
    let lim = f.records.iter().find(|r| r.kind == "partner").unwrap();
    assert_eq!(lim.amount.unwrap().to_string(), "2000");
    let calls = db.lock().unwrap().calls.clone();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|(m, _)| m.ends_with("/search_read")),
        "{calls:?}"
    );
    // saving a group limit touches Sayla only: no ERP call
    let n = calls.len();
    w.limit(1).await;
    assert_eq!(db.lock().unwrap().calls.len(), n);
}
