//! Test-only Zoho Inventory on 127.0.0.1: refresh-token grant and `/inventory/v1` list reads
//! with bodies copied from facts zoho-inventory.md (§0, §4, §5, §11, §17). One-shot scripted replies
//! for adversarial cases; every request logged. GUESSED (not in any Zoho page, listed under
//! Z-L9): the 401 body and the token-refusal body. The client must never depend on them.
//! `POST /purchaseorders` answers the ZI/purchaseorders 201 example shape and stores the order.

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

use super::{Client, SecretSource, dc::Endpoints};
use crate::{modules::auth::token::PlainSecret, outbound::Outbound};

pub const CLIENT_ID: &str = "1000.SELFCLIENTID";
pub const CLIENT_SECRET: &str = "zoho-client-SECRET-123";
pub const REFRESH: &str = "1000.refresh-TOKEN-456";
/// ZI/organizations example id.
pub const ORG: &str = "10229182";

/// A request the fake saw.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: String,
    pub auth: Option<String>,
    pub body: String,
}

#[derive(Default)]
pub struct State {
    pub seen: Vec<Seen>,
    /// Next token answers, status + body (else the documented success).
    pub token_replies: VecDeque<(u16, Value)>,
    /// Next API answers, status + body (else the store).
    pub api_replies: VecDeque<(u16, Value)>,
    /// `api_domain` the token reply names (default: this fake).
    pub api_domain: Option<String>,
    /// `expires_in` of issued tokens (default 3600).
    pub expires_in: Option<u64>,
    /// Delay before a token answer (single-flight test).
    pub token_delay: Option<Duration>,
    pub tokens_issued: u32,
    current: Option<String>,
    /// Rows per list module (`purchaseorders`, `bills`, …); default one doc example row.
    pub lists: HashMap<String, Vec<Value>>,
    /// List modules whose pages say `has_more_page: true` with no rows.
    pub hollow: Vec<String>,
    /// GET-one replies by path after `/inventory/v1/` (e.g. `purchaseorders/7`): the whole body.
    pub records: HashMap<String, Value>,
    /// `GET /itemdetails` rows by item id (ZI/items "Bulk fetch item details" example shape).
    pub item_details: HashMap<String, Value>,
    /// How the next PO creates are answered (default `Create::Store`).
    pub creates: VecDeque<Create>,
    /// `currency_id` a created PO reads back with (Zoho takes the vendor's; default doc example).
    pub po_currency: Option<String>,
    /// POs created so far (ids count up from the doc example id).
    pub created: u64,
}

/// Answer to one `POST /purchaseorders`.
pub enum Create {
    /// Store, 201 with the doc reply shape.
    Store,
    /// Store, then answer this status (e.g. 500): committed but the reply says otherwise.
    StoreThen(u16),
    /// Store, then hold the reply this long (the client times out).
    StoreThenHang(Duration),
    /// Store nothing, answer this status and body.
    Refuse(u16, Value),
}

/// Body of a GET-one reply: `{"code": 0, "message": "success", <node>: record}`.
pub fn one(node: &str, record: Value) -> Value {
    json!({"code": 0, "message": "success", node: record})
}

pub type Shared = Arc<Mutex<State>>;

/// ZI/organizations list example row (facts §5).
pub fn org_row() -> Value {
    json!({"organization_id": ORG, "name": "Zillium Inc", "contact_name": "John Smith",
        "email": "johnsmith@zilliuminc.com", "is_default_org": false, "plan_type": 130,
        "plan_name": "PROFESSIONAL", "plan_period": "Monthly", "language_code": "en",
        "fiscal_year_start_month": 0, "account_created_date": "2016-02-18", "time_zone": "PST",
        "is_org_active": true, "currency_id": "982000000000190", "currency_code": "USD",
        "currency_symbol": "$", "currency_format": "###,##0.00", "price_precision": 2})
}

/// One doc example row per list (YML list schemas, facts §17).
fn example(module: &str) -> Value {
    match module {
        "purchaseorders" => json!({"purchaseorder_id": 4815000000044972u64,
            "vendor_id": 4815000000044080u64, "vendor_name": "Molly",
            "status": "Partially_Received", "purchaseorder_number": "PO-00002",
            "date": "2015-05-28", "currency_code": "USD", "price_precision": 2, "total": 350,
            "last_modified_time": "2015-05-28T00:00:00.000Z"}),
        "bills" => json!({"bill_id": 4815000000045067u64,
            "purchaseorder_id": 4815000000044972u64, "status": "paid",
            "bill_number": "BL-00002", "total": 350, "balance": 100,
            "last_modified_time": "2015-05-29T00:00:00.000Z"}),
        "salesorders" => json!({"salesorder_id": 4815000000044895u64, "customer_name": "Molly",
            "customer_id": 4815000000044080u64, "status": "fulfilled",
            "salesorder_number": "SO-00003", "reference_number": "REF-S-00003",
            "date": "2015-05-28", "shipment_date": "2015-06-02", "quantity": 2,
            "quantity_invoiced": 2, "quantity_packed": 2, "quantity_shipped": 2,
            "currency_code": "USD", "total": 350, "last_modified_time": "2015-05-28T00:00:00.000Z"}),
        "items" => json!({"item_id": 4815000000044208u64, "name": "Bags-small", "status": "active",
            "unit": "qty", "rate": 6, "reorder_level": 5,
            "last_modified_time": "2015-05-28T00:00:00.000Z"}),
        _ => json!({"receive_id": 4815000000045035u64, "receive_number": "PR-00002",
            "purchaseorder_id": 4815000000044972u64, "date": "2015-05-28"}),
    }
}

