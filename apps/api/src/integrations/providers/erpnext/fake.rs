//! Test-only ERPNext on 127.0.0.1: v1 `/api/resource` list/get and `/api/method` with bodies
//! shaped after the DocType fields in facts erpnext.md §11 and the error shapes of §4
//! (`exc_type`, `_server_messages` as a JSON string of JSON strings). Without
//! `Accept: application/json` errors come back as HTML, as Frappe does. Every request logged.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, Response},
};
use serde_json::{Value, json};

use super::Client;
use crate::outbound::Outbound;

pub const API_KEY: &str = "1a2b3c4d5e6f7a8";
pub const API_SECRET: &str = "erpnext-api-SECRET-789";
pub const COMPANY: &str = "Acme Ltd";

/// A request the fake saw (path still percent-encoded).
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub auth: Option<String>,
    pub accept: Option<String>,
    pub body: String,
}

/// One scripted answer: status, body text, content type.
pub struct Scripted {
    pub status: u16,
    pub body: String,
    pub content_type: &'static str,
}

#[derive(Default)]
pub struct State {
    pub seen: Vec<Seen>,
    /// Next answers (else the store).
    pub replies: VecDeque<Scripted>,
    /// Documents per DocType, in list order.
    pub docs: HashMap<String, Vec<Value>>,
    /// PO meta lacks the `verzo_correlation_id` Custom Field.
    pub no_field: bool,
    /// A Purchase Order Workflow is active (meta `__workflow_docs`).
    pub workflow: bool,
    /// Store the next insert, then answer too late (reply lost after the write).
    pub slow_insert: bool,
    /// Refuse the next `run_method=submit` with this exception type.
    pub refuse_submit: Option<String>,
    inserted: u32,
}

pub type Shared = Arc<Mutex<State>>;

/// `_server_messages` text for `msg` (facts §4).
pub fn server_messages(msg: &str) -> String {
    let inner = json!({"message": msg, "title": "Message", "indicator": "red"}).to_string();
    json!([inner]).to_string()
}

/// A Frappe v1 error body.
pub fn error_body(exc: &str, msg: Option<&str>) -> Value {
    let mut b = json!({"exc_type": exc});
    if let Some(m) = msg {
        b["_server_messages"] = json!(server_messages(m));
    }
    b
}

/// Queue a JSON answer.
pub fn script(z: &Shared, status: u16, body: Value) {
    z.lock().unwrap().replies.push_back(Scripted {
        status,
        body: body.to_string(),
        content_type: "application/json",
    });
}

/// Queue a raw answer (HTML pages, text).
pub fn script_raw(z: &Shared, status: u16, body: &str, content_type: &'static str) {
    z.lock().unwrap().replies.push_back(Scripted {
        status,
        body: body.to_owned(),
        content_type,
    });
}

/// Purchase Order shaped per facts §11.2 (child row names are hashes).
pub fn purchase_order(name: &str) -> Value {
    json!({"name": name, "doctype": "Purchase Order", "docstatus": 1, "company": COMPANY,
        "supplier": "Molly Supplies", "transaction_date": "2026-11-20", "currency": "EUR",
        "conversion_rate": 1.0, "grand_total": 1234.5, "per_received": 50.0, "per_billed": 0.0,
        "status": "To Receive and Bill", "modified": "2026-11-30 10:00:00.000001",
        "items": [{"name": "a1b2c3d4e5", "parent": name, "idx": 1, "item_code": "ITEM-1",
            "qty": 10.0, "uom": "Box", "stock_uom": "Nos", "conversion_factor": 12.0,
            "rate": 123.45, "amount": 1234.5, "received_qty": 5.0, "returned_qty": 0.0,
            "billed_amt": 0.0, "warehouse": "Stores - AL"}]})
}

