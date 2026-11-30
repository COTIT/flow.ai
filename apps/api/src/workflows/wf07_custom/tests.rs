//! WF-07 engine tests (PLAN-WF02-07 §8.5) against the doc-copied fake Odoo.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    Clients, NOT_WIRED, advance,
    fake_odoo::{self, Order, Shared},
    poll, repo,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    author: Uuid,
    publisher: Uuid,
    pair: Uuid,
    def: Uuid,
    od: Shared,
    cl: Clients,
}

fn trig(pair: Uuid) -> Value {
    json!({"key":"so","kind":"trigger","library":"sales_order_created",
           "params":{"pair_id":pair,"system":"odoo"}})
}

fn wait(hours: i64) -> Value {
    json!({"key":"shipped","kind":"wait_until","library":"wait_fulfillment",
           "params":{"system":"odoo","deadline_hours":hours}})
}

fn handoff(key: &str) -> Value {
    json!({"key":key,"kind":"manual_handoff","library":"manual_handoff","instructions":"Invoice in NetSuite."})
}

fn approval() -> Value {
    json!({"key":"artwork","kind":"approval","library":"approval","instructions":"Check the artwork."})
}

async fn t(pool: PgPool) -> T {
    let (ws, author, publisher, pair, source): (Uuid, Uuid, Uuid, Uuid, Uuid) =
        sqlx::query_as(
            "WITH a AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('a@x.io', 'A', 'X', 'h') RETURNING id),
                  p AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('p@x.io', 'P', 'X', 'h') RETURNING id),
                  w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w7', id FROM a RETURNING id),
                  m AS (INSERT INTO workspace_members (workspace_id, user_id)
                        SELECT w.id, a.id FROM w, a UNION ALL SELECT w.id, p.id FROM w, p),
                  s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                        SELECT w.id, 'odoo', 'o', '{}', a.id, 'active' FROM w, a RETURNING id),
                  n AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                        SELECT w.id, 'netsuite', 'n', '{}', a.id, 'active' FROM w, a RETURNING id),
                  pr AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                             target_connection_id, config, created_by, status)
                         SELECT w.id, 'wf07_custom', s.id, n.id, '{}', a.id, 'active' FROM w, s, n, a
                         RETURNING id, source_connection_id, target_connection_id)
             SELECT w.id, a.id, p.id, pr.id, pr.source_connection_id
             FROM w, a, p, pr",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    let def: Uuid = sqlx::query_scalar(
        "INSERT INTO workflow_definitions (workspace_id, key, title, status, created_by)
         VALUES ($1, 'wholesale', 'Wholesale order', 'published', $2) RETURNING id",
    )
    .bind(ws)
    .bind(author)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (oc, od) = fake_odoo::start().await;
    let cl = Clients {
        pair_id: pair,
        source,
        odoo: Ok(oc),
        failed: vec![],
    };
    T {
        pool,
        ws,
        author,
        publisher,
        pair,
        def,
        od,
        cl,
    }
}

impl T {
    /// Publish version `n` with `steps`, published one hour ago (orders after it trigger).
    async fn publish(&self, n: i32, steps: Vec<Value>) -> Uuid {
        let spec = json!({"v":1,"title":"Wholesale order","steps":steps});
        sqlx::query_scalar(
            "INSERT INTO workflow_definition_versions (workspace_id, definition_id, version, spec,
                 spec_hash, validation, created_by, published_by, published_at)
             VALUES ($1, $2, $3, $4, repeat('a', 64), '{\"ok\":true}', $5, $6, now() - interval '1 hour')
             RETURNING id",
        )
        .bind(self.ws)
        .bind(self.def)
        .bind(n)
        .bind(spec)
        .bind(self.author)
        .bind(self.publisher)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    fn order(&self, id: i64, amount: &'static str, deliveries: Vec<&'static str>) {
        let at = (chrono::Utc::now() - chrono::Duration::minutes(30))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        self.od.lock().unwrap().orders.insert(
            id,
            Order {
                state: "sale",
                write_date: at,
                amount,
                deliveries,
            },
        );
    }

