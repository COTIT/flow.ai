//! WF-04 engine tests (PLAN-WF02-07 §5.5) against the doc-copied fakes (Odoo R2-O5, NetSuite
//! R2-N5; the NetSuite shape is UNVERIFIED until L9).

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    Clients, Source, Target, execute,
    fake_odoo::{self, Move, Shared},
    repo,
};
use crate::{
    integrations::providers::SinkClient,
    workflows::{
        wf01_purchase::fake_netsuite::{self, Shared as Ns, ns_error},
        wf05_report::{LIMITS, Limits},
    },
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: repo::Pair,
    user: Uuid,
    od: Shared,
    ns: Ns,
    c: Clients,
}

async fn t(pool: PgPool) -> T {
    let (ws, pair_id, user): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('m@x.io', 'M', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w4', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              n AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'netsuite', 'n', '{}', u.id, 'active' FROM w, u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT s.workspace_id, 'wf04_stock', s.id, n.id,
                '{\"stock_freshness_minutes\":60,\"stock_threshold\":\"0\"}', u.id, 'active'
         FROM s, n, u RETURNING workspace_id, id, created_by",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (oc, od) = fake_odoo::start().await;
    let (SinkClient::NetSuite(nc), ns) = fake_netsuite::start().await else {
        unreachable!()
    };
    let t = T {
        pool,
        ws,
        pair,
        user,
        od,
        ns,
        c: Clients {
            source: Ok(Source::Odoo(oc)),
            target: Ok(Target::NetSuite(nc)),
        },
    };
    // product 9 (unit 1) ↔ item 20; unit 1 mapped; scope: Odoo location 8 ↔ NetSuite location 3
    t.map("product", "9", "20").await;
    t.map("uom", "1", "1").await;
    t.scope(&["8"], "3", true).await;
    {
        let mut d = t.od.lock().unwrap();
        d.products.insert(9, 1);
        d.locations.insert(8, "internal");
    }
    t
}

fn item(id: &str, locations: &[(&str, &str)]) -> Value {
    json!({
        "id": id, "itemId": format!("ITEM-{id}"), "quantityOnHand": 99,
        "locations": {"items": locations.iter().map(|(loc, q)| json!({
            "location": {"id": loc}, "locationId": loc.parse::<i64>().unwrap(),
            "quantityOnHand": serde_json::from_str::<Value>(q).unwrap(),
            "quantityAvailable": 1, "quantityCommitted": 0, "quantityOnOrder": 0,
        })).collect::<Vec<_>>()}
    })
}

#[derive(Debug, sqlx::FromRow)]
struct L {
    result: String,
    reasons: Vec<String>,
    odoo_qty: Option<String>,
    netsuite_qty: Option<String>,
    diff: Option<String>,
}

impl T {
    async fn map(&self, entity: &str, source: &str, target: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(self.ws)
        .bind(self.pair.id)
        .bind(entity)
        .bind(source)
        .bind(target)
        .bind(self.user)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn scope(&self, odoo: &[&str], ns: &str, expected: bool) -> Uuid {
        let ids: Vec<String> = odoo.iter().map(|s| s.to_string()).collect();
        sqlx::query_scalar(
            "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
                 netsuite_location_id, expected_equal, label) VALUES ($1, $2, $3, $4, $5, 'Main')
             RETURNING id",
        )
        .bind(self.ws)
        .bind(self.pair.id)
        .bind(&ids)
        .bind(ns)
        .bind(expected)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    fn quant(&self, id: i64, product: i64, location: i64, qty: &str) {
        self.od
            .lock()
            .unwrap()
            .quants
            .insert(id, (product, location, qty.into()));
    }

    fn ns_item(&self, v: Value) {
        self.ns.lock().unwrap().inventory_items.push(v);
    }

    async fn run(&self, attempt: i32) -> Result<(), String> {
        self.run_with(&LIMITS, attempt).await
    }

    async fn run_with(&self, lim: &Limits, attempt: i32) -> Result<(), String> {
        execute(&self.pool, self.ws, &self.pair, &self.c, lim, (attempt, 5))
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    async fn lines(&self) -> Vec<L> {
        sqlx::query_as(
            "SELECT l.result, l.reasons, l.odoo_qty::text, l.netsuite_qty::text, l.diff::text
             FROM stock_check_lines l JOIN stock_checks c ON c.id = l.check_id
             WHERE l.workspace_id = $1 ORDER BY c.created_at DESC, l.id",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn latest(&self) -> L {
        self.lines().await.into_iter().next().expect("a check line")
    }

    async fn cases(&self) -> Vec<(String, String, Value)> {
        sqlx::query_as(
            "SELECT reason, status, evidence FROM review_cases WHERE workspace_id = $1 ORDER BY created_at",
        )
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
async fn wf04_equal_on_hand_no_case(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12.0");
    t.ns_item(item("20", &[("3", "12.0")]));
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "equal");
    assert_eq!(l.diff.as_deref(), Some("0.0"));
    assert!(t.cases().await.is_empty());
    assert_eq!(t.check().await.0, "done");
}

#[sqlx::test]
async fn wf04_sum_over_mapped_locations_only(pool: PgPool) {
    let t = t(pool).await;
    t.od.lock().unwrap().locations.insert(9, "internal");
    t.quant(1, 9, 8, "5.5");
    t.quant(2, 9, 8, "6.5");
    // child location 9 is not in the scope: never read, never summed
    t.quant(3, 9, 9, "100");
    t.ns_item(item("20", &[("3", "12")]));
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.odoo_qty.as_deref(), Some("12.0"));
    assert_eq!(l.result, "equal");
}

#[sqlx::test]
async fn wf04_non_internal_location_excluded(pool: PgPool) {
    let t = t(pool).await;
    t.scope(&["8", "11"], "4", true).await;
    t.od.lock().unwrap().locations.insert(11, "view");
    t.quant(1, 9, 8, "3");
    t.quant(2, 9, 11, "40");
    t.ns_item(item("20", &[("3", "3"), ("4", "3")]));
    t.run(1).await.unwrap();
    let lines = t.lines().await;
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| l.result == "equal"), "{lines:?}");
}

#[sqlx::test]
async fn wf04_discrepancy_opens_case_with_evidence(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.od.lock().unwrap().moves = (0..25)
        .map(|i| Move {
            id: 500 + i,
            product: 9,
            from: 8,
            to: 2,
            qty: "1.0",
            date: if i < 10 {
                "2026-11-20 10:00:00"
            } else {
                "2026-11-21 10:00:00"
            },
        })
        .collect();
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "discrepancy");
    assert_eq!(l.diff.as_deref(), Some("3"));
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    let (reason, status, ev) = &cases[0];
    assert_eq!(
        (reason.as_str(), status.as_str()),
        ("stock_discrepancy", "open")
    );
    assert_eq!(ev["summary"], "On hand: Odoo 12, NetSuite 9.");
    // quant + NetSuite location + product unit + last 20 done move lines
    let ids: Vec<Uuid> = serde_json::from_value(ev["record_ids"].clone()).unwrap();
    let kinds: Vec<(String, i64)> = sqlx::query_as(
        "SELECT kind, count(*) FROM ext_records WHERE id = ANY($1) GROUP BY kind ORDER BY kind",
    )
    .bind(&ids)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        kinds,
        vec![
            ("inventory_location".into(), 1),
            ("product_policy".into(), 1),
            ("stock_move_line".into(), 20),
            ("stock_quant".into(), 1),
        ]
    );
}

