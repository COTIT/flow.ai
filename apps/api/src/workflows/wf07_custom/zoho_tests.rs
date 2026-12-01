//! WF-07 read steps on Zoho Inventory (PLAN-ZOHO §14.4, contracts §12.13) against the
//! doc-copied fake: the sales-order trigger and the wait for shipment. Nothing is written.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Clients, advance, poll, repo};
use crate::integrations::{
    capability::{ErrorClass, ProviderError},
    providers::zoho::fake,
};

const SO: &str = "4815000000044895";

struct T {
    pool: PgPool,
    ws: Uuid,
    author: Uuid,
    publisher: Uuid,
    pair: Uuid,
    def: Uuid,
    z: fake::Shared,
    cl: Clients,
}

fn not_live() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "not used".into(),
        code: None,
        http_status: None,
    }
}

async fn t(pool: PgPool, budget: i64) -> T {
    let (ws, author, publisher, pair, conn): (Uuid, Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH a AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('a@x.io', 'A', 'X', 'h') RETURNING id),
              p AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('p@x.io', 'P', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w7z', id FROM a RETURNING id),
              m AS (INSERT INTO workspace_members (workspace_id, user_id)
                    SELECT w.id, a.id FROM w, a UNION ALL SELECT w.id, p.id FROM w, p),
              z AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{}', a.id, 'active' FROM w, a RETURNING id),
              pr AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                         target_connection_id, config, created_by, status)
                     SELECT w.id, 'wf07_custom', z.id, z.id, '{}', a.id, 'active' FROM w, z, a
                     RETURNING id, source_connection_id)
         SELECT w.id, a.id, p.id, pr.id, pr.source_connection_id FROM w, a, p, pr",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let def: Uuid = sqlx::query_scalar(
        "INSERT INTO workflow_definitions (workspace_id, key, title, status, created_by)
         VALUES ($1, 'zorders', 'Zoho order', 'published', $2) RETURNING id",
    )
    .bind(ws)
    .bind(author)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (base, z) = fake::start().await;
    z.lock().unwrap().lists.insert("salesorders".into(), vec![]);
    let cl = Clients {
        pair_id: pair,
        source: conn,
        target: conn,
        odoo: Err(not_live()),
        netsuite: Err(not_live()),
        zoho: Ok((fake::client(&base), budget)),
        failed: vec![],
    };
    T {
        pool,
        ws,
        author,
        publisher,
        pair,
        def,
        z,
        cl,
    }
}

fn trig(pair: Uuid) -> Value {
    json!({"key":"so","kind":"trigger","library":"sales_order_created",
           "params":{"pair_id":pair,"system":"zoho_inventory"}})
}

fn wait() -> Value {
    json!({"key":"shipped","kind":"wait_until","library":"wait_fulfillment",
           "params":{"system":"zoho_inventory","deadline_hours":24}})
}

fn handoff() -> Value {
    json!({"key":"h","kind":"manual_handoff","library":"manual_handoff",
           "instructions":"Pack it."})
}

/// `list-all-sales-orders-response` row (YML/salesorders fields).
fn row(id: &str, status: &str, modified: &str) -> Value {
    json!({"salesorder_id": id, "salesorder_number": format!("SO-{}", &id[id.len() - 2..]),
           "status": status, "date": "2026-12-01", "currency_code": "USD",
           "total": serde_json::from_str::<Value>("40.60").unwrap(),
           "quantity": 2, "quantity_invoiced": 0, "quantity_packed": 0, "quantity_shipped": 0,
           "created_time": modified, "last_modified_time": modified})
}

fn recent() -> String {
    (chrono::Utc::now() - chrono::Duration::minutes(10))
        .format("%Y-%m-%dT%H:%M:%S%z")
        .to_string()
}

impl T {
    async fn publish(&self, steps: Vec<Value>) {
        let spec = json!({"v":1,"title":"Zoho order","steps":steps});
        sqlx::query(
            "INSERT INTO workflow_definition_versions (workspace_id, definition_id, version, spec,
                 spec_hash, validation, created_by, published_by, published_at)
             VALUES ($1, $2, 1, $3, repeat('a', 64), '{\"ok\":true}', $4, $5, now() - interval '1 hour')",
        )
        .bind(self.ws)
        .bind(self.def)
        .bind(spec)
        .bind(self.author)
        .bind(self.publisher)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    fn rows(&self, rows: Vec<Value>) {
        self.z
            .lock()
            .unwrap()
            .lists
            .insert("salesorders".into(), rows);
    }

    /// GET-one SO with lines `(quantity, quantity_shipped)`.
    fn order(&self, lines: &[(&str, &str)]) {
        let items: Vec<Value> = lines
            .iter()
            .enumerate()
            .map(|(n, (q, s))| {
                json!({"line_item_id": format!("48150000000449{n:02}"), "item_id": "4815000000044208",
                       "quantity": serde_json::from_str::<Value>(q).unwrap(),
                       "quantity_packed": 0,
                       "quantity_shipped": serde_json::from_str::<Value>(s).unwrap()})
            })
            .collect();
        let so = json!({"salesorder_id": SO, "salesorder_number": "SO-95", "status": "confirmed",
                        "line_items": items, "packages": []});
        self.z
            .lock()
            .unwrap()
            .records
            .insert(format!("salesorders/{SO}"), fake::one("salesorder", so));
    }

