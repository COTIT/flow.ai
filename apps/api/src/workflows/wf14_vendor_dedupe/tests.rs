//! WF-14 engine (WAVE2-PLAN §4.6 tests): reads against fakes, SQL link suggestions (tax id, bank
//! hash), duplicate bills of confirmed vendors, cases, masking. HTTP rules live in
//! `tests/api/wf14_vendor_dedupe.rs`.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{fake_odoo, finish, read_source, repo, start};
use crate::{
    crypto::CredentialKey,
    integrations::{
        capability::{ErrorClass, ProviderError},
        masking::{self, Salt},
    },
    workflows::wf09_ic_recon::Reader,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    odoo: Uuid,
}

async fn t(pool: PgPool) -> T {
    tn(pool, "ap").await
}

async fn tn(pool: PgPool, name: &str) -> T {
    let (ws, user, odoo): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ($1 || '@x.io', 'A', 'P', 'h') RETURNING id),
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
         SELECT co.workspace_id, u.id, a.id FROM co, u, a, b",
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
    }
}

fn key() -> CredentialKey {
    CredentialKey::from_hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f")
        .unwrap()
}

impl T {
    async fn salt(&self) -> Salt {
        masking::salt(&self.pool, &key(), self.ws).await.unwrap()
    }

    /// One run: `pick` gives each entity's reader.
    async fn go_with<'a>(&self, pick: impl Fn(Uuid) -> Reader<'a>) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, new, any) = start(&mut c, self.ws, None).await.unwrap();
        assert!(new && any);
        let salt = self.salt().await;
        for p in repo::pending(&self.pool, self.ws, gr).await.unwrap() {
            read_source(&self.pool, self.ws, gr, &p, pick(p.entity_id), Some(&salt))
                .await
                .unwrap();
        }
        (gr, finish(&self.pool, self.ws, gr).await.unwrap())
    }

    /// Fake Odoo for the Odoo entity, fake ERPNext for the other.
    async fn go(&self) -> (Uuid, String) {
        let odoo = self.odoo;
        self.go_with(move |e| {
            if e == odoo {
                Reader::Fake("odoo")
            } else {
                Reader::Fake("erpnext")
            }
        })
        .await
    }

    async fn links(&self) -> Vec<(String, String, String, Option<String>)> {
        sqlx::query_as(
            "SELECT l.ext_id, l.match_basis, l.status, l.match_key FROM group_party_links l
             WHERE l.workspace_id = $1 AND l.kind = 'vendor' ORDER BY l.ext_id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn confirm_all(&self) {
        sqlx::query(
            "UPDATE group_party_links SET status = 'confirmed', decided_by = $2, decided_at = now()
             WHERE workspace_id = $1 AND kind = 'vendor'",
        )
        .bind(self.ws)
        .bind(self.user)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn candidates(&self, gr: Uuid) -> Vec<(String, String, String, i16)> {
        sqlx::query_as(
            "SELECT normalized_ref, currency_ref, amount::text, entity_count FROM dup_bill_candidates
             WHERE workspace_id = $1 AND group_run_id = $2 ORDER BY normalized_ref",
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
             WHERE workspace_id = $1 AND workflow_key = 'wf14_vendor_dedupe' ORDER BY created_at",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf14_same_tax_id_suggested_link(pool: PgPool) {
    let t = t(pool).await;
    let (_, status) = t.go().await;
    assert_eq!(status, "succeeded");
    let links = t.links().await;
    // Mavuno: tax id written two ways; Kilimo: no tax id, same IBAN (bank-hash arm)
    let tax: Vec<_> = links.iter().filter(|l| l.1 == "tax_id").collect();
    assert_eq!(
        tax.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        ["41", "SUP-0001"]
    );
    assert!(tax.iter().all(|l| l.3.as_deref() == Some("P052111222Y")));
    let bank: Vec<_> = links.iter().filter(|l| l.1 == "bank_hash").collect();
    assert_eq!(
        bank.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        ["43", "SUP-0002"]
    );
    // D-W08: suggested only, never confirmed by the scan
    assert!(links.iter().all(|l| l.2 == "suggested"));
    // a second run suggests nothing new (one party per key, no duplicate links)
    t.go().await;
    assert_eq!(t.links().await.len(), links.len());
    let parties: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM group_parties WHERE workspace_id = $1 AND kind = 'vendor'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(parties, 2);
}

#[sqlx::test]
async fn wf14_bank_hash_never_stores_number(pool: PgPool) {
    let t = t(pool).await;
    t.go().await;
    let hashes: Vec<(String, String)> = sqlx::query_as(
        "SELECT last4, number_hash FROM vendor_bank_snapshots WHERE workspace_id = $1 ORDER BY bank_ext_id",
    )
    .bind(t.ws)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(hashes.len(), 4);
    assert!(hashes.iter().any(|(l, _)| l == "1234"));
    // the bank-hash link keys are the salted hashes, equal across the two spellings
    let keys: Vec<Option<String>> = t
        .links()
        .await
        .into_iter()
        .filter(|l| l.1 == "bank_hash")
        .map(|l| l.3)
        .collect();
    assert_eq!(keys[0], keys[1]);
    assert!(hashes.iter().any(|(_, h)| Some(h) == keys[0].as_ref()));
    // no stored text anywhere holds the account number
    let leaks: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM ext_records WHERE workspace_id = $1
                 AND (raw::text ILIKE '%3456%7890%' OR raw::text ILIKE '%NWBK%'))
              + (SELECT count(*) FROM group_party_links WHERE workspace_id = $1
                 AND match_key ILIKE '%NWBK%')",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(leaks, 0);
    let banks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ext_records WHERE workspace_id = $1 AND kind = 'partner_bank'
           AND raw ? 'bank_name' AND NOT raw ? 'acc_number'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(banks, 4);
}

#[sqlx::test]
async fn wf14_duplicate_ref_and_amount_two_entities_case(pool: PgPool) {
    let t = t(pool).await;
    // unconfirmed vendors: no candidate yet
    let (gr, _) = t.go().await;
    assert!(t.candidates(gr).await.is_empty());
    t.confirm_all().await;
    let (gr, _) = t.go().await;
    let c = t.candidates(gr).await;
    assert_eq!(c, [("INV778".into(), "KES".into(), "1500.00".into(), 2)]);
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert!(cases[0].0.starts_with("dupbill:") && cases[0].0.ends_with(":INV778:KES"));
    assert_eq!(cases[0].1, "open");
    assert_eq!(cases[0].3["record_ids"].as_array().unwrap().len(), 2);
    // a second run keeps one open case per subject
    t.go().await;
    assert_eq!(t.cases().await.len(), 1);
}

#[sqlx::test]
async fn wf14_same_entity_duplicates_left_to_erp(pool: PgPool) {
    let t = t(pool).await;
    t.go().await;
    t.confirm_all().await;
    let (gr, _) = t.go().await;
    // Odoo holds INV-781 twice for Kilimo; one entity only → its own ERP's duplicate check
    assert!(t.candidates(gr).await.iter().all(|c| c.0 != "INV781"));
}

#[sqlx::test]
async fn wf14_cancelled_bill_ignored(pool: PgPool) {
    let t = t(pool).await;
    t.go().await;
    t.confirm_all().await;
    let (gr, _) = t.go().await;
    // INV-779 is cancelled in Odoo, open in ERPNext
    assert!(t.candidates(gr).await.iter().all(|c| c.0 != "INV779"));
}

#[sqlx::test]
async fn wf14_different_currency_not_duplicate(pool: PgPool) {
    let t = t(pool).await;
    t.go().await;
    t.confirm_all().await;
    let (gr, _) = t.go().await;
    // INV-780: 200 USD in Odoo, 200 KES in ERPNext; never converted
    assert!(t.candidates(gr).await.iter().all(|c| c.0 != "INV780"));
}

#[sqlx::test]
async fn wf14_case_resolved_when_gone_and_failed_entity_partial(pool: PgPool) {
    let t = t(pool).await;
    t.go().await;
    t.confirm_all().await;
    t.go().await;
    assert_eq!(t.cases().await[0].1, "open");
    // ERPNext fails: partial run, the case stays (a missing entity proves nothing)
    let odoo = t.odoo;
    let broken = ProviderError {
        class: ErrorClass::Transient,
        detail: "down".into(),
        code: None,
        http_status: Some(503),
    };
    let (_, status) = t
        .go_with(|e| {
            if e == odoo {
                Reader::Fake("odoo")
            } else {
                Reader::Broken(broken.clone())
            }
        })
        .await;
    assert_eq!(status, "partial");
    assert_eq!(t.cases().await[0].1, "open");
    // the ERPNext bill is gone (fake Odoo for both now has no Kilimo/Mavuno pair): resolved
    let (_, status) = t.go_with(|_| Reader::Fake("odoo")).await;
    assert_eq!(status, "succeeded");
    assert_eq!(t.cases().await[0].1, "resolved_verified");
}

fn odoo_rows(db: &fake_odoo::Shared) {
    let mut d = db.lock().unwrap();
    d.partners = vec![json!({"id": 41, "name": "Mavuno Supplies Ltd", "vat": "P052111222Y"})];
    d.banks = vec![
        json!({"id": 51, "partner_id": [41, "Mavuno"], "acc_number": "KE12 3456 7890 1234",
                          "bank_id": [3, "KCB"], "currency_id": [1, "KES"], "active": true}),
    ];
    d.bills = vec![
        json!({"id": 61, "name": "BILL/2026/0061", "ref": "INV-778", "partner_id": [41, "Mavuno"],
               "currency_id": [1, "KES"], "amount_total": 1500.0, "invoice_date": "2026-11-03",
               "state": "posted", "company_id": [1, "Retail"]}),
        json!({"id": 99, "name": "BILL/2026/0099", "ref": "INV-778", "partner_id": [41, "Mavuno"],
               "currency_id": [1, "KES"], "amount_total": 1500.0, "invoice_date": "2026-11-03",
               "state": "posted", "company_id": [2, "Other"]}),
    ];
}

#[sqlx::test]
async fn wf14_no_writes(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo_rows(&odoo);
    let o = t.odoo;
    t.go_with(|e| {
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
    // the bill domain is the entity's company; the other company's bill is not read
    let bills: Vec<String> = sqlx::query_scalar(
        "SELECT ext_id FROM ext_records WHERE workspace_id = $1 AND kind = 'bill'
           AND connection_id = (SELECT connection_id FROM group_entities WHERE id = $2)",
    )
    .bind(t.ws)
    .bind(t.odoo)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(bills, ["61"]);
    // the real Odoo read feeds the same SQL: Mavuno is suggested with ERPNext by tax id
    let links = t.links().await;
    assert!(links.iter().any(|l| l.0 == "41" && l.1 == "tax_id"));
}

#[sqlx::test]
async fn wf14_other_workspace_never_mixed(pool: PgPool) {
    let t = t(pool.clone()).await;
    t.go().await;
    t.confirm_all().await;
    // a second workspace with the same fake ERPs sees none of the first one's links or cases
    let other = self::t2(pool).await;
    let (gr, _) = other.go().await;
    assert!(other.candidates(gr).await.is_empty());
    assert!(other.links().await.iter().all(|l| l.2 == "suggested"));
    assert!(other.cases().await.is_empty());
}

async fn t2(pool: PgPool) -> T {
    tn(pool, "other").await
}
