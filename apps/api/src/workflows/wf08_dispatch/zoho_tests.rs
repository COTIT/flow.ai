//! WF-08 on Zoho Inventory (PLAN-ZOHO §14.4a, contracts §12.14) against the doc-copied fake:
//! the order and its stock are read and the options planned in SQL; a write option is refused
//! (`gate_not_passed`) until live gate Z-L27 proves the picklist write. Nothing is written.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Erp, check, repo, submit, tests::d};
use crate::{
    error::AppError,
    integrations::providers::zoho::{self as zi, fake},
    workflows::wf05_report::LIMITS,
};

const SO: &str = "4815000000044895";
const LOC: &str = "460000000038080";
const LOC2: &str = "460000000038081";

struct Z {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    pair: repo::Pair,
    z: fake::Shared,
    c: zi::Client,
}

async fn z(pool: PgPool) -> Z {
    let (ws, user, pair_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('req@x.io', 'R', 'X', 'h') RETURNING id),
              a AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('apr@x.io', 'A', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w8z', id FROM a RETURNING id),
              m AS (INSERT INTO workspace_members (workspace_id, user_id)
                    SELECT w.id, x.id FROM w, (SELECT id FROM u UNION ALL SELECT id FROM a) x),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              p AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                        target_connection_id, config, created_by, status)
                    SELECT s.workspace_id, 'wf08_dispatch', s.id, s.id, '{}', u.id, 'active'
                    FROM s, u RETURNING workspace_id, id)
         SELECT p.workspace_id, u.id, p.id FROM p, u",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (base, z) = fake::start().await;
    Z {
        pool,
        ws,
        user,
        pair,
        z,
        c: fake::client(&base),
    }
}

/// ZI/salesorders GET-one line (`quantity`, `quantity_packed`; YML/salesorders fields).
fn line(no: u64, item: &str, qty: &str, packed: &str, loc: &str) -> Value {
    json!({"line_item_id": 4815000000044900u64 + no, "item_id": item, "name": format!("Item {}", &item[item.len() - 2..]),
           "unit": "pcs", "quantity": serde_json::from_str::<Value>(qty).unwrap(),
           "quantity_packed": serde_json::from_str::<Value>(packed).unwrap(),
           "quantity_shipped": 0, "location_id": loc})
}

impl Z {
    /// SO `number` with `lines`, status `status`; `stock` = (item, location, available).
    fn order(&self, number: &str, status: &str, lines: Vec<Value>, stock: &[(&str, &str, &str)]) {
        let mut s = self.z.lock().unwrap();
        s.lists.insert(
            "salesorders".into(),
            vec![
                json!({"salesorder_id": "4815000000044801", "salesorder_number": "SO-00001", "status": "confirmed"}),
                json!({"salesorder_id": SO, "salesorder_number": number, "status": status}),
            ],
        );
        let so = json!({"salesorder_id": SO, "salesorder_number": number, "status": status,
                        "shipment_date": "2026-12-03", "location_id": LOC, "line_items": lines});
        s.records
            .insert(format!("salesorders/{SO}"), fake::one("salesorder", so));
        for (item, loc, avail) in stock {
            let row = s
                .item_details
                .entry((*item).to_owned())
                .or_insert_with(|| json!({"item_id": item, "name": "x", "locations": []}));
            row["locations"].as_array_mut().unwrap().push(json!({
                "location_id": loc, "location_stock_on_hand": avail,
                "location_available_stock": avail, "location_actual_available_stock": avail}));
        }
    }

    async fn check(&self, number: &str) -> Result<Uuid, AppError> {
        check(
            &self.pool,
            self.ws,
            &self.pair,
            Erp::Zoho(&self.c, 500),
            number,
            self.user,
            &LIMITS,
        )
        .await
    }

    async fn submit(&self, id: Uuid, option: &str) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await.unwrap();
        submit(&mut tx, self.ws, id, option, self.user).await?;
        tx.commit().await.unwrap();
        Ok(())
    }
}

fn code(e: AppError) -> (&'static str, String) {
    match e {
        AppError::Reason { code, message, .. } => (code, message),
        other => panic!("unexpected {other:?}"),
    }
}

