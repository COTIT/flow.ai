//! WF-04 with Zoho Inventory as target (contracts §12.11) against the doc-copied fakes: Odoo
//! quants (R2-O5) and Zoho `GET /itemdetails` (ZI/items "Bulk fetch item details" example shape).

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Clients, execute, fake_odoo, repo};
use crate::{
    integrations::{
        providers::{SinkClient, zoho::fake},
        snapshot::{self, End},
    },
    workflows::wf05_report::LIMITS,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: repo::Pair,
    od: fake_odoo::Shared,
    z: fake::Shared,
    c: Clients,
}

const ITEM: &str = "4815000000044208";
const LOC: &str = "460000000038080";

async fn t(pool: PgPool) -> T {
    let (ws, pair_id, user): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('k@x.io', 'K', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'wz4', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              z AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{\"daily_call_budget\": 500}', u.id, 'active'
                    FROM w, u RETURNING id)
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
    for (entity, s, tgt) in [("product", "9", ITEM), ("uom", "1", "1")] {
        sqlx::query(
            "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(ws)
        .bind(pair_id)
        .bind(entity)
        .bind(s)
        .bind(tgt)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
             netsuite_location_id, expected_equal, label) VALUES ($1, $2, '{8}', $3, true, 'Main')",
    )
    .bind(ws)
    .bind(pair_id)
    .bind(LOC)
    .execute(&pool)
    .await
    .unwrap();
    {
        let mut d = od.lock().unwrap();
        d.products.insert(9, 1);
        d.locations.insert(8, "internal");
    }
    T {
        pool,
        ws,
        pair,
        od,
        c: Clients {
            odoo: Ok(oc),
            target: Ok(SinkClient::Zoho(fake::client(&base))),
        },
        z,
    }
}

/// ZI/items "Bulk fetch item details" example item; per-location stock typed string.
fn details(on_hand: Value) -> Value {
    json!({"code": 0, "message": "success", "items": [{"item_id": 4815000000044208u64,
        "name": "Bags-small", "unit": "qty", "status": "active", "reorder_level": 5,
        "locations": [{"location_id": LOC, "location_name": "", "status": "active",
            "is_primary": false, "location_stock_on_hand": on_hand,
            "location_available_stock": "", "location_actual_available_stock": ""}]}]})
}

impl T {
    fn quant(&self, qty: &str) {
        self.od.lock().unwrap().quants.insert(1, (9, 8, qty.into()));
    }

    fn zoho(&self, body: Value) {
        self.z
            .lock()
            .unwrap()
            .records
            .insert("itemdetails".into(), body);
    }

    async fn run(&self, attempt: i32) {
        execute(
            &self.pool,
            self.ws,
            &self.pair,
            &self.c,
            &LIMITS,
            (attempt, 5),
        )
        .await
        .unwrap();
    }

    async fn latest(&self) -> (String, Option<String>, Option<String>) {
        sqlx::query_as(
            "SELECT l.result, l.odoo_qty::text, l.netsuite_qty::text FROM stock_check_lines l
             JOIN stock_checks c ON c.id = l.check_id
             WHERE l.workspace_id = $1 ORDER BY c.created_at DESC, l.id LIMIT 1",
        )
        .bind(self.ws)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn wf04_zoho_equal_on_hand_no_case(pool: PgPool) {
    let t = t(pool).await;
    t.quant("12.0");
    t.zoho(details(json!("12")));
    t.run(1).await;
    let (result, odoo, target) = t.latest().await;
    assert_eq!(result, "equal");
    assert_eq!(
        (odoo.as_deref(), target.as_deref()),
        (Some("12.0"), Some("12"))
    );
    let calls = fake::api_calls(&t.z);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].path, "/inventory/v1/itemdetails");
    assert!(calls[0].query.contains(&format!("item_ids={ITEM}")));
    assert!(calls.iter().all(|s| s.method == "GET"), "reads only");
}

#[sqlx::test]
async fn wf04_zoho_difference_opens_case_exact_decimals(pool: PgPool) {
    let t = t(pool).await;
    t.quant("12.5");
    t.zoho(details(json!("10.25")));
    t.run(1).await;
    let (result, _, target) = t.latest().await;
    assert_ne!(result, "equal");
    assert_eq!(target.as_deref(), Some("10.25"));
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_cases WHERE workspace_id = $1 AND workflow_key = 'wf04_stock'
           AND status = 'open'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}

#[sqlx::test]
async fn wf04_zoho_empty_stock_string_is_unknown_not_zero(pool: PgPool) {
    let t = t(pool).await;
    t.quant("0");
    t.zoho(details(json!("")));
    t.run(1).await;
    let (result, _, target) = t.latest().await;
    assert_eq!(target, None, "\"\" is unknown");
    assert_ne!(result, "equal", "unknown never compares equal to 0");
}

#[sqlx::test]
async fn wf04_zoho_budget_used_fails_without_calls(pool: PgPool) {
    let t = t(pool).await;
    t.quant("1");
    t.zoho(details(json!("1")));
    let used = snapshot::start_run(&t.pool, t.ws, t.pair.target_connection_id, "wf02_match")
        .await
        .unwrap();
    snapshot::finish(&t.pool, t.ws, used, 450, 0, End::Succeeded)
        .await
        .unwrap();
    t.run(5).await;
    assert!(fake::api_calls(&t.z).is_empty());
    let status: String = sqlx::query_scalar(
        "SELECT status FROM stock_checks WHERE workspace_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(status, "failed");
}
