//! Test-only Odoo on 127.0.0.1 for WF-08. Copies R4-D1..D6: reads of `sale.order`, its open
//! deliveries and their moves, `product.product.free_qty`; writes `action_assign` (reserve the
//! missing part only), `action_split_transfer` (its three `UserError`s; reserved part stays, the
//! rest goes to a new picking with `backorder_id`), `message_post` (returns `[id]`, json2 rule
//! "recordset → ids"). Logs every call; can fail once or answer late.

use std::{
    collections::{BTreeMap, VecDeque},
    str::FromStr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use rust_decimal::Decimal;
use serde_json::{Value, json};

use crate::{integrations::providers::odoo, outbound::Outbound};

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

/// One `stock.move` (same UoM as the product unless `uom_ratio` ≠ 1).
#[derive(Clone, Debug)]
pub struct Move {
    pub picking: i64,
    pub product: i64,
    /// `product_uom_qty` (demand).
    pub demand: Decimal,
    /// `quantity` (reserved while not done).
    pub reserved: Decimal,
    pub picked: bool,
    /// `forecast_expected_date`.
    pub expected: Option<&'static str>,
}

/// One `stock.picking`.
#[derive(Clone, Debug)]
pub struct Picking {
    pub name: String,
    pub state: &'static str,
    pub code: &'static str,
    pub backorder_id: Option<i64>,
}

/// The fake's data. Order id is 42 ("S00042"), warehouse 1.
#[derive(Default)]
pub struct Db {
    pub order_state: &'static str,
    pub commitment_date: Option<&'static str>,
    pub pickings: BTreeMap<i64, Picking>,
    pub moves: BTreeMap<i64, Move>,
    /// product id → `free_qty` in warehouse 1.
    pub free: BTreeMap<i64, Decimal>,
    /// (`sale.order` id, body) of every posted note.
    pub messages: Vec<(i64, String)>,
    pub calls: Vec<String>,
    pub bodies: Vec<(String, Value)>,
    /// One-shot error replies: path, status, body.
    pub errors: VecDeque<(String, u16, Value)>,
    /// Apply this path's write, then answer after the client timeout.
    pub late: Option<String>,
    /// `action_assign` reserves at most this much per move (stock taken by someone else).
    pub assign_limit: Option<Decimal>,
}

pub type Shared = Arc<Mutex<Db>>;

impl Db {
    /// Deck case p6: S00042, one line of product 9: 80 ordered, 56 free, 24 due Thursday.
    pub fn deck() -> Self {
        let mut db = Self {
            order_state: "sale",
            commitment_date: Some("2026-12-01 09:00:00"),
            ..Self::default()
        };
        db.pickings.insert(
            12,
            Picking {
                name: "WH/OUT/00012".into(),
                state: "confirmed",
                code: "outgoing",
                backorder_id: None,
            },
        );
        db.moves.insert(
            100,
            Move {
                picking: 12,
                product: 9,
                demand: d("80"),
                reserved: d("0"),
                picked: false,
                expected: Some("2026-12-03 08:00:00"),
            },
        );
        db.free.insert(9, d("56"));
        db
    }
}

fn user_error(message: &str) -> (u16, Value) {
    (
        422,
        json!({"name": "odoo.exceptions.UserError", "message": message, "arguments": [message]}),
    )
}

fn ids(body: &Value) -> Vec<i64> {
    body["ids"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn dom<'a>(body: &'a Value, field: &str, op: &str) -> Option<&'a Value> {
    body["domain"]
        .as_array()?
        .iter()
        .find(|t| t[0] == field && t[1] == op)
        .map(|t| &t[2])
}

fn num(x: Decimal) -> Value {
    serde_json::from_str(&x.normalize().to_string()).unwrap()
}

fn move_state(m: &Move) -> &'static str {
    if m.reserved >= m.demand {
        "assigned"
    } else if m.reserved > Decimal::ZERO {
        "partially_available"
    } else {
        "confirmed"
    }
}

