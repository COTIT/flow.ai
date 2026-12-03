//! Test-only Odoo, NetSuite, Zoho Inventory and ERPNext item endpoints on one 127.0.0.1 server,
//! shaped after the documented contracts (facts R5 G7): Odoo JSON-2 `product.template`
//! `search_read` / `create` / `read`; NetSuite token, `inventoryItem` `q=… IS "…"`, POST 204 +
//! Location, GET; Zoho refresh grant, `GET /items?sku=`, `POST /items`, `GET /items/{id}`; ERPNext
//! `GET /api/resource/Item/{code}`, insert (duplicate code → 409 `DuplicateEntryError`). Every
//! create is counted per ERP; one-shot create failures can be scripted.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, Response},
};
use serde_json::{Value, json};

use super::erp::Client;
use crate::{
    integrations::providers::{erpnext, netsuite, odoo, zoho},
    outbound::Outbound,
};

const NS_KEY: &str = include_str!("../../../tests/fixtures/netsuite_es256_test_key.pem");
const NS_ITEMS: &str = "/services/rest/record/v1/inventoryItem";
const ZOHO_ITEMS: &str = "/inventory/v1/items";
const ERPN_ITEMS: &str = "/api/resource/Item";

/// One stored item.
#[derive(Clone, Debug)]
pub struct Stored {
    pub erp: &'static str,
    pub id: i64,
    pub code: String,
    pub external_id: Option<String>,
}

#[derive(Default)]
pub struct State {
    pub items: Vec<Stored>,
    /// Creates received per ERP (`odoo`, `netsuite`, `zoho`, `erpnext`).
    pub posts: HashMap<&'static str, usize>,
    /// Next create of that ERP answers this status (and stores nothing).
    pub fail_next: HashMap<&'static str, u16>,
    next: i64,
}

pub type Shared = Arc<Mutex<State>>;

/// Creates `erp` received.
pub fn posts(s: &Shared, erp: &str) -> usize {
    s.lock().unwrap().posts.get(erp).copied().unwrap_or(0)
}

/// An item already in `erp` (made by hand); returns its id.
pub fn seed(s: &Shared, erp: &'static str, code: &str) -> i64 {
    let mut d = s.lock().unwrap();
    d.next += 1;
    let id = 40 + d.next;
    d.items.push(Stored {
        erp,
        id,
        code: code.to_owned(),
        external_id: None,
    });
    id
}

fn reply(status: u16, v: &Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(v.to_string()))
        .unwrap()
}

/// `itemId IS "x"` / `externalId IS "x"` from a NetSuite `q` (spaces and quotes escaped).
fn ns_filter(query: &str) -> Option<(String, String)> {
    let q = query
        .strip_prefix("q=")?
        .replace("%20", " ")
        .replace("%22", "\"");
    let (field, rest) = q.split_once(" IS ")?;
    Some((field.to_owned(), rest.trim_matches('"').to_owned()))
}

/// Store a create unless scripted to fail; `Err(status)` when it fails.
fn create(s: &Shared, erp: &'static str, code: &str, eid: Option<String>) -> Result<i64, u16> {
    let mut d = s.lock().unwrap();
    *d.posts.entry(erp).or_default() += 1;
    if let Some(status) = d.fail_next.remove(erp) {
        return Err(status);
    }
    d.next += 1;
    let id = 40 + d.next;
    d.items.push(Stored {
        erp,
        id,
        code: code.to_owned(),
        external_id: eid,
    });
    Ok(id)
}

fn find(s: &Shared, erp: &str, f: impl Fn(&Stored) -> bool) -> Vec<Stored> {
    s.lock()
        .unwrap()
        .items
        .iter()
        .filter(|i| i.erp == erp && f(i))
        .cloned()
        .collect()
}

fn odoo_row(i: &Stored) -> Value {
    json!({"id": i.id, "default_code": i.code, "product_variant_id": [i.id + 1000, i.code],
           "uom_id": [1, "Units"]})
}