    async fn poll(&self) -> usize {
        let mut n = 0;
        for d in repo::published(&self.pool, 100).await.unwrap() {
            n += poll(&self.pool, &d, &self.cl).await.unwrap();
        }
        n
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

    async fn state(&self, run: Uuid) -> (String, i32, Vec<String>) {
        let (status, cur): (String, i32) =
            sqlx::query_as("SELECT status, current_step FROM workflow_runs WHERE id = $1")
                .bind(run)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let steps: Vec<String> = sqlx::query_scalar(
            "SELECT status FROM workflow_run_steps WHERE run_id = $1 ORDER BY step_no",
        )
        .bind(run)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        (status, cur, steps)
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

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.ws)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

#[sqlx::test]
async fn wf07_trigger_once_per_order(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), handoff("h")]).await;
    t.order(7, "1250.50", vec![]);
    assert_eq!(t.poll().await, 1);
    // Same order again (cursor, then a forced re-read): no second run.
    assert_eq!(t.poll().await, 0);
    sqlx::query("DELETE FROM integration_poll_cursors")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(t.poll().await, 0);
    let run = t.only_run().await;
    let (status, cur, steps) = t.state(run).await;
    assert_eq!((status.as_str(), cur), ("running", 1));
    assert_eq!(steps, s(&["done", "pending"]));
    let out = t.output(run, 0).await;
    assert_eq!(out["amount"], "1250.50");
    assert_eq!(out["order_id"], "7");
    let trigger_ref: String = sqlx::query_scalar("SELECT trigger_ref FROM workflow_runs")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(trigger_ref, format!("odoo:{}:sale.order:7", t.cl.source));
    // Orders older than the publish time never start a run.
    t.od.lock().unwrap().orders.insert(
        8,
        Order {
            state: "sale",
            write_date: "2020-01-01 00:00:00".into(),
            amount: "1",
            deliveries: vec![],
        },
    );
    sqlx::query("DELETE FROM integration_poll_cursors")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(t.poll().await, 0);
}

#[sqlx::test]
async fn wf07_retired_definition_starts_no_run(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), handoff("h")]).await;
    sqlx::query("UPDATE workflow_definitions SET status = 'retired'")
        .execute(&t.pool)
        .await
        .unwrap();
    t.order(7, "1", vec![]);
    assert_eq!(t.poll().await, 0);
}

async fn approve(t: &T, run: Uuid, decision: &str) -> Option<Uuid> {
    let req: Uuid = sqlx::query_scalar(
        "SELECT approval_request_id FROM workflow_run_steps WHERE run_id = $1 AND step_no = 1",
    )
    .bind(run)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE approval_requests SET status = $2, decided_by = $3, decided_at = now() WHERE id = $1",
    )
    .bind(req)
    .bind(decision)
    .bind(t.author)
    .execute(&t.pool)
    .await
    .unwrap();
    if decision != "approved" {
        return None;
    }
    // What the approve route adds in the same transaction.
    sqlx::query_scalar(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
             correlation_id, status)
         VALUES ($1, $2, 'wf07_custom', 'vz-' || replace(gen_random_uuid()::text, '-', ''), 'queued')
         RETURNING id",
    )
    .bind(t.ws)
    .bind(req)
    .fetch_one(&t.pool)
    .await
    .ok()
}