#[sqlx::test]
async fn wf04_stale_side_not_compared(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    // the NetSuite read landed two hours ago (window 60 min)
    sqlx::query(
        "CREATE FUNCTION wf04_backdate() RETURNS trigger AS $$
         BEGIN IF NEW.kind = 'inventory_location' THEN NEW.fetched_at := now() - interval '2 hours';
         END IF; RETURN NEW; END $$ LANGUAGE plpgsql",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER backdate BEFORE INSERT ON ext_records FOR EACH ROW EXECUTE FUNCTION wf04_backdate()",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    t.run(1).await.unwrap();
    assert_eq!(t.latest().await.result, "stale");
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf04_unmapped_unit_not_compared(pool: PgPool) {
    let t = t(pool).await;
    t.od.lock().unwrap().products.insert(9, 7);
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    assert_eq!(t.latest().await.result, "unit_unmapped");
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf04_available_never_compared_by_default(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    // on hand equal; available differs (1): only on_hand is compared (D-41)
    t.ns_item(item("20", &[("3", "12")]));
    t.run(1).await.unwrap();
    assert_eq!(t.latest().await.result, "equal");
    let defs: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT definition FROM stock_checks WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_all(&t.pool)
            .await
            .unwrap();
    assert_eq!(defs, vec!["on_hand".to_string()]);
    let fields =
        t.od.lock()
            .unwrap()
            .bodies
            .iter()
            .find(|(p, _)| p == "stock.quant/search_read")
            .map(|(_, b)| b["fields"].clone())
            .unwrap();
    assert!(!fields.to_string().contains("available"));
}

#[sqlx::test]
async fn wf04_not_expected_equal_listed_only(pool: PgPool) {
    let t = t(pool).await;
    sqlx::query("UPDATE stock_location_scopes SET expected_equal = false WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "not_expected_equal");
    assert_eq!(l.netsuite_qty.as_deref(), Some("9"));
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf04_no_adjustment_calls(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    let seen = t.ns.lock().unwrap().seen.clone();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|s| s.method == "GET"), "{seen:?}");
    assert!(seen.iter().all(|s| !s.uri.contains("inventoryAdjustment")));
    assert!(
        seen[0]
            .uri
            .ends_with("/inventoryItem/20?expandSubResources=true")
    );
    let calls = t.od.lock().unwrap().calls.clone();
    assert!(
        calls.iter().all(|c| c.ends_with("/search_read")),
        "{calls:?}"
    );
}

#[sqlx::test]
async fn wf04_duplicate_run_one_open_case(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    t.run(1).await.unwrap();
    assert_eq!(t.lines().await.len(), 2, "two checks");
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].1, "open");
}

#[sqlx::test]
async fn wf04_threshold_math_in_sql(pool: PgPool) {
    let t = t(pool).await;
    sqlx::query(
        "UPDATE integration_pairs SET config = config || '{\"stock_threshold\":\"1\"}' WHERE id = $1",
    )
    .bind(t.pair.id)
    .execute(&t.pool)
    .await
    .unwrap();
    t.quant(1, 9, 8, "10");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    assert_eq!(t.latest().await.result, "within_threshold");
    // 0.1 + 0.2 must equal 0.3 exactly (numeric, never float)
    t.od.lock().unwrap().quants.clear();
    t.quant(2, 9, 8, "0.1");
    t.quant(3, 9, 8, "0.2");
    t.ns.lock().unwrap().inventory_items = vec![item("20", &[("3", "0.3")])];
    t.run(1).await.unwrap();
    assert_eq!(t.latest().await.result, "equal");
}

#[sqlx::test]
async fn wf04_later_equal_resolves_case(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    t.ns.lock().unwrap().inventory_items = vec![item("20", &[("3", "12")])];
    t.run(1).await.unwrap();
    assert_eq!(t.cases().await[0].1, "resolved_verified");
    let d: String = sqlx::query_scalar(
        "SELECT decision FROM review_case_decisions WHERE workspace_id = $1 AND actor_kind = 'system'",
    )
    .bind(t.ws)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(d, "resolve_verified");
}

#[sqlx::test]
async fn wf04_mapping_removed_supersedes_case(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "9")]));
    t.run(1).await.unwrap();
    // Q3: the mapping can go; its lines cascade, the case stays and is superseded next check
    sqlx::query("DELETE FROM integration_mappings WHERE workspace_id = $1 AND entity = 'product'")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    t.run(1).await.unwrap();
    assert_eq!(t.cases().await[0].1, "superseded");
}

