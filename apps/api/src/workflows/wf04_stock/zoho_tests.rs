//! WF-04 with Zoho Inventory as the compared side (PLAN-ZOHO §14.1, contracts §12.10) against the
//! doc-copied fakes: Odoo quants vs `GET /itemdetails` `locations[]`. Read only.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Clients, Source, Target, execute, fake_odoo, repo};
use crate::{
    integrations::providers::zoho::{self, fake},
    workflows::wf05_report::LIMITS,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: repo::Pair,
    user: Uuid,
    od: fake_odoo::Shared,
    z: fake::Shared,
    c: Clients,
}

async fn t(pool: PgPool, budget: i64) -> T {
    let (ws, pair_id, user): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('z@x.io', 'Z', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'wz4', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              z AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{}', u.id, 'active' FROM w, u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT s.workspace_id, 'wf04_stock', s.id, z.id,
                '{\"stock_freshness_minutes\":60,\"stock_threshold\":\"0\"}', u.id, 'active'
         FROM s, z, u RETURNING workspace_id, id, created_by",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (oc, od) = fake_odoo::start().await;
    let (base, z) = fake::start().await;
    let t = T {
        pool,
        ws,
        pair,
        user,
        od,
        z,
        c: Clients {
            source: Ok(Source::Odoo(oc)),
            target: Ok(Target::Zoho(fake::client(&base), budget)),
        },
    };
    // product 9 (unit 1) ↔ Zoho item 4815000000044208; scope: Odoo 8 ↔ Zoho location 460000000038080
    t.map("product", "9", ITEM).await;
    t.map("uom", "1", "qty").await;
    t.scope(&["8"], LOC, true).await;
    {
        let mut d = t.od.lock().unwrap();
        d.products.insert(9, 1);
        d.locations.insert(8, "internal");
    }
    t
}

const ITEM: &str = "4815000000044208";
const LOC: &str = "460000000038080";

/// ZI/items "Bulk fetch item details" example row with its `locations[]` stock replaced.
fn item(id: &str, locations: &[(&str, Value)]) -> Value {
    json!({"item_id": id.parse::<u64>().unwrap(), "name": "Bags-small", "unit": "qty",
        "status": "active", "reorder_level": 5,
        "locations": locations.iter().map(|(loc, on_hand)| json!({
            "location_id": loc, "location_name": "", "status": "active", "is_primary": false,
            "location_stock_on_hand": on_hand, "location_available_stock": "",
            "location_actual_available_stock": "",
        })).collect::<Vec<_>>()})
}

#[derive(Debug, sqlx::FromRow)]
struct L {
    result: String,
    reasons: Vec<String>,
    odoo_qty: Option<String>,
    netsuite_qty: Option<String>,
}

impl T {
    async fn map(&self, entity: &str, source: &str, target: &str) {
        sqlx::query(
            "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(self.ws)
        .bind(self.pair.id)
        .bind(entity)
        .bind(source)
        .bind(target)
        .bind(self.user)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn scope(&self, odoo: &[&str], loc: &str, expected: bool) {
        let ids: Vec<String> = odoo.iter().map(|s| s.to_string()).collect();
        sqlx::query(
            "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
                 netsuite_location_id, expected_equal, label) VALUES ($1, $2, $3, $4, $5, 'Main')",
        )
        .bind(self.ws)
        .bind(self.pair.id)
        .bind(&ids)
        .bind(loc)
        .bind(expected)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    fn quant(&self, id: i64, product: i64, location: i64, qty: &str) {
        self.od
            .lock()
            .unwrap()
            .quants
            .insert(id, (product, location, qty.into()));
    }

    fn zoho_item(&self, v: Value) {
        let id = zoho::num::id(&v["item_id"]).unwrap();
        self.z.lock().unwrap().item_details.insert(id, v);
    }

    async fn run(&self) {
        execute(&self.pool, self.ws, &self.pair, &self.c, &LIMITS, (1, 5))
            .await
            .unwrap();
    }

    async fn latest(&self) -> L {
        sqlx::query_as(
            "SELECT l.result, l.reasons, l.odoo_qty::text, l.netsuite_qty::text
             FROM stock_check_lines l JOIN stock_checks c ON c.id = l.check_id
             WHERE l.workspace_id = $1 ORDER BY c.created_at DESC, l.id LIMIT 1",
        )
        .bind(self.ws)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn cases(&self) -> Vec<(String, Value)> {
        sqlx::query_as("SELECT status, evidence FROM review_cases WHERE workspace_id = $1")
            .bind(self.ws)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn check(&self) -> (String, Option<String>) {
        sqlx::query_as(
            "SELECT status, error_class FROM stock_checks WHERE workspace_id = $1
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(self.ws)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn zoho_wf04_equal_from_itemdetails_locations(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "12.5");
    t.zoho_item(item(
        ITEM,
        &[(LOC, json!("12.5")), ("460000000099999", json!("3"))],
    ));
    t.run().await;
    let l = t.latest().await;
    assert_eq!(l.result, "equal", "{l:?}");
    assert_eq!(l.netsuite_qty.as_deref(), Some("12.5"));
    let calls = fake::api_calls(&t.z);
    assert_eq!(calls.len(), 1, "one batched read: {calls:?}");
    assert_eq!(calls[0].method, "GET");
    assert_eq!(calls[0].path, "/inventory/v1/itemdetails");
    assert!(
        calls[0].query.contains(&format!("item_ids={ITEM}")),
        "{}",
        calls[0].query
    );
    assert_eq!(t.check().await.0, "done");
}

#[sqlx::test]
async fn zoho_wf04_number_stock_parsed_exact_and_differs(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "12");
    // the doc types it string; a JSON number is read exactly too (Z-L4)
    t.zoho_item(item(ITEM, &[(LOC, serde_json::from_str("9.10").unwrap())]));
    t.run().await;
    let l = t.latest().await;
    assert_eq!(l.result, "discrepancy");
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].1["summary"], "On hand: Odoo 12, Zoho 9.1.");
}

#[sqlx::test]
async fn zoho_wf04_empty_stock_string_is_unknown_never_zero(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "0");
    t.zoho_item(item(ITEM, &[(LOC, json!(""))]));
    t.run().await;
    let l = t.latest().await;
    assert_eq!(l.result, "qty_unknown", "never read as 0: {l:?}");
    assert_eq!(l.netsuite_qty, None);
    assert_eq!(l.odoo_qty.as_deref(), Some("0"));
    assert!(t.cases().await.is_empty(), "unknown opens no case");
}

#[sqlx::test]
async fn zoho_wf04_location_row_missing_is_unknown(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "4");
    t.zoho_item(item(ITEM, &[("460000000099999", json!("4"))]));
    t.run().await;
    assert_eq!(t.latest().await.result, "qty_unknown");
}

#[sqlx::test]
async fn zoho_wf04_item_missing_is_item_not_found(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "4");
    t.run().await;
    let l = t.latest().await;
    assert_eq!(l.result, "discrepancy");
    assert_eq!(l.reasons, vec!["item_not_found".to_string()]);
    assert_eq!(
        t.cases().await[0].1["summary"],
        "The mapped Zoho item was not found."
    );
}

#[sqlx::test]
async fn zoho_wf04_item_ids_batched(pool: PgPool) {
    let t = t(pool, 500).await;
    let n = super::read::ZOHO_ITEMDETAILS_BATCH + 1;
    for i in 0..n {
        let (p, z) = (100 + i, format!("48150000000{:05}", i));
        t.map("product", &p.to_string(), &z).await;
        t.zoho_item(item(&z, &[(LOC, json!("1"))]));
    }
    t.run().await;
    let calls = fake::api_calls(&t.z);
    assert_eq!(calls.len(), 2, "{} items in 2 calls", n);
    assert!(calls.iter().all(|c| c.path == "/inventory/v1/itemdetails"));
}

#[sqlx::test]
async fn zoho_wf04_budget_spent_fails_without_a_call(pool: PgPool) {
    let t = t(pool, 0).await;
    t.quant(1, 9, 8, "4");
    t.zoho_item(item(ITEM, &[(LOC, json!("4"))]));
    // transient: an early attempt retries; the last attempt fails the check
    assert!(
        execute(&t.pool, t.ws, &t.pair, &t.c, &LIMITS, (1, 5))
            .await
            .is_err()
    );
    execute(&t.pool, t.ws, &t.pair, &t.c, &LIMITS, (5, 5))
        .await
        .unwrap();
    assert_eq!(t.check().await.0, "failed");
    assert!(fake::api_calls(&t.z).is_empty());
}

#[sqlx::test]
async fn zoho_wf04_never_writes(pool: PgPool) {
    let t = t(pool, 500).await;
    t.quant(1, 9, 8, "4");
    t.zoho_item(item(ITEM, &[(LOC, json!("5"))]));
    t.run().await;
    assert!(fake::api_calls(&t.z).iter().all(|c| c.method == "GET"));
}
