//! WF-18 engine (WAVE2-PLAN §4.10 tests): change detection over masked snapshots, cases with the
//! other entities' last 4, no number anywhere, read-only. HTTP rules (call-backs, four eyes,
//! visibility, other workspace) live in `tests/api/wf18_bank_change.rs`.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{finish, read_source, start};
use crate::{
    crypto::CredentialKey,
    integrations::masking::{self, Salt},
    workflows::{
        wf09_ic_recon::Reader,
        wf14_vendor_dedupe::{self as wf14, fake_odoo},
    },
};

struct T {
    pool: PgPool,
    ws: Uuid,
    odoo: Uuid,
    erp: Uuid,
}

async fn t(pool: PgPool) -> T {
    let (ws, odoo, erp): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('ap@x.io', 'A', 'P', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'ap', id FROM u RETURNING id),
              co AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              ce AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, 'erpnext', 'e', '{}', u.id, 'active' FROM w, u RETURNING id),
              a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, co.id, '1', 'Manufacturing', 'KES', u.id FROM co, u RETURNING id),
              b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, ce.id, 'Dist', 'Distribution', 'KES', u.id FROM co, ce, u RETURNING id)
         SELECT co.workspace_id, a.id, b.id FROM co, a, b",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    T {
        pool,
        ws,
        odoo,
        erp,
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

    /// One WF-18 run; `pick` gives each entity's reader.
    async fn wf18<'a>(&self, pick: impl Fn(Uuid) -> Reader<'a>) -> String {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, new, any) = start(&mut c, self.ws, None).await.unwrap();
        assert!(new && any);
        let salt = self.salt().await;
        for p in wf14::repo::pending(&self.pool, self.ws, gr).await.unwrap() {
            read_source(&self.pool, self.ws, gr, &p, pick(p.entity_id), &salt)
                .await
                .unwrap();
        }
        finish(&self.pool, self.ws, gr).await.unwrap()
    }

    fn fake(&self) -> impl Fn(Uuid) -> Reader<'static> + use<> {
        let odoo = self.odoo;
        move |e| Reader::Fake(if e == odoo { "odoo" } else { "erpnext" })
    }

    /// One WF-14 run on the fake ERPs (Kilimo's Odoo IBAN still ends 6819; links suggested).
    async fn wf14(&self) {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, _, _) = wf14::start(&mut c, self.ws, None).await.unwrap();
        let salt = self.salt().await;
        let pick = self.fake();
        for p in wf14::repo::pending(&self.pool, self.ws, gr).await.unwrap() {
            wf14::read_source(&self.pool, self.ws, gr, &p, pick(p.entity_id), Some(&salt))
                .await
                .unwrap();
        }
        wf14::finish(&self.pool, self.ws, gr).await.unwrap();
    }

    async fn cases(&self) -> Vec<(String, Uuid, Value)> {
        sqlx::query_as(
            "SELECT subject_ref, entity_id, evidence FROM review_cases
             WHERE workspace_id = $1 AND workflow_key = 'wf18_bank_change' ORDER BY created_at",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf18_first_snapshot_no_case(pool: PgPool) {
    let t = t(pool).await;
    assert_eq!(t.wf18(t.fake()).await, "succeeded");
    assert!(t.cases().await.is_empty());
    // the same numbers again: still nothing
    t.wf18(t.fake()).await;
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf18_bank_change_opens_case(pool: PgPool) {
    let t = t(pool).await;
    t.wf14().await;
    t.wf18(t.fake()).await;
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1, "{cases:?}");
    let (subject, entity, ev) = &cases[0];
    assert_eq!(subject, &format!("bank:{}:43:53", t.odoo));
    assert_eq!(*entity, t.odoo);
    assert_eq!(ev["before_last4"], "6819");
    assert_eq!(ev["after_last4"], "4471");
    assert_eq!(ev["record_ids"].as_array().unwrap().len(), 1);
    // unchanged next run: still one case, never auto-resolved
    t.wf18(t.fake()).await;
    let again = t.cases().await;
    assert_eq!(again.len(), 1);
    let status: String = sqlx::query_scalar(
        "SELECT status FROM review_cases WHERE workspace_id = $1 AND workflow_key = 'wf18_bank_change'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(status, "open");
}

#[sqlx::test]
async fn wf18_other_entities_listed(pool: PgPool) {
    let t = t(pool).await;
    t.wf14().await;
    t.wf18(t.fake()).await;
    let ev = &t.cases().await[0].2;
    // Kilimo is suggested across both entities by WF-14's bank hash: ERPNext still holds 6819
    assert_eq!(
        ev["others"],
        json!([{"entity_id": t.erp.to_string(), "last4": "6819"}])
    );
    assert_eq!(
        ev["summary"],
        "Bank details changed for Kilimo Tools in Manufacturing (Odoo): last 4 digits 6819 → 4471; other entities hold Distribution 6819"
    );
    // a rejected link is not a group vendor any more
    sqlx::query(
        "UPDATE group_party_links SET status = 'rejected', decided_by = (SELECT created_by_user_id
             FROM workspaces WHERE id = $1), decided_at = now(), reason = 'no'
         WHERE workspace_id = $1",
    )
    .bind(t.ws)
    .execute(&t.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE review_cases SET status = 'superseded' WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    // Odoo changes once more (back to the old IBAN, via WF-14's fake): a new case, no others
    t.wf14().await;
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1, "WF-14 opens no bank case");
    t.wf18(t.fake()).await;
    let cases = t.cases().await;
    assert_eq!(cases.len(), 2);
    assert_eq!(cases[1].2["others"], json!([]));
}

struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Text of every table in the schema matching `re` (case-insensitive), as `table: count`.
async fn leaks(pool: &PgPool, re: &str) -> Vec<String> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut hits = vec![];
    for t in tables {
        // table names come from information_schema, not from input
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM \"{t}\" x WHERE x::text ~* $1"
        )))
        .bind(re)
        .fetch_one(pool)
        .await
        .unwrap();
        if n > 0 {
            hits.push(format!("{t}: {n}"));
        }
    }
    hits
}

