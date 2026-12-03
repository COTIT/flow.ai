//! WF-15 engine tests against the fake ERPs: one approval → one execution per target, at most one
//! create per target (eight workers), existing code linked, partial failure and a one-target
//! retry, Y2 links and pair mappings only after verify, W1 on an unclear create.

use std::{collections::HashMap, sync::Arc};

use serde_json::json;
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{
    erp::Client,
    execute,
    fake::{self, Clients, Shared},
    repo::{self, NewTarget},
    resolve, service,
};
use crate::{
    jobs::runner::Step,
    modules::approvals::repo as approvals,
    workflows::{
        dispatch,
        testkit::{self, Kit},
        wf01_purchase::execute::Job,
    },
};

struct W {
    pool: PgPool,
    k: Kit,
    /// entity id per ERP key (`odoo`, `netsuite`, `zoho`, `erpnext`).
    ent: HashMap<&'static str, Uuid>,
    clients: Clients,
    fake: Shared,
}

async fn world(pool: PgPool) -> W {
    let k = testkit::kit(&pool, "w").await;
    sqlx::query("UPDATE integration_connections SET status = 'active' WHERE workspace_id = $1")
        .bind(k.ws)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "WITH m AS (INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2), ($1, $3)),
              t AS (INSERT INTO teams (workspace_id, name, description) VALUES ($1, 'T', 'd') RETURNING id),
              p AS (INSERT INTO team_permissions (team_id, permission) SELECT id, 'integration.approve' FROM t)
         INSERT INTO team_members (team_id, user_id) SELECT id, $2 FROM t",
    )
    .bind(k.ws)
    .bind(k.approver)
    .bind(k.requester)
    .execute(&pool)
    .await
    .unwrap();
    // The kit's Odoo and NetSuite connections (WF-01 pair between them), plus Zoho and ERPNext.
    let rows: Vec<(String, Uuid)> = sqlx::query_as(
        "WITH z AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    VALUES ($1, 'zoho_inventory', 'z', '{}', $2, 'active'), ($1, 'erpnext', 'e', '{}', $2, 'active')
                    RETURNING provider, id)
         SELECT provider, id FROM z
         UNION ALL SELECT provider, id FROM integration_connections WHERE workspace_id = $1",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut ent = HashMap::new();
    for (provider, conn) in rows {
        let key = match provider.as_str() {
            "odoo" => "odoo",
            "netsuite" => "netsuite",
            "zoho_inventory" => "zoho",
            _ => "erpnext",
        };
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                 functional_currency_ref, created_by)
             VALUES ($1, $2, '1', 'Entity ' || $3, 'KES', $4) RETURNING id",
        )
        .bind(k.ws)
        .bind(conn)
        .bind(key)
        .bind(k.requester)
        .fetch_one(&pool)
        .await
        .unwrap();
        ent.insert(key, id);
    }
    let (clients, fake) = fake::start().await;
    W {
        pool,
        k,
        ent,
        clients,
        fake,
    }
}

impl W {
    fn client(&self, erp: &str) -> Client {
        match erp {
            "odoo" => self.clients.odoo(),
            "netsuite" => self.clients.netsuite(),
            "zoho" => self.clients.zoho(),
            _ => self.clients.erpnext(),
        }
    }

    /// Draft for `erps` (code MF-2KG, ERPNext gets its group and unit), submitted by the
    /// requester; returns the proposal.
    async fn proposal(&self, erps: &[&str]) -> Uuid {
        let fields = json!({"code": "MF-2KG", "uom": null, "category": null});
        let fields = fields.as_object().unwrap();
        let mut tx = self.pool.begin().await.unwrap();
        let p = repo::insert_proposal(
            &mut *tx,
            self.k.ws,
            "Maize flour 2 kg",
            &json!(fields),
            "draft",
            self.k.requester,
        )
        .await
        .unwrap();
        for erp in erps {
            let tpl = if *erp == "erpnext" {
                json!({"uom": "Nos", "category": "Products"})
            } else {
                json!({})
            };
            let resolved = resolve("Maize flour 2 kg", fields, &tpl);
            let t = NewTarget {
                entity_id: self.ent[erp],
                fields: &resolved,
                reasons: &[],
                existing: None,
            };
            repo::insert_target(&mut *tx, self.k.ws, p, &t)
                .await
                .unwrap();
        }
        service::request(&mut tx, self.k.ws, p, self.k.requester)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        p
    }

