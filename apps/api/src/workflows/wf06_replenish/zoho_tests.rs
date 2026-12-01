//! WF-06 with Zoho Inventory (PLAN-ZOHO §14.2, contracts §12.12) against the doc-copied fake:
//! proposals from per-location replenishment rules + location stock, one draft PO per approved
//! proposal, at most once.

use std::time::Duration;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{repo, zoho};
use crate::{
    integrations::providers::zoho::{
        self as zi,
        fake::{self, Create},
    },
    jobs::runner::Step,
    modules::{approvals::repo as approvals, replenishment::repo as proposals},
    workflows::{dispatch, testkit, wf01_purchase::execute::Job},
};

const ITEM: &str = "4815000000044208";
const LOC: &str = "4815000000033001";
const RULE: &str = "4815000000045001";
const VENDOR: &str = "4815000000009901";

struct W {
    pool: PgPool,
    ws: Uuid,
    requester: Uuid,
    approver: Uuid,
    conn: Uuid,
    pair: repo::Pair,
    z: fake::Shared,
    c: zi::Client,
}

#[derive(Debug, sqlx::FromRow)]
struct P {
    id: Uuid,
    status: String,
    orderpoint_ref: String,
    location_ref: Option<String>,
    qty: String,
    blocked_reasons: Vec<String>,
    unit_price: Option<String>,
    est_cost: Option<String>,
    supplier_ref: Option<String>,
    result_rfq_ref: Option<String>,
}

/// Workspace with a single-system Zoho WF-06 pair (target = source), members allowed to approve.
async fn world(pool: PgPool, name: &str) -> W {
    let k = testkit::kit(&pool, name).await;
    let (conn, pair): (Uuid, Uuid) = sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config,
                        created_by, status)
                    VALUES ($1, 'zoho_inventory', 'Zoho', '{}', $2, 'active') RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1, 'wf06_replenish', c.id, c.id, '{}', $2, 'active' FROM c
         RETURNING source_connection_id, id",
    )
    .bind(k.ws)
    .bind(k.requester)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "WITH m AS (INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2), ($1, $3)),
              t AS (INSERT INTO teams (workspace_id, name, description) VALUES ($1, 'T', 'd') RETURNING id),
              p AS (INSERT INTO team_permissions (team_id, permission)
                    SELECT id, 'integration.approve' FROM t)
         INSERT INTO team_members (team_id, user_id) SELECT id, $2 FROM t",
    )
    .bind(k.ws)
    .bind(k.approver)
    .bind(k.requester)
    .execute(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, k.ws, pair).await.unwrap().unwrap();
    let (base, z) = fake::start().await;
    z.lock().unwrap().lists.insert("items".into(), vec![]);
    W {
        pool,
        ws: k.ws,
        requester: k.requester,
        approver: k.approver,
        conn,
        pair,
        z,
        c: fake::client(&base).with_timeout(Duration::from_millis(400)),
    }
}