// Letters outside hex, so a sha256 never matches: GB33 BUKB … (new), GB29 NWBK … and KE12 … (old).
const NUMBERS: &str = "GB33|BUKB|NWBK|KE12[ -]?3456";

#[sqlx::test]
async fn wf18_full_number_never_stored_or_logged(pool: PgPool) {
    let t = t(pool).await;
    let buf = Arc::new(Mutex::new(Vec::new()));
    let writer = buf.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || Captured(writer.clone()))
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    tracing::info!("capture-self-check");
    // a real Odoo read path too (fake server over HTTP), then the change
    let (c, odoo) = fake_odoo::start().await;
    odoo_rows(&odoo, "GB29 NWBK 6016 1331 9268 19");
    let o = t.odoo;
    t.wf18(|e| {
        if e == o {
            Reader::Odoo(&c)
        } else {
            Reader::Fake("erpnext")
        }
    })
    .await;
    odoo_rows(&odoo, "GB33 BUKB 2020 1555 5544 71");
    t.wf18(|e| {
        if e == o {
            Reader::Odoo(&c)
        } else {
            Reader::Fake("erpnext")
        }
    })
    .await;
    assert_eq!(t.cases().await.len(), 1);
    assert_eq!(leaks(&t.pool, NUMBERS).await, Vec::<String>::new());
    let logs = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("capture-self-check"), "capture works");
    let re = has_number(&logs);
    assert!(!re, "a bank number reached the logs");
}

/// `NUMBERS` over the log text (no regex crate in the API).
fn has_number(s: &str) -> bool {
    let up = s.to_uppercase();
    ["GB33", "BUKB", "NWBK", "KE12 3456", "KE12-3456", "KE123456"]
        .iter()
        .any(|n| up.contains(n))
}

fn odoo_rows(db: &fake_odoo::Shared, iban: &str) {
    let mut d = db.lock().unwrap();
    d.partners = vec![json!({"id": 43, "name": "Kilimo Tools", "vat": false})];
    d.banks = vec![
        json!({"id": 53, "partner_id": [43, "Kilimo Tools"], "acc_number": iban,
                           "bank_id": [3, "Barclays"], "currency_id": [1, "KES"], "active": true}),
    ];
    d.bills = vec![];
}

#[sqlx::test]
async fn wf18_no_writes(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo_rows(&odoo, "GB29 NWBK 6016 1331 9268 19");
    let o = t.odoo;
    let pick = |e| {
        if e == o {
            Reader::Odoo(&c)
        } else {
            Reader::Fake("erpnext")
        }
    };
    t.wf18(pick).await;
    odoo_rows(&odoo, "GB33 BUKB 2020 1555 5544 71");
    t.wf18(pick).await;
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(!calls.is_empty());
    assert!(
        calls.iter().all(|(p, _)| p.ends_with("/search_read")),
        "{calls:?}"
    );
    // vendors and bank records only: no bill read for this workflow
    assert!(calls.iter().all(|(p, _)| !p.starts_with("account.move")));
    let ev = &t.cases().await[0].2;
    assert_eq!(
        (&ev["before_last4"], &ev["after_last4"]),
        (&json!("6819"), &json!("4471"))
    );
}

#[sqlx::test]
async fn wf18_new_bank_record_on_known_vendor_opens_case(pool: PgPool) {
    let t = t(pool).await;
    let (c, odoo) = fake_odoo::start().await;
    odoo_rows(&odoo, "GB29 NWBK 6016 1331 9268 19");
    let o = t.odoo;
    let pick = |e| {
        if e == o {
            Reader::Odoo(&c)
        } else {
            Reader::Fake("erpnext")
        }
    };
    t.wf18(pick).await;
    // the old record is archived and a new one added: a change, not a first snapshot
    odoo.lock().unwrap().banks = vec![json!({"id": 54, "partner_id": [43, "Kilimo Tools"],
        "acc_number": "GB33 BUKB 2020 1555 5544 71", "bank_id": false, "currency_id": false, "active": true})];
    t.wf18(pick).await;
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].0, format!("bank:{}:43:54", t.odoo));
    assert_eq!(cases[0].2["before_last4"], "6819");
}

#[sqlx::test]
async fn wf18_other_workspace_never_mixed(pool: PgPool) {
    let t = t(pool.clone()).await;
    t.wf14().await;
    // another workspace reading the changed numbers for the first time: no case there
    let other: Uuid = sqlx::query_scalar(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('eve@x.io', 'E', 'V', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'eve', id FROM u RETURNING id),
              co AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name, functional_currency_ref, created_by)
         SELECT co.workspace_id, co.id, '1', 'Eve Co', 'KES', u.id FROM co, u RETURNING workspace_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let e = T {
        pool: pool.clone(),
        ws: other,
        odoo: Uuid::nil(),
        erp: Uuid::nil(),
    };
    e.wf18(|_| Reader::Fake("odoo")).await;
    assert!(e.cases().await.is_empty());
    assert!(t.cases().await.is_empty());
}