    /// Approve as the decide does: CAS + one execution + the dispatch arm (fan-out).
    async fn approve(&self, p: Uuid) -> HashMap<&'static str, Uuid> {
        let mut tx = self.pool.begin().await.unwrap();
        let req: Uuid = sqlx::query_scalar(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = (SELECT approval_request_id FROM item_proposals WHERE id = $1) RETURNING id",
        )
        .bind(p)
        .bind(self.k.approver)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.k.ws, req, super::WORKFLOW_KEY)
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.k.ws, super::WORKFLOW_KEY, e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        self.executions(p).await
    }

    async fn executions(&self, p: Uuid) -> HashMap<&'static str, Uuid> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT entity_id, execution_id FROM item_proposal_targets
             WHERE proposal_id = $1 AND execution_id IS NOT NULL",
        )
        .bind(p)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(entity, e)| (*self.ent.iter().find(|(_, v)| **v == entity).unwrap().0, e))
            .collect()
    }

    fn job(&self, e: Uuid) -> Job {
        Job {
            ws: self.k.ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        }
    }

    async fn exec(&self, erp: &str, e: Uuid) -> Step {
        let c = self.client(erp);
        execute::execute(&self.pool, &self.job(e), Ok(&c))
            .await
            .unwrap()
    }

    async fn status(&self, p: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM item_proposals WHERE id = $1")
            .bind(p)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn target(&self, p: Uuid, erp: &str) -> (String, Option<String>) {
        sqlx::query_as(
            "SELECT status, result_ext_id FROM item_proposal_targets WHERE proposal_id = $1 AND entity_id = $2",
        )
        .bind(p)
        .bind(self.ent[erp])
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.k.ws)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn wf15_one_approval_n_executions(pool: PgPool) {
    let w = world(pool).await;
    let erps = ["odoo", "netsuite", "zoho", "erpnext"];
    let p = w.proposal(&erps).await;
    assert_eq!(w.status(p).await, "pending_approval");
    let ex = w.approve(p).await;
    assert_eq!(ex.len(), 4, "one execution per target");
    assert_eq!(w.status(p).await, "executing");
    assert_eq!(
        w.count(
            "SELECT count(DISTINCT correlation_id) FROM workflow_executions
             WHERE workspace_id = $1 AND workflow_key = 'wf15_item_onboard'
               AND target_step = 'item_create' AND target_entity_id IS NOT NULL"
        )
        .await,
        4
    );
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE workspace_id = $1 AND kind = 'wf15_execute'")
            .await,
        4
    );
    for erp in erps {
        assert_eq!(w.exec(erp, ex[erp]).await, Step::Done);
        assert_eq!(fake::posts(&w.fake, erp), 1, "{erp}");
        let (status, id) = w.target(p, erp).await;
        assert_eq!(status, "done", "{erp}");
        assert!(id.is_some());
    }
    assert_eq!(w.status(p).await, "done");
    // Odoo keeps the variant (product.product) id; each execution's expectation is met.
    let odoo = w.target(p, "odoo").await.1.unwrap();
    assert!(odoo.parse::<i64>().unwrap() > 1000);
    assert_eq!(
        w.count(
            "SELECT count(*) FROM exchange_expectations
             WHERE workspace_id = $1 AND workflow_key = 'wf15_item_onboard' AND status = 'met'"
        )
        .await,
        4
    );
}

#[sqlx::test]
async fn wf15_existing_code_found_not_created(pool: PgPool) {
    let w = world(pool).await;
    let seeded = fake::seed(&w.fake, "zoho", "MF-2KG");
    let p = w.proposal(&["zoho"]).await;
    let ex = w.approve(p).await;
    w.exec("zoho", ex["zoho"]).await;
    assert_eq!(fake::posts(&w.fake, "zoho"), 0, "never created again");
    assert_eq!(
        w.target(p, "zoho").await,
        ("linked".to_owned(), Some(seeded.to_string()))
    );
    assert_eq!(w.status(p).await, "done");
}

