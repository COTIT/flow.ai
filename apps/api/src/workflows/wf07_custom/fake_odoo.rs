//! Test-only Odoo on 127.0.0.1 for WF-07: confirmed `sale.order` polling by `write_date` and
//! outgoing `stock.picking` per sale order (R2-O6, R2-O1). Logs every call; never writes.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use serde_json::{Value, json};

use crate::{integrations::providers::odoo, outbound::Outbound};

/// One `sale.order` with its outgoing delivery states.
#[derive(Clone, Debug)]
pub struct Order {
    pub state: &'static str,
    pub write_date: String,
    pub amount: &'static str,
    pub deliveries: Vec<&'static str>,
}

#[derive(Default)]
pub struct Db {
    pub orders: BTreeMap<i64, Order>,
    /// `sale.order.line` per order: `(product, uom, product_uom_qty)`.
    pub so_lines: BTreeMap<i64, Vec<(i64, i64, &'static str)>>,
    /// product → default `uom_id`.
    pub units: BTreeMap<i64, i64>,
    /// `stock.location` id → `usage`.
    pub locations: BTreeMap<i64, &'static str>,
    /// `stock.quant`: `(product, location, quantity)`.
    pub quants: Vec<(i64, i64, &'static str)>,
    pub calls: Vec<String>,
    /// One-shot error replies: path, status, body.
    pub errors: VecDeque<(String, u16, Value)>,
}

pub type Shared = Arc<Mutex<Db>>;

fn ids(domain: &[Value], field: &str) -> Vec<i64> {
    domain
        .iter()
        .find(|d| d[0] == field && d[1] == "in")
        .and_then(|d| d[2].as_array())
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn eq(domain: &[Value], field: &str) -> i64 {
    domain
        .iter()
        .find(|d| d[0] == field && d[1] == "=")
        .and_then(|d| d[2].as_i64())
        .unwrap()
}

fn answer(db: &Db, path: &str, body: &Value) -> Value {
    let empty = Vec::new();
    let domain = body["domain"].as_array().unwrap_or(&empty);
    match path {
        "sale.order/search_read" => {
            let after = domain
                .iter()
                .find(|d| d[0] == "write_date" && d[1] == ">=")
                .and_then(|d| d[2].as_str())
                .unwrap_or("")
                .to_owned();
            let mut rows: Vec<(String, i64, &Order)> = db
                .orders
                .iter()
                .filter(|(_, o)| o.state == "sale" && o.write_date >= after)
                .map(|(id, o)| (o.write_date.clone(), *id, o))
                .collect();
            rows.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
            let limit = body["limit"].as_u64().unwrap_or(u64::MAX) as usize;
            json!(
                rows.into_iter()
                    .take(limit)
                    .map(|(w, id, o)| json!({
                        "id": id, "name": format!("S{id:05}"), "currency_id": [1, "EUR"],
                        "amount_untaxed": serde_json::from_str::<Value>(o.amount).unwrap(),
                        "date_order": w, "state": o.state, "write_date": w,
                    }))
                    .collect::<Vec<_>>()
            )
        }
        "stock.picking.type/search_read" => json!([{"id": 2}]),
        "sale.order.line/search_read" => {
            let so = eq(domain, "order_id");
            json!(db.so_lines.get(&so).map_or(vec![], |ls| ls
                .iter()
                .enumerate()
                .map(|(i, (p, u, q))| json!({"id": so * 10 + i as i64, "product_id": [p, "P"],
                    "product_uom_id": [u, "U"], "product_uom_qty": serde_json::from_str::<Value>(q).unwrap()}))
                .collect()))
        }
        "product.product/search_read" => json!(ids(domain, "id")
            .into_iter()
            .map(|id| json!({"id": id, "uom_id": [db.units.get(&id).copied().unwrap_or(1), "Units"]}))
            .collect::<Vec<_>>()),
        "stock.location/search_read" => json!(ids(domain, "id")
            .into_iter()
            .filter_map(|id| db.locations.get(&id).map(|u| json!({"id": id, "usage": u, "warehouse_id": [1, "WH"]})))
            .collect::<Vec<_>>()),
        "stock.quant/search_read" => {
            let (locs, prods) = (ids(domain, "location_id"), ids(domain, "product_id"));
            let offset = body["offset"].as_u64().unwrap_or(0) as usize;
            json!(db.quants
                .iter()
                .enumerate()
                .filter(|(_, (p, l, _))| locs.contains(l) && prods.contains(p))
                .skip(offset)
                .map(|(i, (p, l, q))| json!({"id": i + 1, "product_id": [p, "P"], "location_id": [l, "L"],
                    "quantity": serde_json::from_str::<Value>(q).unwrap(), "in_date": "2026-11-30 08:00:00"}))
                .collect::<Vec<_>>())
        }
        "stock.picking/search_read" => {
            let so = domain
                .iter()
                .find(|d| d[0] == "sale_id")
                .and_then(|d| d[2].as_i64())
                .unwrap();
            let offset = body["offset"].as_u64().unwrap_or(0) as usize;
            json!(db.orders.get(&so).map_or(vec![], |o| {
                o.deliveries
                    .iter()
                    .enumerate()
                    .skip(offset)
                    .map(|(i, s)| json!({"id": so * 100 + i as i64, "name": format!("WH/OUT/{i}"),
                        "sale_id": [so, "S"], "state": s, "write_date": "2026-11-30 10:00:00",
                        "date_done": if *s == "done" { json!("2026-11-30 10:00:00") } else { json!(false) }}))
                    .collect()
            }))
        }
        other => panic!("fake odoo wf07: unexpected call {other}"),
    }
}

async fn handle(
    State(db): State<Shared>,
    Path((model, method)): Path<(String, String)>,
    body: String,
) -> (StatusCode, String) {
    let body: Value = serde_json::from_str(&body).unwrap();
    let path = format!("{model}/{method}");
    let mut db = db.lock().unwrap();
    db.calls.push(path.clone());
    if db.errors.front().is_some_and(|(p, _, _)| *p == path) {
        let (_, status, reply) = db.errors.pop_front().unwrap();
        return (StatusCode::from_u16(status).unwrap(), reply.to_string());
    }
    (StatusCode::OK, answer(&db, &path, &body).to_string())
}

pub async fn start() -> (odoo::Client, Shared) {
    let db: Shared = Arc::default();
    let app = Router::new()
        .route("/json/2/{model}/{method}", post(handle))
        .with_state(db.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = odoo::Client::with_key(
        Outbound::new(&["127.0.0.1".to_owned()]).unwrap(),
        format!("http://{addr}"),
        None,
        "fake-key",
        Duration::from_secs(5),
    );
    (client, db)
}