/// ZI/replenishment "Retrieve replenishment configurations for associated locations" example
/// rule (type `manual`), with `patch` laid over it.
fn rule(id: &str, item: &str, patch: Value) -> Value {
    let mut r = json!({"replenishment_configuration_id": id.parse::<u64>().unwrap(),
        "item_id": item.parse::<u64>().unwrap(), "item_name": "HDMI Cable", "unit": "pcs",
        "item_status": "active", "location_id": LOC.parse::<u64>().unwrap(),
        "location_name": "New York", "location_status": "active", "status": "active",
        "pause_till_date": "2026-05-01", "type": "manual", "order_type": "purchase_order",
        "trigger": "daily", "trigger_frequency": "1", "trigger_frequency_period": "day",
        "reorder_level": 10, "max_stock_level": 50, "order_multiple": 5,
        "max_order_quantity": 200, "min_order_quantity": 1,
        "preferred_vendor_id": VENDOR.parse::<u64>().unwrap(),
        "preferred_vendor_name": "Zylker Supplies", "preferred_vendor_status": "active",
        "preferred_location_id": 4815000000034001u64, "preferred_location_name": "Los Angeles",
        "preferred_location_status": "active"});
    for (k, v) in patch.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

impl W {
    /// One item: list row (`purchase_rate` 12.5, unit pcs), its location rules and its stock
    /// at `LOC` (`location_stock_on_hand`, string as the doc types it).
    fn item(&self, item: &str, rules: Vec<Value>, on_hand: Value) {
        let row = json!({"item_id": item.parse::<u64>().unwrap(), "name": "HDMI Cable",
            "status": "active", "unit": "pcs", "purchase_rate": 12.5, "reorder_level": 10});
        let locations: Vec<Value> = rules
            .into_iter()
            .map(|r| {
                json!({"location_id": r["location_id"], "location_name": "New York",
                            "replenishment_configuration": r})
            })
            .collect();
        let body = json!({"code": 0, "message": "Replenishment details fetched successfully.",
            "replenishment_configurations": {"item_id": item.parse::<u64>().unwrap(),
                "name": "HDMI Cable", "sku": "HDMI-001", "locations": locations}});
        let detail = json!({"item_id": item.parse::<u64>().unwrap(), "name": "HDMI Cable",
            "unit": "pcs", "status": "active",
            "locations": [{"location_id": LOC, "location_name": "New York", "status": "active",
                "is_primary": true, "location_stock_on_hand": on_hand,
                "location_available_stock": "", "location_actual_available_stock": ""}]});
        let mut s = self.z.lock().unwrap();
        s.lists.get_mut("items").unwrap().push(row.clone());
        s.records
            .insert(format!("items/{item}/locations/replenishments"), body);
        s.records
            .insert(format!("items/{item}"), fake::one("item", row));
        s.item_details.insert(item.into(), detail);
    }

    fn stock(&self, item: &str, on_hand: &str) {
        let mut s = self.z.lock().unwrap();
        let d = s.item_details.get_mut(item).unwrap();
        d["locations"][0]["location_stock_on_hand"] = json!(on_hand);
    }

    async fn scan(&self) {
        let r = zoho::scan_pair(&self.pool, &self.pair, Ok(&self.c), 500, (1, 5))
            .await
            .unwrap();
        assert_eq!(r, Step::Done);
    }

    async fn props(&self) -> Vec<P> {
        sqlx::query_as(
            "SELECT id, status, orderpoint_ref, location_ref, qty::text AS qty, blocked_reasons,
                    unit_price::text AS unit_price, est_cost::text AS est_cost, supplier_ref,
                    result_rfq_ref
             FROM replenish_proposals WHERE workspace_id = $1 ORDER BY created_at, id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn one(&self) -> P {
        let mut v = self.props().await;
        assert_eq!(v.len(), 1, "{v:?}");
        v.pop().unwrap()
    }

    /// Submit (requester) and approve (approver) like the routes do; returns the execution.
    async fn approve(&self, proposal: Uuid) -> Uuid {
        let mut tx = self.pool.begin().await.unwrap();
        let req = proposals::submit(&mut tx, self.ws, proposal, self.requester)
            .await
            .unwrap()
            .unwrap();
        sqlx::query(
            "UPDATE approval_requests SET status = 'approved', decided_by = $2, decided_at = now()
             WHERE id = $1",
        )
        .bind(req)
        .bind(self.approver)
        .execute(&mut *tx)
        .await
        .unwrap();
        let e = approvals::insert_execution(&mut *tx, self.ws, req, "wf06_replenish")
            .await
            .unwrap();
        dispatch::enqueue_execution(&mut tx, self.ws, "wf06_replenish", e)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        e
    }

    fn job(&self, ws: Uuid, e: Uuid) -> Job {
        Job {
            ws,
            execution_id: e,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        }
    }

    async fn exec(&self, e: Uuid) -> Step {
        zoho::execute(&self.pool, &self.job(self.ws, e), Ok(&self.c))
            .await
            .unwrap()
    }

    async fn status(&self, e: Uuid) -> (String, Option<String>) {
        sqlx::query_as("SELECT status, reason FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn correlation(&self, e: Uuid) -> String {
        sqlx::query_scalar("SELECT correlation_id FROM workflow_executions WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn posts(&self) -> Vec<fake::Seen> {
        fake::api_calls(&self.z)
            .into_iter()
            .filter(|s| s.method == "POST")
            .collect()
    }
}

#[sqlx::test]
async fn zoho_wf06_proposes_from_a_manual_rule_and_location_stock(pool: PgPool) {
    let w = world(pool, "zw6a").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let p = w.one().await;
    // 50 − 8 = 42, rounded up to the multiple 5 → 45; within 1..200
    assert_eq!(p.status, "draft", "{p:?}");
    assert_eq!(p.qty, "45");
    assert_eq!(p.unit_price.as_deref(), Some("12.5"));
    assert_eq!(p.est_cost.as_deref(), Some("562.50"));
    let c = w.conn;
    assert_eq!(
        p.orderpoint_ref,
        format!("zoho_inventory:{c}:replenishment:{RULE}")
    );
    assert_eq!(
        p.location_ref,
        Some(format!("zoho_inventory:{c}:location:{LOC}"))
    );
    assert_eq!(
        p.supplier_ref,
        Some(format!("zoho_inventory:{c}:vendor:{VENDOR}"))
    );
    let calls = fake::api_calls(&w.z);
    assert!(calls.iter().all(|s| s.method == "GET"), "scan only reads");
    let paths: Vec<&str> = calls.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/inventory/v1/items",
            &format!("/inventory/v1/items/{ITEM}/locations/replenishments"),
            "/inventory/v1/itemdetails",
        ]
    );
}

#[sqlx::test]
async fn zoho_wf06_skips_auto_paused_transfer_unknown_and_stocked(pool: PgPool) {
    let w = world(pool, "zw6b").await;
    let cases = [
        json!({"type": "auto"}),
        json!({"status": "paused"}),
        json!({"order_type": "transfer_order"}),
    ];
    for (n, patch) in cases.into_iter().enumerate() {
        let item = format!("48150000000442{n:02}");
        w.item(
            &item,
            vec![rule(&format!("48150000000450{n:02}"), &item, patch)],
            json!("2"),
        );
    }
    w.item(
        "4815000000044290",
        vec![rule("4815000000045090", "4815000000044290", json!({}))],
        json!(""),
    );
    w.item(
        "4815000000044291",
        vec![rule("4815000000045091", "4815000000044291", json!({}))],
        json!("11"),
    );
    w.scan().await;
    assert!(w.props().await.is_empty(), "{:?}", w.props().await);
}

#[sqlx::test]
async fn zoho_wf06_quantity_clamped_to_order_limits(pool: PgPool) {
    let w = world(pool, "zw6c").await;
    // 50 − 0 = 50, raised to the minimum order 60
    w.item(
        ITEM,
        vec![rule(RULE, ITEM, json!({"min_order_quantity": 60}))],
        json!("0"),
    );
    w.scan().await;
    assert_eq!(w.one().await.qty, "60");
    // capped at the maximum order 20
    let w = world(w.pool.clone(), "zw6c2").await;
    w.item(
        ITEM,
        vec![rule(RULE, ITEM, json!({"max_order_quantity": 20}))],
        json!("0"),
    );
    w.scan().await;
    assert_eq!(w.one().await.qty, "20");
}

#[sqlx::test]
async fn zoho_wf06_no_preferred_vendor_is_blocked(pool: PgPool) {
    let w = world(pool, "zw6d").await;
    w.item(
        ITEM,
        vec![rule(RULE, ITEM, json!({"preferred_vendor_id": ""}))],
        json!("8"),
    );
    w.scan().await;
    let p = w.one().await;
    assert_eq!(p.status, "blocked");
    assert_eq!(p.blocked_reasons, vec!["missing_supplier".to_string()]);
}

#[sqlx::test]
async fn zoho_wf06_open_po_sent_by_sayla_is_not_proposed_again(pool: PgPool) {
    let w = world(pool, "zw6l").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.exec(e).await;
    let po = format!("purchaseorders/{}", 4815000000044972u64 + 1);
    // the PO is still a draft in Zoho and the stock unchanged: no second proposal
    w.scan().await;
    assert_eq!(w.one().await.status, "done");
    assert!(
        fake::api_calls(&w.z)
            .iter()
            .any(|s| s.method == "GET" && s.path == format!("/inventory/v1/{po}")),
        "the open check reads the PO Sayla sent"
    );
    // once Zoho shows it received, a still-low stock is proposed again
    w.z.lock().unwrap().records.get_mut(&po).unwrap()["purchase_order"]["status"] =
        json!("Received");
    w.scan().await;
    let v = w.props().await;
    assert_eq!(v.len(), 2, "{v:?}");
    assert_eq!(v[1].status, "draft");
}

#[sqlx::test]
async fn zoho_wf06_need_gone_supersedes(pool: PgPool) {
    let w = world(pool, "zw6e").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    w.stock(ITEM, "40");
    w.scan().await;
    assert_eq!(w.one().await.status, "superseded");
}

#[sqlx::test]
async fn zoho_wf06_budget_spent_reads_nothing(pool: PgPool) {
    let w = world(pool, "zw6f").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    // transient: an early attempt retries; the last attempt gives up
    let scan = |n| zoho::scan_pair(&w.pool, &w.pair, Ok(&w.c), 0, (n, 5));
    assert!(scan(1).await.is_err());
    assert_eq!(scan(5).await.unwrap(), Step::Done);
    assert!(fake::api_calls(&w.z).is_empty());
    assert!(w.props().await.is_empty());
}

#[sqlx::test]
async fn zoho_wf06_approved_writes_one_draft_po(pool: PgPool) {
    let w = world(pool, "zw6g").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.status(e).await.0, "succeeded");
    let posts = w.posts();
    assert_eq!(posts.len(), 1);
    assert!(
        posts[0]
            .query
            .contains("ignore_auto_number_generation=true")
    );
    let body: Value = serde_json::from_str(&posts[0].body).unwrap();
    assert_eq!(body["purchaseorder_number"], json!(w.correlation(e).await));
    assert_eq!(body["vendor_id"], json!(VENDOR));
    assert_eq!(body["location_id"], json!(LOC));
    assert_eq!(body["line_items"][0]["item_id"], json!(ITEM));
    assert_eq!(body["line_items"][0]["quantity"].to_string(), "45");
    assert_eq!(body["line_items"][0]["purchase_rate"].to_string(), "12.5");
    let p = w.one().await;
    assert_eq!(p.status, "done");
    let id = 4815000000044972u64 + 1;
    assert_eq!(
        p.result_rfq_ref,
        Some(format!("zoho_inventory:{}:purchaseorder:{id}", w.conn))
    );
    // a second delivery of the job does nothing
    assert_eq!(w.exec(e).await, Step::Done);
    assert_eq!(w.posts().len(), 1);
}

#[sqlx::test]
async fn zoho_wf06_changed_stock_cancels_before_any_write(pool: PgPool) {
    let w = world(pool, "zw6h").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.stock(ITEM, "3");
    w.exec(e).await;
    assert_eq!(
        w.status(e).await,
        ("cancelled".into(), Some("source_changed".into()))
    );
    assert!(w.posts().is_empty());
    assert_eq!(w.one().await.status, "superseded");
}

#[sqlx::test]
async fn zoho_wf06_timeout_reconciles_by_number_never_resends(pool: PgPool) {
    let w = world(pool, "zw6i").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.z.lock()
        .unwrap()
        .creates
        .push_back(Create::StoreThenHang(Duration::from_secs(2)));
    w.exec(e).await;
    assert_eq!(w.status(e).await.0, "awaiting_reconciliation");
    let r = zoho::reconcile(&w.pool, &w.job(w.ws, e), Ok(&w.c))
        .await
        .unwrap();
    assert_eq!(r, Step::Done);
    assert_eq!(w.status(e).await.0, "succeeded");
    assert_eq!(w.posts().len(), 1, "never sent twice");
    assert_eq!(w.one().await.status, "done");
}

#[sqlx::test]
async fn zoho_wf06_refused_create_fails_the_proposal(pool: PgPool) {
    let w = world(pool, "zw6j").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    w.z.lock().unwrap().creates.push_back(Create::Refuse(
        400,
        json!({"code": 1001, "message": "Vendor is inactive."}),
    ));
    w.exec(e).await;
    assert_eq!(
        w.status(e).await,
        ("failed".into(), Some("validation_rejected".into()))
    );
    assert_eq!(w.one().await.status, "failed");
}

#[sqlx::test]
async fn zoho_wf06_execution_of_another_workspace_is_refused(pool: PgPool) {
    let w = world(pool, "zw6k").await;
    w.item(ITEM, vec![rule(RULE, ITEM, json!({}))], json!("8"));
    w.scan().await;
    let e = w.approve(w.one().await.id).await;
    let other = world(w.pool.clone(), "zw6k2").await;
    let r = zoho::execute(&w.pool, &w.job(other.ws, e), Ok(&w.c))
        .await
        .unwrap();
    assert_eq!(r, Step::Done);
    assert_eq!(w.status(e).await.0, "queued");
    assert!(w.posts().is_empty());
}