#[sqlx::test]
async fn wf07_run_pauses_at_approval_and_resumes(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), approval(), handoff("invoice")])
        .await;
    t.order(7, "10", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        (
            "waiting_approval".into(),
            1,
            s(&["done", "waiting", "pending"])
        )
    );
    let (status, requester, subject, perm): (String, Uuid, String, String) = sqlx::query_as(
        "SELECT status, requester_user_id, subject_ref, required_permission FROM approval_requests",
    )
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(status, "pending");
    assert_eq!(requester, t.publisher, "Q2: requester = publisher");
    assert_eq!(subject, format!("wf07:{run}:1"));
    assert_eq!(perm, "integration.approve");
    // Still pending: nothing moves.
    t.step(run).await;
    assert_eq!(t.state(run).await.0, "waiting_approval");
    let exec = approve(&t, run, "approved").await.unwrap();
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("running".into(), 2, s(&["done", "done", "pending"]))
    );
    // No write step follows: the approve's execution never runs.
    let (e_status, reason): (String, String) =
        sqlx::query_as("SELECT status, reason FROM workflow_executions WHERE id = $1")
            .bind(exec)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        (e_status.as_str(), reason.as_str()),
        ("cancelled", "no_write_step")
    );
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        (
            "waiting_handoff".into(),
            2,
            s(&["done", "done", "handed_off"])
        )
    );
    assert_eq!(
        t.output(run, 2).await["instructions"],
        "Invoice in NetSuite."
    );
    assert_eq!(
        t.count(
            "SELECT count(*) FROM workflow_events WHERE workspace_id = $1 AND kind = 'run_step'"
        )
        .await,
        4
    );
}

#[sqlx::test]
async fn wf07_rejected_approval_fails_run(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), approval(), handoff("h")])
        .await;
    t.order(7, "10", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    approve(&t, run, "rejected").await;
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("failed".into(), 1, s(&["done", "failed", "skipped"]))
    );
}

#[sqlx::test]
async fn wf07_approval_blocked_without_other_approver(pool: PgPool) {
    let t = t(pool).await;
    // Only the publisher is a member: nobody else may decide.
    t.publish(1, vec![trig(t.pair), approval()]).await;
    sqlx::query("DELETE FROM workspace_members WHERE user_id = $1")
        .bind(t.author)
        .execute(&t.pool)
        .await
        .unwrap();
    t.order(7, "10", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    let (status, reasons): (String, Vec<String>) =
        sqlx::query_as("SELECT status, blocked_reasons FROM approval_requests")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), reasons),
        ("blocked", s(&["no_eligible_approver"]))
    );
    // Another approver joins: next tick unblocks.
    sqlx::query("INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2)")
        .bind(t.ws)
        .bind(t.author)
        .execute(&t.pool)
        .await
        .unwrap();
    t.step(run).await;
    let status: String = sqlx::query_scalar("SELECT status FROM approval_requests")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
}