    async fn poll(&self) -> usize {
        let mut n = 0;
        for d in repo::published(&self.pool, 100).await.unwrap() {
            n += poll(&self.pool, &d, &self.cl).await.unwrap();
        }
        n
    }

    /// Let the 15-minute read spacing pass (trigger cursor and order reads).
    async fn later(&self) {
        sqlx::query(
            "UPDATE integration_poll_cursors SET cursor_ts = cursor_ts - interval '1 hour'
             WHERE workspace_id = $1 AND stream LIKE 'wf07-zoho-poll:%'",
        )
        .bind(self.ws)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE ext_read_runs SET started_at = started_at - interval '1 hour'
             WHERE workspace_id = $1",
        )
        .bind(self.ws)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn only_run(&self) -> Uuid {
        sqlx::query_scalar("SELECT id FROM workflow_runs WHERE workspace_id = $1")
            .bind(self.ws)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn step(&self, run: Uuid) {
        advance(&self.pool, self.ws, run, &self.cl).await.unwrap();
    }

    async fn state(&self, run: Uuid) -> (String, i32) {
        sqlx::query_as("SELECT status, current_step FROM workflow_runs WHERE id = $1")
            .bind(run)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn output(&self, run: Uuid, n: i32) -> Value {
        sqlx::query_scalar::<_, Option<Value>>(
            "SELECT output FROM workflow_run_steps WHERE run_id = $1 AND step_no = $2",
        )
        .bind(run)
        .bind(n)
        .fetch_one(&self.pool)
        .await
        .unwrap()
        .unwrap_or(Value::Null)
    }

    fn gets(&self, path: &str) -> usize {
        fake::api_calls(&self.z)
            .iter()
            .filter(|s| s.method == "GET" && s.path == format!("/inventory/v1/{path}"))
            .count()
    }
}

#[sqlx::test]
async fn zoho_wf07_trigger_starts_one_run_per_confirmed_order(pool: PgPool) {
    let t = t(pool, 500).await;
    t.publish(vec![trig(t.pair), handoff()]).await;
    t.rows(vec![
        row(SO, "confirmed", &recent()),
        row("4815000000044801", "draft", &recent()),
        row("4815000000044802", "confirmed", "2020-01-01T00:00:00.000Z"),
    ]);
    assert_eq!(t.poll().await, 1);
    let run = t.only_run().await;
    let out = t.output(run, 0).await;
    assert_eq!(out["order_id"], SO);
    assert_eq!(out["name"], "SO-95");
    assert_eq!(out["amount"], "40.60");
    assert_eq!(out["currency"], "USD");
    let trigger_ref: String =
        sqlx::query_scalar("SELECT trigger_ref FROM workflow_runs WHERE id = $1")
            .bind(run)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        trigger_ref,
        format!("zoho_inventory:{}:salesorder:{SO}", t.cl.source)
    );
    // within 15 minutes nothing is read again; later, a known order starts no second run
    assert_eq!(t.poll().await, 0);
    assert_eq!(t.gets("salesorders"), 1);
    t.later().await;
    assert_eq!(t.poll().await, 0);
    assert_eq!(t.gets("salesorders"), 2);
    assert!(fake::api_calls(&t.z).iter().all(|s| s.method == "GET"));
}

#[sqlx::test]
async fn zoho_wf07_wait_is_done_when_every_line_shipped(pool: PgPool) {
    let t = t(pool, 500).await;
    t.publish(vec![trig(t.pair), wait(), handoff()]).await;
    t.rows(vec![row(SO, "confirmed", &recent())]);
    t.order(&[("2", "2"), ("1.5", "0")]);
    assert_eq!(t.poll().await, 1);
    let run = t.only_run().await;
    t.step(run).await; // trigger done → wait
    t.step(run).await; // one line still open
    assert_eq!(t.state(run).await, ("waiting_data".into(), 1));
    // read again only after the spacing: then every line is shipped
    t.order(&[("2", "2"), ("1.5", "1.5")]);
    t.step(run).await;
    assert_eq!(t.gets(&format!("salesorders/{SO}")), 1, "spaced 15 minutes");
    t.later().await;
    t.step(run).await;
    assert_eq!(t.state(run).await.1, 2, "moved to the hand-off");
    assert_eq!(t.output(run, 1).await["done_deliveries"], "2");
}

#[sqlx::test]
async fn zoho_wf07_budget_spent_reads_nothing(pool: PgPool) {
    let t = t(pool, 0).await;
    t.publish(vec![trig(t.pair), handoff()]).await;
    t.rows(vec![row(SO, "confirmed", &recent())]);
    assert_eq!(t.poll().await, 0);
    assert!(fake::api_calls(&t.z).is_empty());
}