fn reply(status: u16, body: &Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("Content-Type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn query_map(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (dec(k), dec(v)))
        .collect()
}

fn dec(s: &str) -> String {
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

async fn handle(z: Shared, base: String, req: Request<Body>) -> Response<Body> {
    let method = req.method().to_string();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    let auth = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body =
        String::from_utf8(to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    z.lock().unwrap().seen.push(Seen {
        method: method.clone(),
        path: path.clone(),
        query: query.clone(),
        auth: auth.clone(),
        body: body.clone(),
    });
    if method == "POST" && path == "/oauth/v2/token" {
        let delay = z.lock().unwrap().token_delay;
        if let Some(d) = delay {
            tokio::time::sleep(d).await;
        }
        return token(&z, &base, &body);
    }
    if method == "POST" && path == "/inventory/v1/purchaseorders" {
        return create_po(&z, auth.as_deref(), &query, &body).await;
    }
    if method != "GET" {
        return reply(405, &json!({"message": "Method Not Allowed"}));
    }
    let scripted = z.lock().unwrap().api_replies.pop_front();
    if let Some((status, body)) = scripted {
        return reply(status, &body);
    }
    let s = z.lock().unwrap();
    let expected = s.current.as_ref().map(|t| format!("Zoho-oauthtoken {t}"));
    if auth.is_none() || auth != expected {
        // GUESSED body (Z-L9): only the 401 status is documented.
        return reply(401, &json!({"message": "Unauthorized (Invalid AuthToken)"}));
    }
    let q = query_map(&query);
    let module = path.trim_start_matches("/inventory/v1/").to_owned();
    match module.as_str() {
        "organizations" => reply(
            200,
            &json!({"code": 0, "message": "success", "organizations": [org_row()]}),
        ),
        "purchaseorders" | "bills" | "purchasereceives" | "salesorders" | "items" | "contacts"
        | "invoices" | "packages" => {
            let page: usize = q.get("page").and_then(|p| p.parse().ok()).unwrap_or(1);
            let per: usize = q
                .get("per_page")
                .and_then(|p| p.parse().ok())
                .unwrap_or(200);
            if s.hollow.contains(&module) {
                let ctx = json!({"page": page, "per_page": per, "has_more_page": true});
                return reply(
                    200,
                    &json!({"code": 0, "message": "success", module: [], "page_context": ctx}),
                );
            }
            let all = s
                .lists
                .get(&module)
                .cloned()
                .unwrap_or_else(|| vec![example(&module)]);
            let rows: Vec<Value> = all
                .iter()
                .skip((page - 1) * per)
                .take(per)
                .cloned()
                .collect();
            let more = page * per < all.len();
            let ctx = json!({"page": page, "per_page": per, "has_more_page": more});
            reply(
                200,
                &json!({"code": 0, "message": "success", module: rows, "page_context": ctx}),
            )
        }
        // GUESSED (Z-L17): unknown ids are left out of `items`, not an error.
        "itemdetails" => {
            let rows: Vec<Value> = q
                .get("item_ids")
                .map(|ids| {
                    ids.split(',')
                        .filter_map(|i| s.item_details.get(i).cloned())
                        .collect()
                })
                .unwrap_or_default();
            reply(
                200,
                &json!({"code": 0, "message": "success", "items": rows}),
            )
        }
        m => match s.records.get(m) {
            Some(body) => reply(200, body),
            None => reply(404, &json!({"message": "URL Not Found"})),
        },
    }
}

/// ZI/purchaseorders "Create": 201 `{"code":0,"message":"success","purchase_order":{…}}`. The
/// stored PO carries the sent fields plus id, number, `currency_id`, `sub_total`, `tax_total` 0.
async fn create_po(z: &Shared, auth: Option<&str>, query: &str, body: &str) -> Response<Body> {
    let mode = {
        let mut s = z.lock().unwrap();
        if let Some((status, b)) = s.api_replies.pop_front() {
            return reply(status, &b);
        }
        let expected = s.current.as_ref().map(|t| format!("Zoho-oauthtoken {t}"));
        if auth.is_none() || auth.map(str::to_owned) != expected {
            return reply(401, &json!({"message": "Unauthorized (Invalid AuthToken)"}));
        }
        if query_map(query)
            .get("ignore_auto_number_generation")
            .map(String::as_str)
            != Some("true")
        {
            return reply(
                400,
                &json!({"code": 4, "message": "number generation not ignored"}),
            );
        }
        let mode = s.creates.pop_front().unwrap_or(Create::Store);
        if let Create::Refuse(status, b) = &mode {
            return reply(*status, b);
        }
        s.created += 1;
        let id = 4815000000044972u64 + s.created;
        let mut po: Value = serde_json::from_str(body).unwrap();
        let mut sub = rust_decimal::Decimal::ZERO;
        for (n, l) in po["line_items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let q: rust_decimal::Decimal = l["quantity"].to_string().parse().unwrap();
            let r: rust_decimal::Decimal = l["purchase_rate"].to_string().parse().unwrap();
            sub += q * r;
            l["line_item_id"] = json!(id * 10 + n as u64);
        }
        po["purchaseorder_id"] = json!(id);
        po["status"] = json!("draft");
        po["currency_id"] = json!(
            s.po_currency
                .clone()
                .unwrap_or_else(|| "982000000000190".into())
        );
        po["sub_total"] = serde_json::from_str(&sub.to_string()).unwrap();
        po["tax_total"] = json!(0);
        let row = json!({"purchaseorder_id": id, "purchaseorder_number": po["purchaseorder_number"],
            "status": "draft", "vendor_id": po["vendor_id"]});
        s.lists
            .entry("purchaseorders".into())
            .or_default()
            .push(row);
        s.records.insert(
            format!("purchaseorders/{id}"),
            one("purchase_order", po.clone()),
        );
        match mode {
            Create::StoreThen(status) => return reply(status, &json!({"message": "Server error"})),
            Create::StoreThenHang(d) => Err(d),
            _ => Ok(po),
        }
    };
    match mode {
        Ok(po) => reply(
            201,
            &json!({"code": 0, "message": "Purchase Order has been created.", "purchase_order": po}),
        ),
        Err(d) => {
            tokio::time::sleep(d).await;
            reply(504, &json!({"message": "late"}))
        }
    }
}

/// ZA/self-client token reply: `access_token`, `api_domain`, `token_type`, `expires_in`.
fn token(z: &Shared, base: &str, body: &str) -> Response<Body> {
    let mut s = z.lock().unwrap();
    if let Some((status, body)) = s.token_replies.pop_front() {
        return reply(status, &body);
    }
    let form = query_map(body);
    let ok = form.get("grant_type").map(String::as_str) == Some("refresh_token")
        && form.get("client_id").map(String::as_str) == Some(CLIENT_ID)
        && form.get("client_secret").map(String::as_str) == Some(CLIENT_SECRET)
        && form.get("refresh_token").map(String::as_str) == Some(REFRESH);
    if !ok {
        // GUESSED body (Z-L9; token side Z-L2): only "refused" is known, not its shape.
        return reply(400, &json!({"error": "invalid_client"}));
    }
    s.tokens_issued += 1;
    let tok = format!("1000.access-{}", s.tokens_issued);
    s.current = Some(tok.clone());
    let domain = s.api_domain.clone().unwrap_or_else(|| base.to_owned());
    reply(
        200,
        &json!({"access_token": tok, "api_domain": domain, "token_type": "Bearer",
                "expires_in": s.expires_in.unwrap_or(3600)}),
    )
}

/// Start the fake; returns its base url and state.
pub async fn start() -> (String, Shared) {
    let z: Shared = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (state, b) = (z.clone(), base.clone());
    let app =
        Router::new().fallback(move |req: Request<Body>| handle(state.clone(), b.clone(), req));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, z)
}

/// The secret blob a user saves (`oauth_refresh`).
pub fn secret_blob() -> String {
    json!({"client_secret": CLIENT_SECRET, "refresh_token": REFRESH}).to_string()
}

/// A client on the fake with the secret in memory.
pub fn client(base: &str) -> Client {
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    Client::new(
        outbound,
        Endpoints {
            api: base.to_owned(),
            accounts: base.to_owned(),
        },
        ORG,
        CLIENT_ID,
        SecretSource::Plain(PlainSecret::new(secret_blob())),
    )
    .with_timeout(Duration::from_secs(2))
}

/// API requests seen (token calls excluded).
pub fn api_calls(z: &Shared) -> Vec<Seen> {
    z.lock()
        .unwrap()
        .seen
        .iter()
        .filter(|s| s.path.starts_with("/inventory/"))
        .cloned()
        .collect()
}