#[sqlx::test]
async fn wf07_concurrent_ticks_move_once(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), approval()]).await;
    t.order(7, "10", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    let (a, b) = tokio::join!(
        advance(&t.pool, t.ws, run, &t.cl),
        advance(&t.pool, t.ws, run, &t.cl)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(
        t.count("SELECT count(*) FROM approval_requests WHERE workspace_id = $1")
            .await,
        1
    );
    assert_eq!(
        t.count("SELECT count(*) FROM workflow_events WHERE workspace_id = $1 AND payload->>'step_no' = '1'")
            .await,
        1
    );
}

#[sqlx::test]
async fn wf07_inflight_run_keeps_version(pool: PgPool) {
    let t = t(pool).await;
    let v1 = t
        .publish(1, vec![trig(t.pair), approval(), handoff("h")])
        .await;
    t.order(7, "10", vec![]);
    t.poll().await;
    let run1 = t.only_run().await;
    t.step(run1).await;
    let v2 = t.publish(2, vec![trig(t.pair), handoff("only")]).await;
    t.order(8, "10", vec![]);
    t.poll().await;
    let version = |run: Uuid| {
        let pool = t.pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT version_id FROM workflow_runs WHERE id = $1")
                .bind(run)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(version(run1).await, v1);
    let run2: Uuid = sqlx::query_scalar("SELECT id FROM workflow_runs WHERE id <> $1")
        .bind(run1)
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(version(run2).await, v2);
    approve(&t, run1, "approved").await;
    t.step(run1).await;
    t.step(run1).await;
    // v1's three steps, not v2's two.
    assert_eq!(
        t.state(run1).await,
        (
            "waiting_handoff".into(),
            2,
            s(&["done", "done", "handed_off"])
        )
    );
}

#[sqlx::test]
async fn wf07_missing_data_pauses_with_incident(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), wait(1)]).await;
    t.order(7, "10", vec!["assigned"]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("waiting_data".into(), 1, s(&["done", "waiting"]))
    );
    t.step(run).await;
    let incidents =
        "SELECT count(*) FROM workflow_incidents WHERE workspace_id = $1 AND kind = 'waiting_data'
                       AND status = 'open' AND category = 'missing'";
    assert_eq!(t.count(incidents).await, 0, "deadline not passed yet");
    sqlx::query(
        "UPDATE workflow_run_steps SET due_at = now() - interval '1 minute' WHERE step_no = 1",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    t.step(run).await;
    t.step(run).await;
    assert_eq!(t.count(incidents).await, 1, "opened once");
    assert_eq!(t.state(run).await.0, "waiting_data");
    // Delivered: the wait ends, the run finishes.
    t.od.lock().unwrap().orders.get_mut(&7).unwrap().deliveries = vec!["done", "cancel"];
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("running".into(), 2, s(&["done", "done"]))
    );
    assert_eq!(t.output(run, 1).await["done_deliveries"], "1");
    t.step(run).await;
    assert_eq!(t.state(run).await.0, "succeeded");
    assert!(
        t.count("SELECT count(*) FROM ext_records WHERE workspace_id = $1 AND kind = 'delivery'")
            .await
            >= 2,
        "every read is kept in the snapshot"
    );
}

#[sqlx::test]
async fn wf07_condition_false_skips(pool: PgPool) {
    let t = t(pool).await;
    let cond = json!({"key":"big","kind":"condition",
                      "condition":{"left":"so.output.amount","op":"gt","right":"1000"}});
    let guarded = json!({"key":"small","kind":"manual_handoff","library":"manual_handoff",
                         "instructions":"x","condition":{"left":"so.output.amount","op":"lt","right":"10"}});
    t.publish(1, vec![trig(t.pair), guarded, cond, handoff("h")])
        .await;
    t.order(7, "999.99", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        (
            "succeeded".into(),
            2,
            s(&["done", "skipped", "done", "skipped"])
        )
    );
    assert_eq!(t.output(run, 2).await["passed"], false);
}

#[sqlx::test]
async fn wf07_condition_numeric_in_sql(pool: PgPool) {
    let t = t(pool).await;
    for (l, op, r, want) in [
        (Some("1000.00"), "eq", Some("1000"), true),
        (Some("1000.001"), "gt", Some("1000"), true),
        (Some("-1"), "lt", Some("0"), true),
        (Some("5"), "ne", Some("5.0"), false),
        (None, "gt", Some("0"), false),
        (None, "exists", None, false),
        (Some("0"), "exists", None, true),
        (
            Some("99999999999999999999999999999.5"),
            "gte",
            Some("99999999999999999999999999999.4"),
            true,
        ),
    ] {
        assert_eq!(
            repo::compare(&t.pool, l, op, r).await.unwrap(),
            want,
            "{l:?} {op} {r:?}"
        );
    }
}

#[sqlx::test]
async fn wf07_odoo_403_hands_off(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), wait(1)]).await;
    t.order(7, "10", vec!["assigned"]);
    t.poll().await;
    let run = t.only_run().await;
    t.od.lock().unwrap().errors.push_back((
        "stock.picking.type/search_read".into(),
        403,
        json!({"name": "odoo.exceptions.AccessError", "message": "You are not allowed to access 'Operation Type'."}),
    ));
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("waiting_handoff".into(), 1, s(&["done", "handed_off"]))
    );
    assert!(t.output(run, 1).await["instructions"].as_str().is_some());
}