async fn handle(s: Shared, base: String, req: Request<Body>) -> Response<Body> {
    let method = req.method().as_str().to_owned();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    let body: Value = to_bytes(req.into_body(), 1 << 20)
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if path == "/services/rest/auth/oauth2/v1/token" {
        return reply(
            200,
            &json!({"access_token": "tok", "expires_in": 3600, "token_type": "bearer"}),
        );
    }
    if path == "/oauth/v2/token" {
        return reply(
            200,
            &json!({"access_token": "ztok", "api_domain": base, "token_type": "Bearer", "expires_in": 3600}),
        );
    }
    // Odoo JSON-2.
    if let Some(m) = path.strip_prefix("/json/2/product.template/") {
        return match m {
            "search_read" => {
                let code = body["domain"][0][2].as_str().unwrap_or_default().to_owned();
                let rows: Vec<Value> = find(&s, "odoo", |i| i.code == code)
                    .iter()
                    .map(odoo_row)
                    .collect();
                reply(200, &json!(rows))
            }
            "create" => {
                let code = body["vals_list"][0]["default_code"]
                    .as_str()
                    .unwrap_or_default();
                match create(&s, "odoo", code, None) {
                    Ok(id) => reply(200, &json!([id])),
                    Err(st) => reply(
                        st,
                        &json!({"name": "odoo.exceptions.ValidationError", "message": "Refused"}),
                    ),
                }
            }
            "read" => {
                let id = body["ids"][0].as_i64().unwrap_or_default();
                let rows: Vec<Value> = find(&s, "odoo", |i| i.id == id)
                    .iter()
                    .map(odoo_row)
                    .collect();
                reply(200, &json!(rows))
            }
            _ => reply(404, &Value::Null),
        };
    }
    // NetSuite REST.
    if let Some(rest) = path.strip_prefix(NS_ITEMS) {
        return match (method.as_str(), rest) {
            ("GET", "") => {
                let Some((field, value)) = ns_filter(&query) else {
                    return reply(400, &Value::Null);
                };
                let hits = find(&s, "netsuite", |i| match field.as_str() {
                    "externalId" => i.external_id.as_deref() == Some(value.as_str()),
                    _ => i.code == value,
                });
                let items: Vec<Value> = hits
                    .iter()
                    .map(|i| json!({"id": i.id.to_string(), "links": []}))
                    .collect();
                reply(200, &json!({"items": items, "totalResults": items.len()}))
            }
            ("POST", "") => {
                let code = body["itemId"].as_str().unwrap_or_default();
                let eid = body["externalId"].as_str().map(str::to_owned);
                match create(&s, "netsuite", code, eid) {
                    Ok(id) => Response::builder()
                        .status(204)
                        .header("location", format!("{base}{NS_ITEMS}/{id}"))
                        .body(Body::empty())
                        .unwrap(),
                    Err(st) => reply(
                        st,
                        &json!({"title": "Bad Request", "status": st,
                                "o:errorDetails": [{"detail": "Invalid field value.", "o:errorCode": "INVALID_VALUE"}]}),
                    ),
                }
            }
            ("GET", id) => {
                let id: i64 = id.trim_start_matches('/').parse().unwrap_or_default();
                match find(&s, "netsuite", |i| i.id == id).first() {
                    Some(i) => reply(
                        200,
                        &json!({"id": i.id.to_string(), "itemId": i.code, "externalId": i.external_id}),
                    ),
                    None => reply(
                        404,
                        &json!({"o:errorDetails": [{"detail": "Record does not exist.", "o:errorCode": "NONEXISTENT_ID"}]}),
                    ),
                }
            }
            _ => reply(405, &Value::Null),
        };
    }
    // Zoho Inventory.
    if let Some(rest) = path.strip_prefix(ZOHO_ITEMS) {
        let z = |i: &Stored| json!({"item_id": i.id.to_string(), "sku": i.code, "unit": "pcs"});
        return match (method.as_str(), rest) {
            ("GET", "") => {
                let sku = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("sku="))
                    .unwrap_or_default()
                    .replace("%20", " ");
                let rows: Vec<Value> = find(&s, "zoho", |i| i.code == sku).iter().map(z).collect();
                reply(
                    200,
                    &json!({"code": 0, "message": "success", "items": rows}),
                )
            }
            ("POST", "") => {
                let code = body["sku"].as_str().unwrap_or_default();
                match create(&s, "zoho", code, None) {
                    Ok(id) => reply(
                        201,
                        &json!({"code": 0, "message": "The item has been added.",
                                "item": {"item_id": id.to_string(), "sku": code, "name": body["name"]}}),
                    ),
                    Err(st) => reply(
                        st,
                        &json!({"code": 1001, "message": "Item with this SKU already exists."}),
                    ),
                }
            }
            ("GET", id) => {
                let id: i64 = id.trim_start_matches('/').parse().unwrap_or_default();
                match find(&s, "zoho", |i| i.id == id).first() {
                    Some(i) => reply(200, &json!({"code": 0, "item": z(i)})),
                    None => reply(
                        404,
                        &json!({"code": 1002, "message": "Item does not exist."}),
                    ),
                }
            }
            _ => reply(405, &Value::Null),
        };
    }
    // ERPNext v1.
    if let Some(rest) = path.strip_prefix(ERPN_ITEMS) {
        let doc = |i: &Stored| json!({"name": i.code, "item_code": i.code, "stock_uom": "Nos"});
        let missing = || {
            reply(
                404,
                &json!({"exc_type": "DoesNotExistError", "_server_messages": "[\"{\\\"message\\\": \\\"Item not found\\\"}\"]"}),
            )
        };
        return match (method.as_str(), rest) {
            ("POST", "") => {
                let code = body["item_code"].as_str().unwrap_or_default().to_owned();
                if !find(&s, "erpnext", |i| i.code == code).is_empty() {
                    *s.lock().unwrap().posts.entry("erpnext").or_default() += 1;
                    return reply(409, &json!({"exc_type": "DuplicateEntryError"}));
                }
                match create(&s, "erpnext", &code, None) {
                    Ok(_) => reply(
                        200,
                        &json!({"data": {"name": code, "item_code": code, "stock_uom": body["stock_uom"]}}),
                    ),
                    Err(st) => reply(st, &json!({"exc_type": "ValidationError"})),
                }
            }
            ("GET", name) => {
                let name = name.trim_start_matches('/').replace("%20", " ");
                match find(&s, "erpnext", |i| i.code == name).first() {
                    Some(i) => reply(200, &json!({"data": doc(i)})),
                    None => missing(),
                }
            }
            _ => reply(405, &Value::Null),
        };
    }
    reply(404, &Value::Null)
}