fn seed() -> HashMap<String, Vec<Value>> {
    let mut d = HashMap::new();
    d.insert(
        "Company".to_owned(),
        vec![json!({"name": COMPANY, "default_currency": "EUR", "abbr": "AL"})],
    );
    d.insert(
        "System Settings".to_owned(),
        vec![
            json!({"name": "System Settings", "time_zone": "Europe/Berlin",
            "float_precision": "3", "currency_precision": ""}),
        ],
    );
    d.insert(
        "Purchase Order".to_owned(),
        vec![purchase_order("PUR-ORD-2026-00001")],
    );
    d.insert(
        "Currency".to_owned(),
        vec![
            json!({"name": "EUR", "smallest_currency_fraction_value": 0.01, "fraction_units": 100}),
        ],
    );
    d.insert(
        "Purchase Receipt".to_owned(),
        vec![json!({"name": "MAT-PRE-2026-00001", "docstatus": 1, "company": COMPANY})],
    );
    d.insert(
        "Purchase Invoice".to_owned(),
        vec![json!({"name": "ACC-PINV-2026-00001", "docstatus": 0, "company": COMPANY})],
    );
    d
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            let h = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            out.push(u8::from_str_radix(h, 16).unwrap());
            i += 3;
        } else {
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn query_map(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

/// Frappe list filter subset: `[field, op, value]` with `=`, `in`, `>=` (text compare, like the
/// fixed-width datetime text Frappe stores).
fn keep(doc: &Value, filters: &Value) -> bool {
    filters.as_array().into_iter().flatten().all(|f| {
        let (field, op, want) = (
            f[0].as_str().unwrap_or(""),
            f[1].as_str().unwrap_or(""),
            &f[2],
        );
        let have = &doc[field];
        let text = |v: &Value| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        match op {
            "=" => text(have) == text(want),
            "in" => want
                .as_array()
                .is_some_and(|a| a.iter().any(|w| text(w) == text(have))),
            ">=" => stamp_key(&text(have)) >= stamp_key(&text(want)),
            ">" => stamp_key(&text(have)) > stamp_key(&text(want)),
            _ => true,
        }
    })
}

/// Datetime text padded to microseconds, so `10:00:00` == `10:00:00.000000` (Frappe compares
/// datetimes, not text).
fn stamp_key(t: &str) -> String {
    if t.len() >= 19 && t.as_bytes().get(13) == Some(&b':') {
        let (head, frac) = t.split_once('.').unwrap_or((t, ""));
        format!("{head}.{frac:0<6}")
    } else {
        t.to_owned()
    }
}

/// Sort by the `order_by` columns the client sends (`<field> asc`, comma list).
fn order(rows: &mut [Value], order_by: &str) {
    let keys: Vec<(String, bool)> = order_by
        .split(',')
        .filter_map(|p| {
            let mut it = p.split_whitespace();
            Some((it.next()?.to_owned(), it.next() != Some("desc")))
        })
        .collect();
    rows.sort_by(|a, b| {
        for (k, asc) in &keys {
            let (x, y) = (a[k].to_string(), b[k].to_string());
            let o = if *asc { x.cmp(&y) } else { y.cmp(&x) };
            if o != std::cmp::Ordering::Equal {
                return o;
            }
        }
        std::cmp::Ordering::Equal
    });
}

fn reply(status: u16, body: String, content_type: &str) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(Body::from(body))
        .unwrap()
}

fn json_reply(status: u16, body: &Value) -> Response<Body> {
    reply(status, body.to_string(), "application/json")
}

/// Frappe's error answer: JSON for an API JSON request, else an HTML page (facts §4).
fn error(json_wanted: bool, status: u16, exc: &str, msg: Option<&str>) -> Response<Body> {
    if json_wanted {
        json_reply(status, &error_body(exc, msg))
    } else {
        reply(
            status,
            "<!DOCTYPE html><html><body><h1>Not Permitted</h1></body></html>".into(),
            "text/html",
        )
    }
}

async fn handle(z: Shared, req: Request<Body>) -> Response<Body> {
    let method = req.method().to_string();
    let path = req.uri().path().to_owned();
    let query = query_map(req.uri().query().unwrap_or_default());
    let (auth, accept) = {
        let header = |n: &str| {
            req.headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        (header("authorization"), header("accept"))
    };
    let body =
        String::from_utf8(to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    let json_wanted = accept
        .as_deref()
        .is_some_and(|a| a.contains("application/json"));
    let slow = {
        let s = z.lock().unwrap();
        s.slow_insert && method == "POST" && !body.contains("run_method")
    };
    if slow {
        let r = answer(&z, method, path, query, auth, accept, body, json_wanted);
        z.lock().unwrap().slow_insert = false;
        tokio::time::sleep(Duration::from_secs(4)).await;
        return r;
    }
    answer(&z, method, path, query, auth, accept, body, json_wanted)
}

#[allow(clippy::too_many_arguments)]
fn answer(
    z: &Shared,
    method: String,
    path: String,
    query: HashMap<String, String>,
    auth: Option<String>,
    accept: Option<String>,
    body: String,
    json_wanted: bool,
) -> Response<Body> {
    let mut s = z.lock().unwrap();
    s.seen.push(Seen {
        method: method.clone(),
        path: path.clone(),
        query: query.clone(),
        auth: auth.clone(),
        accept,
        body: body.clone(),
    });
    if let Some(r) = s.replies.pop_front() {
        return reply(r.status, r.body, r.content_type);
    }
    if auth.as_deref() != Some(&format!("token {API_KEY}:{API_SECRET}")) {
        return error(json_wanted, 401, "AuthenticationError", None);
    }
    let segs: Vec<String> = path
        .trim_start_matches('/')
        .split('/')
        .map(decode)
        .collect();
    let parts: Vec<&str> = segs.iter().map(String::as_str).collect();
    match (method.as_str(), parts.as_slice()) {
        ("GET", ["api", "method", "frappe.auth.get_logged_user"]) => {
            json_reply(200, &json!({"message": "verzo-bot@example.test"}))
        }
        // Meta bundle (shape seen live in E-L1): custom fields in `fields`, the active
        // workflow in `__workflow_docs`.
        ("GET", ["api", "method", "frappe.desk.form.load.getdoctype"]) => {
            let fields = if s.no_field {
                json!([{"fieldname": "supplier"}])
            } else {
                json!([{"fieldname": "supplier"}, {"fieldname": "verzo_correlation_id"}])
            };
            let flows = if s.workflow {
                json!([{"doctype": "Workflow", "name": "PO Approval", "is_active": 1,
                    "transitions": [{"condition": null}]}])
            } else {
                json!([])
            };
            json_reply(
                200,
                &json!({"docs": [{"name": query.get("doctype").cloned().unwrap_or_default(),
                    "doctype": "DocType", "fields": fields, "__workflow_docs": flows}]}),
            )
        }
        ("POST", ["api", "resource", doctype]) => {
            let mut doc: Value = serde_json::from_str(&body).unwrap_or_default();
            let eid = doc["verzo_correlation_id"].clone();
            let docs = s.docs.entry((*doctype).to_owned()).or_default();
            if !eid.is_null() && docs.iter().any(|d| d["verzo_correlation_id"] == eid) {
                return json_reply(
                    417,
                    &error_body(
                        "UniqueValidationError",
                        Some("Verzo Correlation ID must be unique"),
                    ),
                );
            }
            // Required By is a Purchase Order rule; a Purchase Invoice has none.
            if *doctype == "Purchase Order"
                && doc["items"]
                    .as_array()
                    .is_some_and(|i| i.iter().any(|l| l["schedule_date"].is_null()))
            {
                return json_reply(
                    417,
                    &error_body("ValidationError", Some("Please enter the Required By.")),
                );
            }
            s.inserted += 1;
            let name = format!("PUR-ORD-2026-9{:04}", s.inserted);
            doc["name"] = json!(name);
            doc["docstatus"] = json!(0);
            // A Purchase Invoice / Sales Order reads back its untaxed total (`net_total`, exact for
            // the WF-13 / WF-16 / WF-22 tests); a Purchase Order keeps the L-run shape.
            doc["net_total"] = if matches!(
                *doctype,
                "Purchase Invoice" | "Sales Order" | "Sales Invoice"
            ) {
                let d = |v: &Value| {
                    v.to_string()
                        .trim_matches('"')
                        .parse::<rust_decimal::Decimal>()
                };
                let total: rust_decimal::Decimal = doc["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|l| d(&l["qty"]).unwrap_or_default() * d(&l["rate"]).unwrap_or_default())
                    .sum();
                serde_json::from_str(&total.normalize().to_string()).unwrap_or_default()
            } else {
                json!(0.0)
            };
            doc["total_taxes_and_charges"] = json!(0.0);
            if let Some(items) = doc["items"].as_array_mut() {
                for (i, l) in items.iter_mut().enumerate() {
                    l["name"] = json!(format!("row{i}hash00"));
                }
            }
            s.docs
                .entry((*doctype).to_owned())
                .or_default()
                .push(doc.clone());
            json_reply(200, &json!({"data": doc}))
        }
        ("POST", ["api", "resource", doctype, name]) => {
            let run = query_map(&body).get("run_method").cloned();
            if let Some(exc) = s.refuse_submit.take() {
                return json_reply(417, &error_body(&exc, Some("Not allowed to submit")));
            }
            let doc = s
                .docs
                .get_mut(*doctype)
                .and_then(|v| v.iter_mut().find(|d| d["name"] == *name));
            match (run.as_deref(), doc) {
                (Some("submit"), Some(d)) => {
                    d["docstatus"] = json!(1);
                    json_reply(200, &json!({"data": d.clone()}))
                }
                (Some("cancel"), Some(d)) => {
                    d["docstatus"] = json!(2);
                    json_reply(200, &json!({"data": d.clone()}))
                }
                _ => error(json_wanted, 404, "DoesNotExistError", None),
            }
        }
        ("GET", ["api", "resource", doctype]) => {
            let start: usize = query
                .get("limit_start")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let len: usize = query
                .get("limit_page_length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(20);
            let filters: Value = query
                .get("filters")
                .and_then(|f| serde_json::from_str(f).ok())
                .unwrap_or_default();
            let mut all: Vec<Value> = s
                .docs
                .get(*doctype)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| keep(d, &filters))
                .collect();
            if let Some(o) = query.get("order_by") {
                order(&mut all, o);
            }
            let len = if len == 0 { all.len() } else { len };
            let rows: Vec<Value> = all.into_iter().skip(start).take(len).collect();
            json_reply(200, &json!({"data": rows}))
        }
        ("GET", ["api", "resource", doctype, name]) => {
            let found = s
                .docs
                .get(*doctype)
                .and_then(|v| v.iter().find(|d| d["name"] == *name).cloned());
            match found {
                Some(d) => json_reply(200, &json!({"data": d})),
                None => error(
                    json_wanted,
                    404,
                    "DoesNotExistError",
                    Some(&format!("{doctype} {name} not found")),
                ),
            }
        }
        _ => error(json_wanted, 404, "DoesNotExistError", None),
    }
}

/// Start the fake with the seed documents; returns its base url and state.
pub async fn start() -> (String, Shared) {
    let z: Shared = Arc::new(Mutex::new(State {
        docs: seed(),
        ..State::default()
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = z.clone();
    let app = Router::new().fallback(move |req: Request<Body>| handle(state.clone(), req));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, z)
}

/// A client on the fake with the secret in memory.
pub fn client(base: &str) -> Client {
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    Client::new(outbound, base, API_KEY, COMPANY, Some(API_SECRET))
        .tuned(Duration::from_secs(2), 100)
}

/// Requests seen.
pub fn calls(z: &Shared) -> Vec<Seen> {
    z.lock().unwrap().seen.clone()
}
