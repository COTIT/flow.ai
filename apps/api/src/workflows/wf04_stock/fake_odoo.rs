//! Test-only Odoo on 127.0.0.1 for WF-04: answers the `search_read` calls of the stock read
//! (R2-O5, R3-F3) from an in-memory store and logs every call. Quantities as Odoo stores them.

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

/// One `stock.move.line` in state `done`.
#[derive(Clone, Debug)]
pub struct Move {
    pub id: i64,
    pub product: i64,
    pub from: i64,
    pub to: i64,
    pub qty: &'static str,
    pub date: &'static str,
}

#[derive(Default)]
pub struct Db {
    /// product id → default unit id (`uom_id`).
    pub products: BTreeMap<i64, i64>,
    /// location id → `usage`.
    pub locations: BTreeMap<i64, &'static str>,
    /// quant id → (product, location, quantity).
    pub quants: BTreeMap<i64, (i64, i64, String)>,
    pub moves: Vec<Move>,
    pub calls: Vec<String>,
    pub bodies: Vec<(String, Value)>,
    /// One-shot error replies: path, status, body.
    pub errors: VecDeque<(String, u16, Value)>,
}

pub type Shared = Arc<Mutex<Db>>;

fn n(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ids_in(domain: &[Value], field: &str) -> Vec<i64> {
    domain
        .iter()
        .find(|d| d[0] == field && d[1] == "in")
        .and_then(|d| d[2].as_array())
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn eq_i64(domain: &[Value], field: &str) -> Option<i64> {
    domain
        .iter()
        .find(|d| d[0] == field && d[1] == "=")
        .and_then(|d| d[2].as_i64())
}

fn paged(rows: Vec<Value>, body: &Value) -> Value {
    let offset = body["offset"].as_u64().unwrap_or(0) as usize;
    let limit = body["limit"].as_u64().map_or(usize::MAX, |l| l as usize);
    json!(
        rows.into_iter()
            .skip(offset)
            .take(limit)
            .collect::<Vec<_>>()
    )
}

fn answer(db: &Db, path: &str, body: &Value) -> Value {
    let empty = Vec::new();
    let domain = body["domain"].as_array().unwrap_or(&empty);
    match path {
        "product.product/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .filter_map(|id| db
                    .products
                    .get(&id)
                    .map(|u| json!({"id": id, "uom_id": [u, "Units"]})))
                .collect::<Vec<_>>()
        ),
        "stock.location/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .filter_map(|id| db
                    .locations
                    .get(&id)
                    .map(|u| json!({"id": id, "usage": u, "warehouse_id": [1, "WH"]})))
                .collect::<Vec<_>>()
        ),
        "stock.quant/search_read" => {
            let (locs, prods) = (ids_in(domain, "location_id"), ids_in(domain, "product_id"));
            let rows = db
                .quants
                .iter()
                .filter(|(_, (p, l, _))| locs.contains(l) && prods.contains(p))
                .map(|(id, (p, l, q))| json!({"id": id, "product_id": [p, format!("Product {p}")],
                    "location_id": [l, format!("WH/{l}")], "quantity": n(q), "in_date": "2026-11-20 10:00:00"}))
                .collect();
            paged(rows, body)
        }
        "stock.move.line/search_read" => {
            // domain: state done, product =, '|', location_id in L, location_dest_id in L
            let p = eq_i64(domain, "product_id").unwrap();
            let (a, b) = (
                ids_in(domain, "location_id"),
                ids_in(domain, "location_dest_id"),
            );
            let mut rows: Vec<&Move> = db
                .moves
                .iter()
                .filter(|m| m.product == p && (a.contains(&m.from) || b.contains(&m.to)))
                .collect();
            rows.sort_by(|x, y| (y.date, y.id).cmp(&(x.date, x.id)));
            paged(
                rows.into_iter()
                    .map(|m| {
                        json!({"id": m.id, "date": m.date, "state": "done", "is_inventory": false,
                        "product_id": [m.product, "p"], "location_id": [m.from, "a"],
                        "location_dest_id": [m.to, "b"], "quantity": n(m.qty)})
                    })
                    .collect(),
                body,
            )
        }
        other => panic!("fake odoo wf04: unexpected call {other}"),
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
    db.bodies.push((path.clone(), body.clone()));
    if db.errors.front().is_some_and(|(p, _, _)| *p == path) {
        let (_, status, reply) = db.errors.pop_front().unwrap();
        return (StatusCode::from_u16(status).unwrap(), reply.to_string());
    }
    (StatusCode::OK, answer(&db, &path, &body).to_string())
}

/// Start an empty fake.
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
