//! Test-only NetSuite on 127.0.0.1 for WF-07, copied from the documented shapes only: token,
//! `salesOrder` collection (`q`, `limit`, `offset`; items carry ids, N2/R2-N8), `salesOrder/{id}`
//! with the `item` sublist (R2-N7 line fields), `POST salesOrder/{id}/!transform/invoice` → 204 +
//! Location (ops pack §0), `invoice?q=externalId IS "…"`. Logs every request with its method.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, Response},
};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::{integrations::providers::netsuite::Client, outbound::Outbound};

const KEY: &str = include_str!("../../../tests/fixtures/netsuite_es256_test_key.pem");
const TOKEN_PATH: &str = "/services/rest/auth/oauth2/v1/token";
const RECORD: &str = "/services/rest/record/v1";

/// One sales order: lines `(quantity, quantityFulfilled, quantityBilled)` as JSON number text.
#[derive(Clone, Debug)]
pub struct Order {
    pub total: &'static str,
    pub last_modified: String,
    pub lines: Vec<(&'static str, &'static str, &'static str)>,
}

#[derive(Default)]
pub struct State {
    pub orders: BTreeMap<String, Order>,
    /// Created invoices: id → externalId.
    pub invoices: Vec<(String, String)>,
    /// `(method, uri)` of every request but token calls.
    pub seen: Vec<(String, String)>,
    /// One-shot replies for the next transform POSTs: status (0 = hang past the timeout).
    pub transform_replies: VecDeque<u16>,
    /// Hold every transform POST until notified (concurrency tests).
    pub hold: Option<Arc<Notify>>,
}

pub type Shared = Arc<Mutex<State>>;

fn reply(status: u16, location: Option<String>, body: &Value) -> Response<Body> {
    let mut b = Response::builder().status(status);
    if let Some(l) = location {
        b = b.header("Location", l);
    }
    let body = if body.is_null() {
        Body::empty()
    } else {
        Body::from(body.to_string())
    };
    b.body(body).unwrap()
}

fn num(t: &str) -> Value {
    serde_json::from_str(t).unwrap()
}

/// POSTs seen (transforms).
pub fn posts(ns: &Shared) -> usize {
    ns.lock()
        .unwrap()
        .seen
        .iter()
        .filter(|(m, _)| m == "POST")
        .count()
}

async fn handle(ns: Shared, base: String, req: Request<Body>) -> Response<Body> {
    let method = req.method().to_string();
    let uri = req.uri().to_string();
    let path = req.uri().path().to_owned();
    let body =
        String::from_utf8(to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    if path == TOKEN_PATH {
        return reply(
            200,
            None,
            &json!({"access_token": "tok", "expires_in": 3600, "token_type": "bearer"}),
        );
    }
    ns.lock().unwrap().seen.push((method.clone(), uri.clone()));
    let so = format!("{RECORD}/salesOrder");
    match method.as_str() {
        "GET" if path == so => {
            let s = ns.lock().unwrap();
            let items: Vec<Value> = s
                .orders
                .keys()
                .map(|id| json!({"id": id, "links": []}))
                .collect();
            reply(
                200,
                None,
                &json!({"items": items, "count": items.len(), "hasMore": false, "offset": 0, "totalResults": items.len()}),
            )
        }
        "GET" if path.starts_with(&format!("{so}/")) => {
            let id = path.rsplit('/').next().unwrap();
            let s = ns.lock().unwrap();
            match s.orders.get(id) {
                Some(o) => {
                    let items: Vec<Value> = o
                        .lines
                        .iter()
                        .enumerate()
                        .map(|(i, (q, f, b))| {
                            json!({"line": i + 1, "quantity": num(q), "quantityFulfilled": num(f),
                                                     "quantityBilled": num(b), "isClosed": false})
                        })
                        .collect();
                    reply(
                        200,
                        None,
                        &json!({"id": id, "tranId": format!("SO{id}"), "total": num(o.total),
                        "currency": {"id": "1", "refName": "EUR"}, "lastModifiedDate": o.last_modified,
                        "item": {"items": items, "count": items.len(), "hasMore": false}}),
                    )
                }
                None => reply(
                    404,
                    None,
                    &json!({"title": "Not Found", "status": 404,
                    "o:errorDetails": [{"detail": "Record does not exist.", "o:errorCode": "NONEXISTENT_ID"}]}),
                ),
            }
        }
        "POST" if path.ends_with("/!transform/invoice") => {
            let (hold, next) = {
                let mut s = ns.lock().unwrap();
                (s.hold.clone(), s.transform_replies.pop_front())
            };
            if let Some(h) = hold {
                h.notified().await;
            }
            let eid = serde_json::from_str::<Value>(&body).unwrap()["externalId"]
                .as_str()
                .unwrap()
                .to_owned();
            let id = {
                let mut s = ns.lock().unwrap();
                let id = (800 + s.invoices.len()).to_string();
                s.invoices.push((id.clone(), eid));
                id
            };
            match next {
                // Created, but the answer never arrives in time.
                Some(0) => {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    reply(
                        204,
                        Some(format!("{base}{RECORD}/invoice/{id}")),
                        &Value::Null,
                    )
                }
                Some(s) if s >= 500 => reply(s, None, &json!({"title": "Error", "status": s})),
                _ => reply(
                    204,
                    Some(format!("{base}{RECORD}/invoice/{id}")),
                    &Value::Null,
                ),
            }
        }
        "GET" if path == format!("{RECORD}/invoice") => {
            let wanted = uri.split("%22").nth(1).unwrap_or_default().to_owned();
            let s = ns.lock().unwrap();
            let items: Vec<Value> = s
                .invoices
                .iter()
                .filter(|(_, e)| *e == wanted)
                .map(|(id, _)| json!({"id": id, "links": []}))
                .collect();
            reply(
                200,
                None,
                &json!({"items": items, "count": items.len(), "hasMore": false, "totalResults": items.len()}),
            )
        }
        _ => panic!("fake netsuite wf07: unexpected {method} {uri}"),
    }
}

/// Start the fake; the client times out after 1 s.
pub async fn start() -> (Client, Shared, String) {
    let ns: Shared = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (state, b) = (ns.clone(), base.clone());
    let app =
        Router::new().fallback(move |req: Request<Body>| handle(state.clone(), b.clone(), req));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (client(&base), ns, base)
}

/// Another client on the same fake (another worker).
pub fn client(base: &str) -> Client {
    Client::with_pem(
        Outbound::new(&["127.0.0.1".to_owned()]).unwrap(),
        base,
        "client-1",
        "cert-1",
        KEY.to_owned(),
    )
    .with_timeout(Duration::from_millis(1000))
}