#[sqlx::test]
async fn wf07_429_retries_next_tick(pool: PgPool) {
    let t = t(pool).await;
    t.publish(1, vec![trig(t.pair), wait(1)]).await;
    t.order(7, "10", vec!["done"]);
    t.poll().await;
    let run = t.only_run().await;
    t.od.lock().unwrap().errors.push_back((
        "stock.picking/search_read".into(),
        429,
        json!({"name": "werkzeug.exceptions.TooManyRequests", "message": "Too many requests"}),
    ));
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("running".into(), 1, s(&["done", "pending"]))
    );
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("running".into(), 2, s(&["done", "done"]))
    );
}

#[sqlx::test]
async fn wf07_unwired_step_hands_off(pool: PgPool) {
    let t = t(pool).await;
    t.publish(
        1,
        vec![
            trig(t.pair),
            json!({"key":"stock","kind":"action","library":"check_stock"}),
        ],
    )
    .await;
    t.order(7, "10", vec![]);
    t.poll().await;
    let run = t.only_run().await;
    t.step(run).await;
    assert_eq!(t.state(run).await.0, "waiting_handoff");
    assert_eq!(t.output(run, 1).await["instructions"], NOT_WIRED);
    assert!(
        t.od.lock()
            .unwrap()
            .calls
            .iter()
            .all(|c| c.starts_with("sale.order"))
    );
}

#[sqlx::test]
async fn wf07_unavailable_capability_becomes_handoff(pool: PgPool) {
    let mut t = t(pool).await;
    t.publish(1, vec![trig(t.pair), wait(1)]).await;
    t.order(7, "10", vec!["done"]);
    t.poll().await;
    t.cl.failed = vec!["fulfillment.read".into()];
    let run = t.only_run().await;
    t.step(run).await;
    assert_eq!(
        t.state(run).await,
        ("waiting_handoff".into(), 1, s(&["done", "handed_off"]))
    );
    assert!(
        !t.od
            .lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c.starts_with("stock.picking")),
        "no read of a capability the probe says is missing"
    );
}

#[sqlx::test]
async fn wf07_failed_capabilities_from_probe(pool: PgPool) {
    let t = t(pool).await;
    sqlx::query(
        "UPDATE integration_connections SET last_probe = '[{\"key\":\"fulfillment.read\",\"ok\":false},
             {\"key\":\"auth.token\",\"ok\":true}]' WHERE id = $1",
    )
    .bind(t.cl.source)
    .execute(&t.pool)
    .await
    .unwrap();
    let failed = repo::failed_capabilities(&t.pool, t.ws, t.pair)
        .await
        .unwrap();
    assert_eq!(failed, s(&["fulfillment.read"]));
}

#[sqlx::test]
async fn wf07_test_run_makes_no_writes(pool: PgPool) {
    let t = t(pool).await;
    t.order(7, "10", vec!["done"]);
    let spec: super::spec::Spec = serde_json::from_value(json!({"v":1,"title":"x","steps":[
        trig(t.pair), approval(), wait(1),
        {"key":"inv","kind":"action","library":"invoice_after_fulfillment"}, handoff("h")
    ]}))
    .unwrap();
    let out = super::dry_run(&t.pool, t.ws, &spec, Some(&t.cl))
        .await
        .unwrap();
    assert_eq!(out.len(), 5);
    assert_eq!(out[0].1.as_ref().unwrap()["order_id"], "7");
    assert_eq!(out[2].1.as_ref().unwrap()["done_deliveries"], "1");
    assert!(out[3].0.contains("not sent"), "{}", out[3].0);
    let calls = t.od.lock().unwrap().calls.clone();
    assert!(
        !calls.is_empty() && calls.iter().all(|c| c.ends_with("/search_read")),
        "{calls:?}"
    );
    assert_eq!(
        t.count("SELECT count(*) FROM workflow_runs WHERE workspace_id = $1")
            .await,
        0
    );
    assert_eq!(
        t.count("SELECT count(*) FROM approval_requests WHERE workspace_id = $1")
            .await,
        0
    );
}
