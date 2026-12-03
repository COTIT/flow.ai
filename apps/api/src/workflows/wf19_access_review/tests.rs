//! WF-19 engine (WAVE2-PLAN §4.11 tests): reads against fakes, SQL person link suggestions, manual
//! confirm, conflicts across ERPs, inactive users, no ERP writes, workspaces never mixed. HTTP rules
//! live in `tests/api/wf19_access_review.rs`.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    dto::{RightInput, RuleInput},
    fake_odoo, finish, read_source, repo, start,
};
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
    /// "creates vendor" = Odoo group 12, "approves payment" = ERPNext Accounts Manager; one rule.
    async fn rules(&self) {
        let rights = vec![
            RightInput {
                label: "Creates vendor".into(),
                grants: vec![(self.odoo, "12".into())],
            },
            RightInput {
                label: "Approves payment".into(),
                grants: vec![(self.erp, "Accounts Manager".into())],
            },
        ];
        let rules = vec![RuleInput {
            right_a: "creates vendor".into(),
            right_b: "Approves payment".into(),
            label: "Creates vendor and approves payment".into(),
        }];
        let mut tx = self.pool.begin().await.unwrap();
        repo::replace(&mut tx, self.ws, &rights, &rules)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    async fn go_with<'a>(&self, pick: impl Fn(Uuid) -> Reader<'a>) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, new, any) = start(&mut c, self.ws, None).await.unwrap();
        assert!(new && any);
        for p in pending(&self.pool, self.ws, gr).await.unwrap() {
            read_source(&self.pool, self.ws, gr, &p, pick(p.entity_id))
                .await
                .unwrap();
        }
        (gr, finish(&self.pool, self.ws, gr).await.unwrap())
    }

    /// Fake Odoo for Retail, fake ERPNext for Distribution.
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

    async fn links(&self) -> Vec<(String, String, String)> {
        sqlx::query_as(
            "SELECT p.label, l.ext_id, l.status FROM group_party_links l
             JOIN group_parties p ON p.id = l.party_id
             WHERE l.workspace_id = $1 AND l.kind = 'person' ORDER BY p.label, l.ext_id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn confirm(&self, label: &str) {
        sqlx::query(
            "UPDATE group_party_links l SET status = 'confirmed', decided_by = $3, decided_at = now()
             FROM group_parties p
             WHERE l.workspace_id = $1 AND p.id = l.party_id AND p.label = $2 AND l.kind = 'person'",
        )
        .bind(self.ws)
        .bind(label)
        .bind(self.user)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn lines(&self, gr: Uuid) -> Vec<(String, i32, i32)> {
        sqlx::query_as(
            "SELECT p.label, cardinality(a.record_ids), cardinality(a.entity_ids)
             FROM access_review_lines a JOIN group_parties p ON p.id = a.person_party_id
             WHERE a.workspace_id = $1 AND a.group_run_id = $2 ORDER BY p.label",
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
             WHERE workspace_id = $1 AND workflow_key = 'wf19_access_review' ORDER BY created_at",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf19_person_links_manual_confirm(pool: PgPool) {
    let t = t(pool, "ar").await;
    t.rules().await;
    let (gr, status) = t.go().await;
    assert_eq!(status, "succeeded");
    // same e-mail domain + name in two ERPs: Jane and Peter suggested; Mary, Tom are in one ERP
    assert_eq!(
        t.links().await,
        [
            ("Jane Achieng".into(), "7".into(), "suggested".into()),
            (
                "Jane Achieng".into(),
                "jane@group.co.ke".into(),
                "suggested".into()
            ),
            ("Peter Otieno".into(), "8".into(), "suggested".into()),
            (
                "Peter Otieno".into(),
                "peter@group.co.ke".into(),
                "suggested".into()
            ),
        ]
    );
    // D-W08: a suggestion is never used; no conflict until a person confirms the link
    assert!(t.lines(gr).await.is_empty());
    assert!(t.cases().await.is_empty());
    t.confirm("Jane Achieng").await;
    let (gr, _) = t.go().await;
    assert_eq!(t.lines(gr).await, [("Jane Achieng".into(), 2, 2)]);
    // a second run suggests nothing new
    assert_eq!(t.links().await.len(), 4);
}

#[sqlx::test]
async fn wf19_cross_erp_conflict_case(pool: PgPool) {
    let t = t(pool, "ar").await;
    t.rules().await;
    t.go().await;
    t.confirm("Jane Achieng").await;
    t.go().await;
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    let (subject, status, entity, ev) = &cases[0];
    assert!(subject.starts_with("access:"), "{subject}");
    assert_eq!(status, "open");
    // the first entity by name (Distribution) acts
    assert_eq!(*entity, t.erp);
    assert_eq!(ev["entity_count"], 2);
    assert_eq!(ev["record_ids"].as_array().unwrap().len(), 2);
    assert_eq!(
        ev["summary"],
        "Jane Achieng · Creates vendor and approves payment"
    );
    // a second run keeps one open case per subject
    t.go().await;
    assert_eq!(t.cases().await.len(), 1);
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
    // Jane's ERPNext role is gone (fake Odoo for both): resolved by a fully succeeded run
    let (_, status) = t.go_with(|_| Reader::Fake("odoo")).await;
    assert_eq!(status, "succeeded");
    assert_eq!(t.cases().await[0].1, "resolved_verified");
    // removing the rule supersedes an open case
    t.go().await;
    assert_eq!(t.cases().await.last().unwrap().1, "open");
    let mut tx = t.pool.begin().await.unwrap();
    repo::replace(&mut tx, t.ws, &[], &[]).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(t.cases().await.last().unwrap().1, "superseded");
}

#[sqlx::test]
async fn wf19_inactive_user_not_flagged(pool: PgPool) {
    let t = t(pool, "ar").await;
    t.rules().await;
    t.go().await;
    // Peter is archived in Odoo (creates vendor) and active in ERPNext (approves payment)
    t.confirm("Peter Otieno").await;
    t.confirm("Jane Achieng").await;
    let (gr, _) = t.go().await;
    let lines = t.lines(gr).await;
    assert!(lines.iter().all(|l| l.0 != "Peter Otieno"), "{lines:?}");
    assert_eq!(lines.len(), 1);
    let inactive: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ext_records WHERE workspace_id = $1 AND kind = 'user_grant'
           AND parent_ext_id = '8' AND state = 'inactive'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert!(
        inactive >= 1,
        "the archived user is read and kept as inactive"
    );
}

#[sqlx::test]
async fn wf19_ns_roles_unverified_read_maps_employee_roles(pool: PgPool) {
    let t = t(pool, "ar").await;
    let odoo = t.odoo;
    t.go_with(move |e| {
        if e == odoo {
            Reader::Fake("odoo")
        } else {
            Reader::Fake("netsuite")
        }
    })
    .await;
    // NetSuite employee 88 and Odoo user 7 share e-mail domain and name
    let links = t.links().await;
    assert!(links.iter().any(|l| l.1 == "88"), "{links:?}");
}

#[sqlx::test]
async fn wf19_no_writes(pool: PgPool) {
    let t = t(pool, "ar").await;
    t.rules().await;
    let (c, odoo) = fake_odoo::start().await;
    {
        let mut d = odoo.lock().unwrap();
        d.users = vec![
            json!({"id": 7, "name": "Jane Achieng", "login": "jane", "email": "jane@group.co.ke",
                   "active": true, "group_ids": [12, 1]}),
        ];
        d.groups = vec![
            json!({"id": 12, "name": "Purchase / Administrator"}),
            json!({"id": 1, "name": "Internal User"}),
        ];
    }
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
    // users of the entity's company only, archived ones too, Odoo 19 field name
    let users = &calls
        .iter()
        .find(|(p, _)| p == "res.users/search_read")
        .unwrap()
        .1;
    assert!(users["domain"].to_string().contains("company_ids"));
    assert!(users["fields"].to_string().contains("group_ids"));
    let grants: Vec<(String, Value)> = sqlx::query_as(
        "SELECT ext_id, raw FROM ext_records WHERE workspace_id = $1 AND kind = 'user_grant'
           AND connection_id = (SELECT connection_id FROM group_entities WHERE id = $2) ORDER BY ext_id",
    )
    .bind(t.ws)
    .bind(t.odoo)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        grants.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        ["7:1", "7:12"]
    );
    assert_eq!(grants[1].1["grant_label"], "Purchase / Administrator");
    // the real Odoo read feeds the same SQL: Jane is suggested with ERPNext
    assert!(t.links().await.iter().any(|l| l.1 == "7"));
}

#[sqlx::test]
async fn wf19_other_workspace_never_mixed(pool: PgPool) {
    let t1 = t(pool.clone(), "ar").await;
    t1.rules().await;
    t1.go().await;
    t1.confirm("Jane Achieng").await;
    t1.go().await;
    assert_eq!(t1.cases().await.len(), 1);
    // a second workspace with the same fake ERPs sees none of the first one's links, rules or cases
    let t2 = t(pool, "other").await;
    let (gr, _) = t2.go().await;
    assert!(t2.lines(gr).await.is_empty());
    assert!(t2.links().await.iter().all(|l| l.2 == "suggested"));
    assert!(t2.cases().await.is_empty());
    assert!(repo::rights(&t2.pool, t2.ws).await.unwrap().is_empty());
}