#[sqlx::test]
async fn wf04_netsuite_404_item_unverifiable(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "discrepancy");
    assert_eq!(l.reasons, vec!["item_not_found".to_string()]);
    assert_eq!(l.netsuite_qty, None);
    let cases = t.cases().await;
    assert_eq!(
        cases[0].2["summary"],
        "The mapped NetSuite item was not found."
    );
}

#[sqlx::test]
async fn wf04_429_backoff(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.ns_item(item("20", &[("3", "12")]));
    t.ns.lock().unwrap().read_errors.push_back((
        429,
        ns_error(
            429,
            "REQUEST_LIMIT_EXCEEDED",
            "Too many concurrent requests.",
        ),
    ));
    assert!(t.run(1).await.is_err(), "transient: the rail retries");
    assert_eq!(t.check().await.0, "running", "the retry picks the check up");
    t.run(2).await.unwrap();
    assert_eq!(t.latest().await.result, "equal");
    let checks: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_checks WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(checks, 1);
    // last attempt: the check fails with its class
    t.ns.lock().unwrap().read_errors.push_back((
        429,
        ns_error(
            429,
            "REQUEST_LIMIT_EXCEEDED",
            "Too many concurrent requests.",
        ),
    ));
    t.run(5).await.unwrap();
    assert_eq!(
        t.check().await,
        ("failed".to_string(), Some("transient".to_string()))
    );
}

#[sqlx::test]
async fn wf04_permission_denied_403(pool: PgPool) {
    let t = t(pool).await;
    t.quant(1, 9, 8, "12");
    t.od.lock().unwrap().errors.push_back((
        "stock.quant/search_read".into(),
        403,
        json!({"name": "odoo.exceptions.AccessError", "message": "You are not allowed to access 'Quants'."}),
    ));
    t.run(1).await.unwrap();
    assert_eq!(
        t.check().await,
        ("failed".to_string(), Some("permission".to_string()))
    );
    assert!(t.lines().await.is_empty());
    assert!(t.cases().await.is_empty());
}