fn recompute_picking(db: &mut Db, p: i64) {
    let any = db
        .moves
        .values()
        .any(|m| m.picking == p && m.reserved > Decimal::ZERO);
    if let Some(pk) = db.pickings.get_mut(&p) {
        pk.state = if any { "assigned" } else { "confirmed" };
    }
}

fn answer(db: &mut Db, path: &str, body: &Value) -> Result<Value, (u16, Value)> {
    match path {
        "sale.order/search_read" => {
            let name = dom(body, "name", "=").and_then(Value::as_str);
            let rows = if name == Some("S00042") {
                vec![json!({
                    "id": 42, "name": "S00042", "state": db.order_state, "partner_id": [7, "Duka Bora Ltd"],
                    "commitment_date": db.commitment_date.map_or(json!(false), |c| json!(c)),
                    "expected_date": "2026-12-01 09:00:00", "picking_policy": "direct",
                    "warehouse_id": [1, "WH"], "picking_ids": db.pickings.keys().collect::<Vec<_>>(),
                })]
            } else {
                vec![]
            };
            Ok(json!(rows))
        }
        "stock.picking/search_read" => {
            let list = |f: &str| {
                dom(body, f, "in")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_i64).collect::<Vec<_>>())
            };
            let by_backorder = list("backorder_id");
            let by_id = list("id");
            Ok(json!(
                db.pickings
                    .iter()
                    .filter(|(_, p)| !["done", "cancel"].contains(&p.state))
                    .filter(|(id, _)| by_id.as_ref().is_none_or(|ids| ids.contains(id)))
                    .filter(|(_, p)| match &by_backorder {
                        Some(of) => p.backorder_id.is_some_and(|b| of.contains(&b)),
                        None => true,
                    })
                    .map(|(id, p)| json!({
                        "id": id, "name": p.name, "state": p.state, "picking_type_code": p.code,
                        "move_type": "direct",
                        "backorder_id": p.backorder_id.map_or(json!(false), |b| json!([b, "x"])),
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "stock.move/search_read" => {
            let pickings: Vec<i64> = dom(body, "picking_id", "in")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default();
            Ok(json!(
                db.moves
                    .iter()
                    .filter(|(_, m)| pickings.contains(&m.picking))
                    .map(|(id, m)| json!({
                        "id": id, "picking_id": [m.picking, "p"],
                        "product_id": [m.product, format!("Product {}", m.product)],
                        "product_uom_qty": num(m.demand), "product_qty": num(m.demand),
                        "product_uom": [1, "Units"], "quantity": num(m.reserved),
                        "state": move_state(m), "picked": m.picked,
                        "forecast_expected_date": m.expected.map_or(json!(false), |e| json!(e)),
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "product.product/read" => {
            assert_eq!(
                body["context"]["warehouse_id"], 1,
                "free_qty needs the warehouse"
            );
            Ok(json!(
                ids(body)
                    .into_iter()
                    .map(|id| json!({
                        "id": id, "display_name": format!("Product {id}"), "uom_id": [1, "Units"],
                        "free_qty": num(db.free.get(&id).copied().unwrap_or_default()),
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "stock.picking/action_assign" => {
            let p = ids(body)[0];
            let todo: Vec<i64> = db
                .moves
                .iter()
                .filter(|(_, m)| m.picking == p && !m.picked && m.reserved < m.demand)
                .map(|(id, _)| *id)
                .collect();
            if !db.moves.values().any(|m| m.picking == p) {
                return Err(user_error("Nothing to check the availability for."));
            }
            for id in todo {
                let m = db.moves.get_mut(&id).unwrap();
                let free = db.free.entry(m.product).or_default();
                let mut take = (m.demand - m.reserved).min(*free);
                if let Some(cap) = db.assign_limit {
                    take = take.min(cap);
                }
                m.reserved += take;
                *free -= take;
            }
            recompute_picking(db, p);
            Ok(json!(true))
        }
        "stock.picking/action_split_transfer" => {
            let p = ids(body)[0];
            let name = db.pickings[&p].name.clone();
            let mine: Vec<i64> = db
                .moves
                .iter()
                .filter(|(_, m)| m.picking == p)
                .map(|(id, _)| *id)
                .collect();
            let all = |f: &dyn Fn(&Move) -> bool| mine.iter().all(|id| f(&db.moves[id]));
            if all(&|m| m.reserved.is_zero()) {
                return Err(user_error(&format!(
                    "{name}: Nothing to split. Fill the quantities you want in a new transfer in the done quantities"
                )));
            }
            if all(&|m| m.reserved == m.demand) {
                return Err(user_error(&format!(
                    "{name}: Nothing to split, all demand is done. For split you need at least one line not fully fulfilled"
                )));
            }
            let bo = db.pickings.keys().max().unwrap() + 1;
            db.pickings.insert(
                bo,
                Picking {
                    name: format!("WH/OUT/{bo:05}"),
                    state: "confirmed",
                    code: "outgoing",
                    backorder_id: Some(p),
                },
            );
            let mut next = db.moves.keys().max().unwrap() + 1;
            for id in mine {
                let m = db.moves.get_mut(&id).unwrap();
                if m.reserved.is_zero() {
                    m.picking = bo;
                } else if m.reserved < m.demand {
                    let rest = Move {
                        picking: bo,
                        demand: m.demand - m.reserved,
                        reserved: Decimal::ZERO,
                        ..m.clone()
                    };
                    m.demand = m.reserved;
                    db.moves.insert(next, rest);
                    next += 1;
                }
            }
            recompute_picking(db, p);
            Ok(Value::Null)
        }
        "sale.order/message_post" => {
            let so = ids(body)[0];
            db.messages
                .push((so, body["body"].as_str().unwrap_or_default().to_owned()));
            Ok(json!([500 + db.messages.len()]))
        }
        "mail.message/search_read" => {
            let res = dom(body, "res_id", "=").and_then(Value::as_i64);
            let needle = dom(body, "body", "ilike")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Ok(json!(
                db.messages
                    .iter()
                    .enumerate()
                    .filter(|(_, (so, b))| Some(*so) == res && b.contains(needle))
                    .map(|(i, _)| json!({"id": 501 + i}))
                    .collect::<Vec<_>>()
            ))
        }
        other => panic!("fake odoo wf08: unexpected call {other}"),
    }
}

async fn handle(
    State(db): State<Shared>,
    Path((model, method)): Path<(String, String)>,
    body: String,
) -> (StatusCode, String) {
    let body: Value = serde_json::from_str(&body).unwrap();
    let path = format!("{model}/{method}");
    let (reply, late) = {
        let mut db = db.lock().unwrap();
        db.calls.push(path.clone());
        db.bodies.push((path.clone(), body.clone()));
        if db.errors.front().is_some_and(|(p, _, _)| *p == path) {
            let (_, status, reply) = db.errors.pop_front().unwrap();
            return (StatusCode::from_u16(status).unwrap(), reply.to_string());
        }
        let late = db.late.as_deref() == Some(path.as_str());
        if late {
            db.late = None;
        }
        (answer(&mut db, &path, &body), late)
    };
    if late {
        tokio::time::sleep(TIMEOUT * 3).await;
    }
    match reply {
        Ok(v) => (StatusCode::OK, v.to_string()),
        Err((s, v)) => (StatusCode::from_u16(s).unwrap(), v.to_string()),
    }
}

/// Client timeout used against the fake.
pub const TIMEOUT: Duration = Duration::from_millis(500);

/// Start the fake with `db`.
pub async fn start(db: Db) -> (odoo::Client, Shared) {
    let db: Shared = Arc::new(Mutex::new(db));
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
        TIMEOUT,
    );
    (client, db)
}
