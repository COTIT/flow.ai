//! Test-only Odoo + NetSuite on 127.0.0.1 for WF-06. Odoo answers the `search_read` calls of the
//! scan and execute reads (R2-O8, R3-F4) and `action_replenish` as observed live (L12: HTTP 200
//! notification with the RFQ link, a new line on the vendor's draft RFQ, `qty_to_order` then 0;
//! no vendor → HTTP 500 `RedirectWarning`). NetSuite answers the token call and
//! `GET inventoryItem/{id}` (R2-N5 body `quantityOnOrder`). Every call is logged.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Path, State},
    http::{Request, Response, StatusCode},
    routing::post,
};
use serde_json::{Value, json};

use crate::{
    integrations::providers::{netsuite, odoo},
    outbound::Outbound,
};

const NS_KEY: &str = include_str!("../../../tests/fixtures/netsuite_es256_test_key.pem");
const TOKEN_PATH: &str = "/services/rest/auth/oauth2/v1/token";
const ITEM_PATH: &str = "/services/rest/record/v1/inventoryItem/";

/// One `stock.warehouse.orderpoint` as Odoo computes it.
#[derive(Clone, Debug)]
pub struct Op {
    pub product: (i64, &'static str),
    pub location: (i64, &'static str),
    pub trigger: &'static str,
    pub min: &'static str,
    pub max: &'static str,
    pub forecast: &'static str,
    pub to_order: String,
    /// `supplier_id`, read as a `product.supplierinfo` id (UNVERIFIED model).
    pub supplier: Option<i64>,
}

impl Op {
    /// Manual rule for product 3 at WH/Stock (5): min 10, max 20, forecast 0 → orders `qty`.
    pub fn manual(qty: &str) -> Self {
        Self {
            product: (3, "Verzo Maize 50kg"),
            location: (5, "WH/Stock"),
            trigger: "manual",
            min: "10.0",
            max: "20.0",
            forecast: "0.0",
            to_order: qty.into(),
            supplier: None,
        }
    }
}

/// One `product.supplierinfo`.
#[derive(Clone, Debug)]
pub struct Price {
    pub partner: (i64, &'static str),
    pub product: Option<i64>,
    pub tmpl: Option<i64>,
    pub price: &'static str,
    pub min_qty: &'static str,
    pub currency: i64,
}

/// One draft/sent RFQ line.
#[derive(Clone, Debug)]
pub struct Line {
    pub id: i64,
    pub order: i64,
    pub product: i64,
    pub qty: String,
    pub state: &'static str,
}

#[derive(Default)]
pub struct Db {
    pub ops: BTreeMap<i64, Op>,
    /// product id → (template id, uom).
    pub products: BTreeMap<i64, (i64, (i64, &'static str))>,
    pub prices: BTreeMap<i64, Price>,
    /// currency id → (ISO name, decimal places).
    pub currencies: BTreeMap<i64, (&'static str, i64)>,
    pub lines: Vec<Line>,
    /// order id → partner id of draft RFQs.
    pub orders: BTreeMap<i64, i64>,
    /// NetSuite item id → `quantityOnOrder`.
    pub items: BTreeMap<String, &'static str>,
    pub calls: Vec<String>,
    /// One-shot Odoo error replies: path, status, body.
    pub errors: VecDeque<(String, u16, Value)>,
    /// One-shot NetSuite item error replies.
    pub ns_errors: VecDeque<(u16, Value)>,
    /// The next `action_replenish` applies, then answers only after this delay (client timeout).
    pub hang: Option<Duration>,
    /// Delay before each `action_replenish` (concurrency tests).
    pub delay: Option<Duration>,
    /// `action_replenish` removes the orderpoint after use (L12 observation 4).
    pub delete_after_use: bool,
}

pub type Shared = Arc<Mutex<Db>>;

/// Number of `action_replenish` calls Odoo received.
pub fn replenish_calls(db: &Shared) -> usize {
    db.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c.ends_with("/action_replenish"))
        .count()
}

/// Calls other than `search_read` and `action_replenish` (must stay zero).
pub fn other_writes(db: &Shared) -> usize {
    db.lock()
        .unwrap()
        .calls
        .iter()
        // NetSuite reads are logged as `GET <path>`; only Odoo JSON-2 calls count here
        .filter(|c| {
            !c.starts_with("GET ")
                && !c.ends_with("/search_read")
                && !c.ends_with("/action_replenish")
        })
        .count()
}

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

fn op_row(id: i64, o: &Op) -> Value {
    json!({
        "id": id, "trigger": o.trigger, "product_id": [o.product.0, o.product.1],
        "location_id": [o.location.0, o.location.1], "warehouse_id": [1, "WH"],
        "company_id": [1, "Verzo"], "product_min_qty": n(o.min), "product_max_qty": n(o.max),
        "qty_forecast": n(o.forecast), "qty_to_order": n(&o.to_order),
        "supplier_id": o.supplier.map_or(json!(false), |s| json!([s, "vendor price"])),
        "route_id": false,
    })
}

fn answer(db: &Db, path: &str, body: &Value) -> Value {
    let empty = Vec::new();
    let domain = body["domain"].as_array().unwrap_or(&empty);
    match path {
        "stock.warehouse.orderpoint/search_read" => {
            let only = ids_in(domain, "id");
            let manual = domain.iter().any(|d| d[0] == "trigger");
            let rows = db
                .ops
                .iter()
                .filter(|(id, o)| {
                    (only.is_empty() || only.contains(id)) && (!manual || o.trigger == "manual")
                })
                .map(|(id, o)| op_row(*id, o))
                .collect();
            paged(rows, body)
        }
        "product.product/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .filter_map(|id| {
                    let (t, uom) = db.products.get(&id)?;
                    Some(
                        json!({"id": id, "uom_id": [uom.0, uom.1], "product_tmpl_id": [t, "tmpl"]}),
                    )
                })
                .collect::<Vec<_>>()
        ),
        "product.supplierinfo/search_read" => {
            // domain: ['|', [product_id in P], [product_tmpl_id in T]] or [id in [..]]
            let only = ids_in(domain, "id");
            let ps = ids_in(domain, "product_id");
            let ts = ids_in(domain, "product_tmpl_id");
            let rows = db
                .prices
                .iter()
                .filter(|(id, p)| {
                    if !only.is_empty() {
                        return only.contains(id);
                    }
                    p.product.is_some_and(|x| ps.contains(&x))
                        || (p.product.is_none() && p.tmpl.is_some_and(|x| ts.contains(&x)))
                })
                .map(|(id, p)| {
                    json!({
                        "id": id, "partner_id": [p.partner.0, p.partner.1],
                        "product_id": p.product.map_or(json!(false), |x| json!([x, "p"])),
                        "product_tmpl_id": p.tmpl.map_or(json!(false), |x| json!([x, "t"])),
                        "min_qty": n(p.min_qty), "price": n(p.price),
                        "currency_id": [p.currency, "c"], "date_start": false,
                        "date_end": false, "delay": 1,
                    })
                })
                .collect();
            paged(rows, body)
        }
        "res.currency/search_read" => json!(
            ids_in(domain, "id")
                .into_iter()
                .map(|id| {
                    let (name, dp) = db.currencies.get(&id).copied().unwrap_or(("EUR", 2));
                    json!({"id": id, "name": name, "decimal_places": dp})
                })
                .collect::<Vec<_>>()
        ),
        "purchase.order.line/search_read" => {
            let ps = ids_in(domain, "product_id");
            let rows = db
                .lines
                .iter()
                .filter(|l| ps.contains(&l.product))
                .map(|l| {
                    json!({"id": l.id, "order_id": [l.order, format!("P{:05}", l.order)],
                           "product_id": [l.product, "p"], "product_qty": n(&l.qty),
                           "state": l.state})
                })
                .collect();
            paged(rows, body)
        }
        other => panic!("fake odoo wf06: unexpected call {other}"),
    }
}

/// L12: the call buys `qty_to_order` from the first vendor price of the product into the
/// vendor's draft RFQ (a new line), or raises when no vendor price exists.
fn replenish(db: &mut Db, body: &Value) -> (u16, Value) {
    let Some(id) = body["ids"].get(0).and_then(Value::as_i64) else {
        return (
            422,
            json!({"name": "odoo.exceptions.ValidationError", "message": "ids"}),
        );
    };
    let Some(op) = db.ops.get(&id).cloned() else {
        return (
            404,
            json!({"name": "odoo.exceptions.MissingError", "message": "Record does not exist or has been deleted."}),
        );
    };
    let tmpl = db.products.get(&op.product.0).map(|p| p.0);
    let vendor = db
        .prices
        .values()
        .find(|p| p.product == Some(op.product.0) || (p.product.is_none() && p.tmpl == tmpl))
        .map(|p| p.partner.0);
    let Some(vendor) = vendor else {
        let msg = format!(
            "No rule has been found to replenish \"{}\" in \"{}\".\nVerify the routes configuration on the product.",
            op.product.1, op.location.1
        );
        return (
            500,
            json!({"name": "odoo.exceptions.RedirectWarning", "message": msg,
                   "arguments": [msg, {"type": "ir.actions.act_window"}, "Edit Product", null]}),
        );
    };
    let order = match db.orders.iter().find(|(_, p)| **p == vendor) {
        Some((o, _)) => *o,
        None => {
            let o = 11 + db.orders.len() as i64;
            db.orders.insert(o, vendor);
            o
        }
    };
    let line = 1 + db.lines.iter().map(|l| l.id).max().unwrap_or(100);
    db.lines.push(Line {
        id: line,
        order,
        product: op.product.0,
        qty: op.to_order.clone(),
        state: "draft",
    });
    if db.delete_after_use {
        db.ops.remove(&id);
    } else if let Some(o) = db.ops.get_mut(&id) {
        o.to_order = "0.0".into();
    }
    (
        200,
        json!({"type": "ir.actions.client", "tag": "display_notification", "params": {
            "title": "The following replenishment order has been generated", "message": "%s",
            "links": [{"label": format!("P{order:05}"), "url": format!("/odoo/action-purchase.action_rfq_form/{order}")}],
            "sticky": false, "next": {"type": "ir.actions.act_window_close"}}}),
    )
}

async fn handle(
    State(db): State<Shared>,
    Path((model, method)): Path<(String, String)>,
    body: String,
) -> (StatusCode, String) {
    let body: Value = serde_json::from_str(&body).unwrap();
    let path = format!("{model}/{method}");
    let (delay, hang) = {
        let mut d = db.lock().unwrap();
        d.calls.push(path.clone());
        if d.errors.front().is_some_and(|(p, _, _)| *p == path) {
            let (_, status, reply) = d.errors.pop_front().unwrap();
            return (StatusCode::from_u16(status).unwrap(), reply.to_string());
        }
        if method != "action_replenish" {
            return (StatusCode::OK, answer(&d, &path, &body).to_string());
        }
        (d.delay, d.hang.take())
    };
    if let Some(t) = delay {
        tokio::time::sleep(t).await;
    }
    let (status, reply) = replenish(&mut db.lock().unwrap(), &body);
    if let Some(t) = hang {
        tokio::time::sleep(t).await;
    }
    (StatusCode::from_u16(status).unwrap(), reply.to_string())
}

async fn ns_handle(db: Shared, req: Request<Body>) -> Response<Body> {
    let path = req.uri().path().to_owned();
    let _ = to_bytes(req.into_body(), 1 << 20).await;
    let reply = |status: u16, v: Value| {
        Response::builder()
            .status(status)
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap()
    };
    if path == TOKEN_PATH {
        return reply(
            200,
            json!({"access_token": "tok", "expires_in": 3600, "token_type": "bearer"}),
        );
    }
    let mut d = db.lock().unwrap();
    d.calls.push(format!("GET {path}"));
    if let Some((status, body)) = d.ns_errors.pop_front() {
        return reply(status, body);
    }
    let id = path.strip_prefix(ITEM_PATH).unwrap_or_default();
    match d.items.get(id) {
        Some(q) => reply(200, json!({"id": id, "quantityOnOrder": n(q)})),
        None => reply(
            404,
            json!({"type": "https://www.rfc-editor.org/rfc/rfc9110.html#section-15.5.5",
                   "title": "Not Found", "status": 404,
                   "o:errorDetails": [{"detail": "Record does not exist.", "o:errorCode": "NONEXISTENT_ID"}]}),
        ),
    }
}

/// Start both fakes sharing one store: product 3 (template 30, Units), EUR (2 decimals).
/// Odoo client timeout 500 ms.
pub async fn start() -> (odoo::Client, netsuite::Client, Shared) {
    let db: Shared = Arc::default();
    {
        let mut d = db.lock().unwrap();
        d.currencies.insert(1, ("EUR", 2));
        d.products.insert(3, (30, (1, "Units")));
    }
    let app = Router::new()
        .route("/json/2/{model}/{method}", post(handle))
        .with_state(db.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let odoo = odoo::Client::with_key(
        Outbound::new(&["127.0.0.1".to_owned()]).unwrap(),
        format!("http://{addr}"),
        None,
        "fake-key",
        Duration::from_millis(500),
    );
    let ns_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", ns_listener.local_addr().unwrap());
    let state = db.clone();
    let ns_app = Router::new().fallback(move |req: Request<Body>| ns_handle(state.clone(), req));
    tokio::spawn(async move { axum::serve(ns_listener, ns_app).await.unwrap() });
    let ns = netsuite::Client::with_pem(
        Outbound::new(&["127.0.0.1".to_owned()]).unwrap(),
        &base,
        "client-1",
        "cert-1",
        NS_KEY.to_owned(),
    )
    .with_timeout(Duration::from_millis(500));
    (odoo, ns, db)
}