/// Start the fake; returns one client per ERP and the shared state.
pub async fn start() -> (Clients, Shared) {
    let s: Shared = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (state, b) = (s.clone(), base.clone());
    let app =
        Router::new().fallback(move |req: Request<Body>| handle(state.clone(), b.clone(), req));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (Clients { base }, s)
}

/// Builds clients on the fake (each call a fresh client, like a second worker).
pub struct Clients {
    pub base: String,
}

impl Clients {
    fn outbound() -> Outbound {
        Outbound::new(&["127.0.0.1".to_owned()]).unwrap()
    }

    pub fn odoo(&self) -> Client {
        Client::Odoo(odoo::Client::with_key(
            Self::outbound(),
            self.base.clone(),
            None,
            "fake-key",
            Duration::from_secs(2),
        ))
    }

    pub fn netsuite(&self) -> Client {
        Client::NetSuite(
            netsuite::Client::with_pem(
                Self::outbound(),
                &self.base,
                "client-1",
                "cert-1",
                NS_KEY.to_owned(),
            )
            .with_timeout(Duration::from_secs(2)),
        )
    }

    pub fn zoho(&self) -> Client {
        Client::Zoho(zoho::fake::client(&self.base))
    }

    pub fn erpnext(&self) -> Client {
        Client::ErpNext(erpnext::fake::client(&self.base))
    }
}
