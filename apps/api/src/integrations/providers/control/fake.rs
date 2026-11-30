//! Test-only CONTROL 360 on 127.0.0.1. CONTROL has no public API docs, so bodies follow the
//! source classes cited in facts control-360.md: `LoginRequestController` (login),
//! `StockResource`, `OrderResource`/`ItemResource`, warehouses; paging per Laravel's paginator
//! (`data` + `meta`, UNVERIFIED C-L5); route fallback and `AccessToWorkspace` texts (facts §0).
//! One-shot scripted replies; every request logged.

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
use uuid::Uuid;

use super::{Client, TokenSource};
use crate::{modules::auth::token::PlainSecret, outbound::Outbound};

pub const EMAIL: &str = "verzo-bot@example.com";
pub const PASSWORD: &str = "control-PASSWORD-789";
pub const TOKEN: &str = "17|ctrlFakeTokenABC123";
/// The workspace the fake user belongs to.
pub const WS: &str = "6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b";

/// A request the fake saw.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: String,
    pub auth: Option<String>,
    pub accept: Option<String>,
    pub body: String,
}

#[derive(Default)]
pub struct State {
    pub seen: Vec<Seen>,
    /// Next answers, status + body (else the store).
    pub replies: VecDeque<(u16, Value)>,
    /// Rows per list path (`products/stocks`, `orders`, `warehouses`); default one example row.
    pub lists: HashMap<String, Vec<Value>>,
    /// List paths whose pages say there is more with no rows.
    pub hollow: Vec<String>,
    /// List paths that answer 403.
    pub forbidden: Vec<String>,
}

pub type Shared = Arc<Mutex<State>>;

/// Queue one reply.
pub fn script(z: &Shared, status: u16, body: Value) {
    z.lock().unwrap().replies.push_back((status, body));
}

/// `n` example rows at `path`.
pub fn rows(z: &Shared, path: &str, n: usize) {
    let rows = (0..n).map(|_| example(path)).collect();
    z.lock().unwrap().lists.insert(path.to_owned(), rows);
}

/// One row shaped like the resource class of `path` (facts §6, §7).
fn example(path: &str) -> Value {
    let id = Uuid::new_v4().to_string();
    match path {
        "products/stocks" => json!({"id": id, "stock_lvl": "12.00", "reserved": "3",
            "minimal_stock_level": 2, "maximum_stock_level": 10, "meta": null,
            "relationships": {}}),
        "orders" => json!({"id": id, "reference": "WEB-1001", "status": "partially_shipped",
            "items": [{"quantity": "4", "price": "12.5", "qty_shipped": "2", "qty_billed": "1"}],
            "last_updated_at": "2026-11-30T10:00:00.000000Z"}),
        _ => json!({"id": id, "name": "Main warehouse"}),
    }
}

fn reply(status: u16, body: &Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("Content-Type", "application/vnd.api+json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn query_map(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

async fn handle(z: Shared, req: Request<Body>) -> Response<Body> {
    let method = req.method().to_string();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    let header = |n: &str| {
        req.headers()
            .get(n)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let (auth, accept) = (header("authorization"), header("accept"));
    let body =
        String::from_utf8(to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    z.lock().unwrap().seen.push(Seen {
        method: method.clone(),
        path: path.clone(),
        query: query.clone(),
        auth: auth.clone(),
        accept,
        body: body.clone(),
    });
    if let Some((status, b)) = z.lock().unwrap().replies.pop_front() {
        return reply(status, &b);
    }
    if method == "POST" && path == "/v1/login" {
        let v: Value = serde_json::from_str(&body).unwrap_or_default();
        if v["email"] == EMAIL && v["password"] == PASSWORD {
            return reply(
                200,
                &json!({"data": {"access_token": TOKEN, "token_type": "Bearer",
                    "workspace_ids": [WS.to_uppercase()]}}),
            );
        }
        return reply(401, &json!({"data": {"message": "Invalid credentials"}}));
    }
    let not_found = json!({"message": "Page Not Found. If error persists, contact us"});
    let Some(rest) = path.strip_prefix("/v1/workspace/") else {
        return reply(404, &not_found);
    };
    let Some((ws, area)) = rest.split_once('/') else {
        return reply(404, &not_found);
    };
    if method != "GET" {
        return reply(405, &json!({"message": "Method Not Allowed"}));
    }
    if auth.as_deref() != Some(format!("Bearer {TOKEN}").as_str()) {
        return reply(401, &json!({"message": "Unauthenticated."}));
    }
    if Uuid::parse_str(ws).is_err() {
        return reply(400, &json!({"message": "Invalid workspace id"}));
    }
    let s = z.lock().unwrap();
    if !["warehouses", "products/stocks", "orders"].contains(&area) {
        return reply(404, &not_found);
    }
    if s.forbidden.iter().any(|f| f == area) {
        return reply(403, &json!({"message": "This action is unauthorized."}));
    }
    let q = query_map(&query);
    let all = s
        .lists
        .get(area)
        .cloned()
        .unwrap_or_else(|| vec![example(area)]);
    if let Some(limit) = q.get("limit").and_then(|l| l.parse::<usize>().ok()) {
        let rows: Vec<Value> = all.into_iter().take(limit).collect();
        return reply(200, &json!({"data": rows}));
    }
    let page: usize = q.get("page").and_then(|p| p.parse().ok()).unwrap_or(1);
    let size: usize = q
        .get("page_size")
        .and_then(|p| p.parse().ok())
        .unwrap_or(50)
        .min(100);
    let last = all.len().div_ceil(size).max(1);
    if s.hollow.iter().any(|h| h == area) {
        let meta = json!({"current_page": page, "last_page": page + 1, "per_page": size});
        return reply(200, &json!({"data": [], "meta": meta}));
    }
    let rows: Vec<Value> = all.iter().skip((page - 1) * size).take(size).cloned().collect();
    let meta = json!({"current_page": page, "last_page": last, "per_page": size,
        "total": all.len()});
    reply(200, &json!({"data": rows, "links": {}, "meta": meta}))
}

/// Start the fake; returns its base url and state.
pub async fn start() -> (String, Shared) {
    let z: Shared = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = z.clone();
    let app = Router::new().fallback(move |req: Request<Body>| handle(state.clone(), req));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, z)
}

/// A client on the fake: token in memory, no pacing gap, short timeout.
pub fn client(base: &str) -> Client {
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    Client::new(
        outbound,
        base,
        WS,
        TokenSource::Plain(PlainSecret::new(TOKEN.to_owned())),
    )
    .with_timeout(Duration::from_secs(2))
    .with_gap(Duration::ZERO)
}

/// Workspace API requests seen (login excluded).
pub fn api_calls(z: &Shared) -> Vec<Seen> {
    z.lock()
        .unwrap()
        .seen
        .iter()
        .filter(|s| s.path.starts_with("/v1/workspace/"))
        .cloned()
        .collect()
}