#[sqlx::test]
async fn wf15_partial_failure_partially_done_retry_one_target(pool: PgPool) {
    let w = world(pool).await;
    sqlx::query(
        "UPDATE integration_connections SET status = 'disconnected'
         WHERE workspace_id = $1 AND provider = 'erpnext'",
    )
    .bind(w.k.ws)
    .execute(&w.pool)
    .await
    .unwrap();
    let p = w.proposal(&["odoo", "erpnext"]).await;
    let ex = w.approve(p).await;
    w.exec("odoo", ex["odoo"]).await;
    assert_eq!(w.status(p).await, "executing", "one target still live");
    w.exec("erpnext", ex["erpnext"]).await;
    assert_eq!(w.target(p, "erpnext").await.0, "failed");
    assert_eq!(w.status(p).await, "partially_done");
    // Fix the connection, retry only that execution (as POST …/retry does).
    sqlx::query(
        "UPDATE integration_connections SET status = 'active' WHERE workspace_id = $1;
         ",
    )
    .bind(w.k.ws)
    .execute(&w.pool)
    .await
    .unwrap();
    let mut tx = w.pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE workflow_executions SET status = 'queued', reason = NULL, phase = 'prechecking'
         WHERE id = $1",
    )
    .bind(ex["erpnext"])
    .execute(&mut *tx)
    .await
    .unwrap();
    dispatch::enqueue_execution(&mut tx, w.k.ws, super::WORKFLOW_KEY, ex["erpnext"])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(w.target(p, "erpnext").await.0, "executing");
    assert_eq!(
        w.count(
            "SELECT count(*) FROM workflow_executions WHERE workspace_id = $1
             AND workflow_key = 'wf15_item_onboard'"
        )
        .await,
        2,
        "no new execution"
    );
    w.exec("erpnext", ex["erpnext"]).await;
    assert_eq!(w.target(p, "erpnext").await.0, "done");
    assert_eq!(w.status(p).await, "done");
    assert_eq!(
        fake::posts(&w.fake, "odoo"),
        1,
        "the good target is never retried"
    );
    assert_eq!(fake::posts(&w.fake, "erpnext"), 1);
}

#[sqlx::test]
async fn wf15_eight_workers_one_post_per_target(pool: PgPool) {
    let w = Arc::new(world(pool).await);
    let p = w.proposal(&["netsuite", "zoho"]).await;
    let ex = w.approve(p).await;
    let gate = Arc::new(Barrier::new(16));
    let mut tasks = vec![];
    for erp in ["netsuite", "zoho"] {
        for _ in 0..8 {
            let (w, gate, e) = (w.clone(), gate.clone(), ex[erp]);
            tasks.push(tokio::spawn(async move {
                let c = w.client(erp);
                // Each worker holds a live job lease, as the rail gives it (no takeover).
                let job = w.job(e);
                sqlx::query(
                    "INSERT INTO jobs (workspace_id, kind, status, locked_by, locked_until)
                     VALUES ($1, 'wf15_execute', 'running', $2, now() + interval '5 minutes')",
                )
                .bind(w.k.ws)
                .bind(job.token)
                .execute(&w.pool)
                .await
                .unwrap();
                gate.wait().await;
                execute::execute(&w.pool, &job, Ok(&c)).await.unwrap()
            }));
        }
    }
    for t in tasks {
        t.await.unwrap();
    }
    assert_eq!(fake::posts(&w.fake, "netsuite"), 1);
    assert_eq!(fake::posts(&w.fake, "zoho"), 1);
    assert_eq!(
        w.count("SELECT count(*) FROM workflow_execution_attempts WHERE workspace_id = $1")
            .await,
        2
    );
    assert_eq!(w.status(p).await, "done");
}

#[sqlx::test]
async fn wf15_links_and_mappings_written_after_verify(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&["odoo", "netsuite"]).await;
    let ex = w.approve(p).await;
    let links = "SELECT count(*) FROM group_party_links WHERE workspace_id = $1";
    let maps =
        "SELECT count(*) FROM integration_mappings WHERE workspace_id = $1 AND entity = 'product'";
    assert_eq!(w.count(links).await, 0, "nothing before verify");
    w.exec("odoo", ex["odoo"]).await;
    assert_eq!(w.count(links).await, 1);
    assert_eq!(w.count(maps).await, 0, "a mapping needs both sides");
    w.exec("netsuite", ex["netsuite"]).await;
    let (kind, basis, status, key, by): (String, String, String, String, Uuid) = sqlx::query_as(
        "SELECT l.kind, l.match_basis, l.status, l.match_key, l.decided_by
         FROM group_party_links l JOIN group_parties g ON g.id = l.party_id
         WHERE l.workspace_id = $1 AND g.label = 'Maize flour 2 kg' LIMIT 1",
    )
    .bind(w.k.ws)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(
        (kind.as_str(), basis.as_str(), status.as_str(), key.as_str()),
        ("item", "code", "confirmed", "MF2KG")
    );
    assert_eq!(by, w.k.approver);
    assert_eq!(w.count(links).await, 2);
    assert_eq!(
        w.count("SELECT count(*) FROM group_parties WHERE workspace_id = $1")
            .await,
        1
    );
    let (pair, source, target): (Uuid, String, String) = sqlx::query_as(
        "SELECT pair_id, source_id, target_id FROM integration_mappings
         WHERE workspace_id = $1 AND entity = 'product'",
    )
    .bind(w.k.ws)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(pair, w.k.pair);
    assert_eq!(Some(source), w.target(p, "odoo").await.1);
    assert_eq!(Some(target), w.target(p, "netsuite").await.1);
}