#[sqlx::test]
async fn zoho_wf08_check_splits_what_the_location_has(pool: PgPool) {
    let t = z(pool).await;
    // 10 ordered, 2 packed → 8 open; 5 available at the line's location
    t.order(
        "SO-00095",
        "confirmed",
        vec![line(1, "4815000000044208", "10", "2", LOC)],
        &[("4815000000044208", LOC, "5")],
    );
    let id = t.check("SO-00095").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(
        p.order_ref,
        format!(
            "zoho_inventory:{}:salesorder:{SO}",
            t.pair.source_connection_id
        )
    );
    assert_eq!(p.order_name, "SO-00095");
    assert!(p.blocked_reasons.is_empty());
    assert_eq!(p.options, ["split", "wait"]);
    assert_eq!(
        (p.open_qty, p.ship_now_qty, p.backorder_qty),
        (d("8"), d("5"), d("3"))
    );
    let l = repo::lines(&t.pool, t.ws, id).await.unwrap();
    assert_eq!(l[0].product_label, "Item 08");
    let calls = fake::api_calls(&t.z);
    assert!(calls.iter().all(|s| s.method == "GET"));
    let paths: Vec<&str> = calls.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/inventory/v1/salesorders",
            &format!("/inventory/v1/salesorders/{SO}"),
            "/inventory/v1/itemdetails",
        ]
    );
}

#[sqlx::test]
async fn zoho_wf08_two_lines_of_one_item_share_the_stock(pool: PgPool) {
    let t = z(pool).await;
    t.order(
        "SO-00096",
        "confirmed",
        vec![
            line(1, "4815000000044208", "4", "0", LOC),
            line(2, "4815000000044208", "4", "0", LOC),
        ],
        &[("4815000000044208", LOC, "6")],
    );
    let id = t.check("SO-00096").await.unwrap();
    let l = repo::lines(&t.pool, t.ws, id).await.unwrap();
    let now: Vec<_> = l.iter().map(|x| x.ship_now_qty).collect();
    assert_eq!(now, [d("4"), d("2")], "stock counted once");
}

#[sqlx::test]
async fn zoho_wf08_unknown_stock_ships_nothing_now(pool: PgPool) {
    let t = z(pool).await;
    t.order(
        "SO-00097",
        "confirmed",
        vec![line(1, "4815000000044208", "3", "0", LOC)],
        &[("4815000000044208", LOC, "")],
    );
    let id = t.check("SO-00097").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(p.ship_now_qty, d("0"));
    assert_eq!(p.options, ["wait"]);
}

#[sqlx::test]
async fn zoho_wf08_draft_or_two_locations_is_blocked(pool: PgPool) {
    let t = z(pool).await;
    t.order(
        "SO-00098",
        "Draft",
        vec![
            line(1, "4815000000044208", "1", "0", LOC),
            line(2, "4815000000044209", "1", "0", LOC2),
        ],
        &[],
    );
    let id = t.check("SO-00098").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(p.blocked_reasons, ["order_not_confirmed", "multi_location"]);
    assert!(p.options.is_empty());
}

#[sqlx::test]
async fn zoho_wf08_write_option_refused_until_gate_wait_works(pool: PgPool) {
    let t = z(pool).await;
    t.order(
        "SO-00095",
        "confirmed",
        vec![line(1, "4815000000044208", "10", "0", LOC)],
        &[("4815000000044208", LOC, "5")],
    );
    let id = t.check("SO-00095").await.unwrap();
    let (c, m) = code(t.submit(id, "split").await.unwrap_err());
    assert_eq!(c, "gate_not_passed");
    assert_eq!(m, "Preparing Zoho Inventory orders is not verified yet.");
    t.submit(id, "wait").await.unwrap();
    let p = repo::get(&t.pool, t.ws, id).await.unwrap().unwrap();
    assert_eq!(p.status, "waiting");
    assert!(fake::api_calls(&t.z).iter().all(|s| s.method == "GET"));
}

#[sqlx::test]
async fn zoho_wf08_unknown_order_says_zoho(pool: PgPool) {
    let t = z(pool).await;
    t.order("SO-00095", "confirmed", vec![], &[]);
    let (c, m) = code(t.check("SO-12345").await.unwrap_err());
    assert_eq!(c, "order_not_found");
    assert_eq!(m, "No sales order with that number in Zoho Inventory.");
}

#[sqlx::test]
async fn zoho_wf08_budget_spent_reads_nothing(pool: PgPool) {
    let t = z(pool).await;
    t.order("SO-00095", "confirmed", vec![], &[]);
    let r = check(
        &t.pool,
        t.ws,
        &t.pair,
        Erp::Zoho(&t.c, 0),
        "SO-00095",
        t.user,
        &LIMITS,
    )
    .await;
    let (c, m) = code(r.unwrap_err());
    assert_eq!(c, "erp_unreachable");
    assert!(m.starts_with("Zoho Inventory could not answer: "), "{m}");
    assert!(fake::api_calls(&t.z).is_empty());
}
