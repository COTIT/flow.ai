//! Test-only Odoo on 127.0.0.1 for WF-02: answers the `search_read` calls of the PO triad read
//! (R2-O1..O3, R3-F1) from an in-memory store. Quantities are given as Odoo computes them
//! (`qty_received`, `qty_invoiced` already in the line UoM, R2-O2). Logs every call.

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

/// One `purchase.order.line` with Odoo's own computed quantities.
#[derive(Clone, Debug)]
pub struct Line {
    pub id: i64,
    pub product: i64,
    pub uom: (i64, &'static str),
    pub ordered: &'static str,
    pub received: &'static str,
    pub billed: &'static str,
    pub subtotal: &'static str,
}

/// One `account.move` (vendor bill or credit note) with its lines `(id, po line, qty, subtotal)`.
#[derive(Clone, Debug)]
pub struct Bill {
    pub move_type: &'static str,
    pub state: &'static str,
    pub currency: i64,
    pub payment_state: &'static str,
    pub lines: Vec<(i64, i64, &'static str, &'static str)>,
}

/// One `purchase.order`.
#[derive(Clone, Debug)]
pub struct Order {
    pub name: &'static str,
    pub state: &'static str,
    pub currency: i64,
    pub write_date: String,
    pub lines: Vec<Line>,
    /// `stock.picking` id → state.
    pub pickings: BTreeMap<i64, &'static str>,
    /// `account.move` id → bill.
    pub bills: BTreeMap<i64, Bill>,
}

impl Order {
    /// Confirmed PO in EUR with one line of product 9: `ordered` / `received` / `billed`.
    pub fn one(
        write_date: &str,
        ordered: &'static str,
        received: &'static str,
        billed: &'static str,
    ) -> Self {
        Self {
            name: "P00017",
            state: "purchase",
            currency: 1,
            write_date: write_date.into(),
            lines: vec![Line {
                id: 70,
                product: 9,
                uom: (1, "Units"),
                ordered,
                received,
                billed,
                subtotal: "100.00",
            }],
            pickings: BTreeMap::new(),
            bills: BTreeMap::new(),
        }
    }
}

#[derive(Default)]
pub struct Db {
    pub orders: BTreeMap<i64, Order>,
    /// product id → `purchase_method`.
    pub policies: BTreeMap<i64, &'static str>,
    /// currency id → ISO name.
    pub currencies: BTreeMap<i64, &'static str>,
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
    let cur = |id: i64| json!([id, db.currencies.get(&id).copied().unwrap_or("EUR")]);
    match path {
        "purchase.order/search_read" if domain.iter().any(|d| d[0] == "write_date") => {
            // scan: confirmed POs changed after the cursor (O1 order write_date, id)
            let after = domain
                .iter()
                .find(|d| d[0] == "write_date" && d[1] == ">")
                .and_then(|d| d[2].as_str())
                .unwrap_or("")
                .to_owned();
            let mut rows: Vec<(String, i64)> = db
                .orders
                .iter()
                .filter(|(_, o)| o.state == "purchase" && o.write_date > after)
                .map(|(id, o)| (o.write_date.clone(), *id))
                .collect();
            rows.sort();
            paged(
                rows.into_iter()
                    .map(|(w, id)| json!({"id": id, "write_date": w}))
                    .collect(),
                body,
            )
        }
        "purchase.order/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .filter_map(|id| db.orders.get(&id).map(|o| (id, o)))
                .map(|(id, o)| json!({
                    "id": id, "name": o.name, "state": o.state, "currency_id": cur(o.currency),
                    "write_date": o.write_date,
                    "invoice_ids": o.bills.keys().collect::<Vec<_>>(),
                    "picking_ids": o.pickings.keys().collect::<Vec<_>>(),
                }))
                .collect::<Vec<_>>()
        ),
        "purchase.order.line/search_read" => {
            let po = eq_i64(domain, "order_id").unwrap();
            let rows = db.orders.get(&po).map_or(vec![], |o| {
                o.lines
                    .iter()
                    .map(|l| json!({
                        "id": l.id, "order_id": [po, o.name], "display_type": false,
                        "product_id": [l.product, format!("Product {}", l.product)],
                        "product_uom_id": [l.uom.0, l.uom.1],
                        "product_qty": n(l.ordered), "qty_received": n(l.received),
                        "qty_invoiced": n(l.billed), "price_unit": n("10.0"),
                        "price_subtotal": n(l.subtotal),
                    }))
                    .collect()
            });
            paged(rows, body)
        }
        "product.product/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .map(|id| json!({"id": id, "purchase_method": db.policies.get(&id).copied().unwrap_or("receive")}))
                .collect::<Vec<_>>()
        ),
        "stock.picking/search_read" => {
            let ids = ids_in(domain, "id");
            json!(
                db.orders
                    .values()
                    .flat_map(|o| o.pickings.iter())
                    .filter(|(id, _)| ids.contains(id))
                    .map(|(id, s)| json!({"id": id, "name": format!("WH/IN/{id}"), "state": s,
                        "date_done": if *s == "done" { json!("2026-11-20 10:00:00") } else { json!(false) },
                        "backorder_id": false, "return_id": false}))
                    .collect::<Vec<_>>()
            )
        }
        "account.move/search_read" => {
            let ids = ids_in(domain, "id");
            json!(
                db.orders
                    .values()
                    .flat_map(|o| o.bills.iter())
                    .filter(|(id, _)| ids.contains(id))
                    .map(|(id, b)| json!({"id": id, "name": format!("BILL/{id}"),
                        "move_type": b.move_type, "state": b.state,
                        "payment_state": b.payment_state, "currency_id": cur(b.currency)}))
                    .collect::<Vec<_>>()
            )
        }
        "account.move.line/search_read" => {
            let po = domain
                .iter()
                .find(|d| d[0] == "purchase_line_id.order_id")
                .and_then(|d| d[2].as_i64())
                .unwrap();
            let rows = db.orders.get(&po).map_or(vec![], |o| {
                o.bills
                    .iter()
                    .flat_map(|(mid, b)| {
                        b.lines.iter().map(move |(id, pol, q, sub)| json!({
                            "id": id, "move_id": [mid, format!("BILL/{mid}")],
                            "purchase_line_id": [pol, "line"], "quantity": n(q),
                            "price_unit": n("10.0"), "price_subtotal": n(sub),
                            "currency_id": [b.currency, "c"], "display_type": "product",
                        }))
                    })
                    .collect()
            });
            paged(rows, body)
        }
        "res.currency/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .map(|id| json!({"id": id, "name": db.currencies.get(&id).copied().unwrap_or("EUR"), "decimal_places": 2}))
                .collect::<Vec<_>>()
        ),
        other => panic!("fake odoo wf02: unexpected call {other}"),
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

/// Start the fake with EUR (1) and USD (2).
pub async fn start() -> (odoo::Client, Shared) {
    let db: Shared = Arc::default();
    {
        let mut d = db.lock().unwrap();
        d.currencies.insert(1, "EUR");
        d.currencies.insert(2, "USD");
    }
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