#[sqlx::test]
async fn wf15_unclear_create_is_never_sent_twice(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&["zoho"]).await;
    let ex = w.approve(p).await;
    w.fake.lock().unwrap().fail_next.insert("zoho", 502);
    w.exec("zoho", ex["zoho"]).await;
    let (status, outcome): (String, Option<String>) = sqlx::query_as(
        "SELECT e.status, a.outcome FROM workflow_executions e
         JOIN workflow_execution_attempts a ON a.execution_id = e.id WHERE e.id = $1",
    )
    .bind(ex["zoho"])
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), outcome.as_deref()),
        ("awaiting_reconciliation", Some("ambiguous"))
    );
    // Another worker finds no queued row: no second create.
    w.exec("zoho", ex["zoho"]).await;
    assert_eq!(fake::posts(&w.fake, "zoho"), 1);
    assert_eq!(w.target(p, "zoho").await.0, "executing");
    // The item shows up in Zoho; reconcile reads it and finishes.
    let id = fake::seed(&w.fake, "zoho", "MF-2KG");
    let c = w.client("zoho");
    let job = Job {
        attempt: 1,
        max_attempts: 10,
        ..w.job(ex["zoho"])
    };
    execute::reconcile(&w.pool, &job, Ok(&c)).await.unwrap();
    assert_eq!(
        w.target(p, "zoho").await,
        ("done".to_owned(), Some(id.to_string()))
    );
    assert_eq!(fake::posts(&w.fake, "zoho"), 1);
    assert_eq!(w.status(p).await, "done");
}

#[sqlx::test]
async fn wf15_rejected_create_fails_target_only(pool: PgPool) {
    let w = world(pool).await;
    let p = w.proposal(&["netsuite", "odoo"]).await;
    let ex = w.approve(p).await;
    w.fake.lock().unwrap().fail_next.insert("netsuite", 400);
    w.exec("netsuite", ex["netsuite"]).await;
    w.exec("odoo", ex["odoo"]).await;
    assert_eq!(w.target(p, "netsuite").await.0, "failed");
    assert_eq!(w.target(p, "odoo").await.0, "done");
    assert_eq!(w.status(p).await, "partially_done");
    assert_eq!(
        w.count(
            "SELECT count(*) FROM exchange_expectations
             WHERE workspace_id = $1 AND status = 'failed'"
        )
        .await,
        1
    );
}

#[sqlx::test]
async fn wf15_office_creates_the_product_once_in_the_same_transaction(pool: PgPool) {
    let mut w = world(pool).await;
    let office: Uuid = sqlx::query_scalar(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    VALUES ($1, 'office', 'Sayla', '{}', $2, 'active') RETURNING id)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT $1, id, 'office', 'Own shop', 'KES', $2 FROM c RETURNING id",
    )
    .bind(w.k.ws)
    .bind(w.k.requester)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    w.ent.insert("office", office);
    sqlx::query(
        "WITH c AS (INSERT INTO currencies (workspace_id, name, asset_type) VALUES ($1, 'Shilling', 'KES'))
         INSERT INTO team_permissions (team_id, permission)
         SELECT id, 'product.create' FROM teams WHERE workspace_id = $1",
    )
    .bind(w.k.ws)
    .execute(&w.pool)
    .await
    .unwrap();
    let p = w.proposal(&["office"]).await;
    let ex = w.approve(p).await;
    let c = Client::Office(crate::integrations::providers::office::Client::new(
        w.pool.clone(),
        w.k.ws,
    ));
    execute::execute(&w.pool, &w.job(ex["office"]), Ok(&c))
        .await
        .unwrap();
    let (status, id) = w.target(p, "office").await;
    let why: Option<String> =
        sqlx::query_scalar("SELECT error_detail FROM workflow_executions WHERE id = $1")
            .bind(ex["office"])
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(status, "done", "{why:?}");
    let made: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM products WHERE workspace_id = $1 AND reference = 'MF-2KG'
           AND id = $2::uuid",
    )
    .bind(w.k.ws)
    .bind(id.unwrap())
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(made, 1);
    assert_eq!(w.status(p).await, "done");
    // Never ambiguous: no attempt row.
    assert_eq!(
        w.count("SELECT count(*) FROM workflow_execution_attempts WHERE workspace_id = $1")
            .await,
        0
    );
}