#[sqlx::test]
async fn wf04_odoo_paging_quants(pool: PgPool) {
    let t = t(pool).await;
    for i in 0..1200 {
        t.quant(10_000 + i, 9, 8, "0.5");
    }
    t.ns_item(item("20", &[("3", "600")]));
    t.run_with(
        &Limits {
            page: 100,
            ceiling: 100_000,
        },
        1,
    )
    .await
    .unwrap();
    let l = t.latest().await;
    assert_eq!(l.odoo_qty.as_deref(), Some("600.0"));
    assert_eq!(l.result, "equal");
    let pages =
        t.od.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| *c == "stock.quant/search_read")
            .count();
    assert_eq!(pages, 13);
}

#[sqlx::test]
async fn wf04_fan_out_active_pairs_only(pool: PgPool) {
    let t = t(pool).await;
    assert_eq!(super::fan_out(&t.pool).await.unwrap(), 1);
    let (dedupe, conc): (String, String) = sqlx::query_as(
        "SELECT dedupe_key, concurrency_key FROM jobs WHERE kind = 'wf04_stock_check'",
    )
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(dedupe, format!("wf04_stock_check:{}", t.pair.id));
    assert_eq!(conc, format!("netsuite:{}", t.pair.target_connection_id));
    sqlx::query(
        "UPDATE integration_pairs SET status = 'paused', paused_reason = 'manual' WHERE id = $1",
    )
    .bind(t.pair.id)
    .execute(&t.pool)
    .await
    .unwrap();
    assert_eq!(super::fan_out(&t.pool).await.unwrap(), 0);
}

impl T {
    /// One Office product with 12.5 on hand in one warehouse of this workspace: (product, warehouse).
    async fn office_stock(&self) -> (Uuid, Uuid) {
        sqlx::query_as(
            "WITH c AS (INSERT INTO currencies (workspace_id, name, asset_type)
                        VALUES ($1, 'Euro', 'EUR') RETURNING id),
                  p AS (INSERT INTO products (workspace_id, product_number, product_appendix,
                            product_nr_formatted, name, currency_id)
                        SELECT $1, 1, '{}', '1', 'Wax', c.id FROM c RETURNING id),
                  w AS (INSERT INTO warehouses (workspace_id, name, slug)
                        VALUES ($1, 'Shop', 'shop') RETURNING id),
                  s AS (INSERT INTO stocks (workspace_id, product_id, warehouse_id, stock_lvl)
                        SELECT $1, p.id, w.id, 12.5 FROM p, w)
             SELECT p.id, w.id FROM p, w",
        )
        .bind(self.ws)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    fn office(&self) -> crate::integrations::providers::office::Client {
        crate::integrations::providers::office::Client::new(self.pool.clone(), self.ws)
    }
}

// N3 (contracts §15.8): Sayla Office as the target; its on-hand is summed in SQL.
#[sqlx::test]
async fn wf04_odoo_against_sayla_office(pool: PgPool) {
    let mut t = t(pool).await;
    let (product, warehouse) = t.office_stock().await;
    sqlx::query("DELETE FROM stock_location_scopes WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE integration_mappings SET target_id = $2 WHERE workspace_id = $1 AND entity = 'product'")
        .bind(t.ws)
        .bind(product.to_string())
        .execute(&t.pool)
        .await
        .unwrap();
    t.scope(&["8"], &warehouse.to_string(), true).await;
    t.c.target = Ok(Target::Office(t.office()));
    t.quant(1, 9, 8, "12.5");
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.netsuite_qty.as_deref()),
        ("equal", Some("12.50"))
    );

    t.quant(1, 9, 8, "10");
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(l.result, "discrepancy");
    assert_eq!(l.diff.as_deref(), Some("-2.50"));
}

// N3: Sayla Office as the source; units are the base unit (`base` must be mapped).
#[sqlx::test]
async fn wf04_sayla_office_against_netsuite(pool: PgPool) {
    let mut t = t(pool).await;
    let (product, warehouse) = t.office_stock().await;
    sqlx::query("DELETE FROM stock_location_scopes WHERE workspace_id = $1")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE integration_mappings SET source_id = $2 WHERE workspace_id = $1 AND entity = 'product'")
        .bind(t.ws)
        .bind(product.to_string())
        .execute(&t.pool)
        .await
        .unwrap();
    t.scope(&[&warehouse.to_string()], "3", true).await;
    t.c.source = Ok(Source::Office(t.office()));
    t.ns_item(item("20", &[("3", "12.5")]));
    t.run(1).await.unwrap();
    assert_eq!(
        t.latest().await.result,
        "unit_unmapped",
        "base unit not mapped yet"
    );

    t.map("uom", "base", "1").await;
    t.run(1).await.unwrap();
    let l = t.latest().await;
    assert_eq!(
        (l.result.as_str(), l.odoo_qty.as_deref()),
        ("equal", Some("12.50"))
    );
}
