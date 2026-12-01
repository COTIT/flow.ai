//! Test-only Odoo on 127.0.0.1 for WF-14: `res.partner` vendors, `res.partner.bank`,
//! `account.move` vendor bills of one company, `res.currency` names (facts R5 G5/G6, A-Q2).
//! Logs every call; answers only `search_read`.

use std::{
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

#[derive(Default)]
pub struct Db {
    pub partners: Vec<Value>,
    pub banks: Vec<Value>,
    pub bills: Vec<Value>,
    pub calls: Vec<(String, Value)>,
}

pub type Shared = Arc<Mutex<Db>>;

async fn handle(
    State(db): State<Shared>,
    Path((model, method)): Path<(String, String)>,
    body: String,
) -> (StatusCode, String) {
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    let mut db = db.lock().unwrap();
    db.calls.push((format!("{model}/{method}"), body.clone()));
    if method != "search_read" {
        return (
            StatusCode::FORBIDDEN,
            json!({"name": "AccessError"}).to_string(),
        );
    }
    let co = body["domain"]
        .as_array()
        .and_then(|d| d.iter().find(|c| c[0] == "company_id"))
        .map(|c| c[2].clone());
    let rows: Vec<Value> = match model.as_str() {
        "res.partner" => db.partners.clone(),
        "res.partner.bank" => db.banks.clone(),
        "account.move" => db
            .bills
            .iter()
            .filter(|b| co.as_ref().is_none_or(|c| b["company_id"][0] == *c))
            .cloned()
            .collect(),
        "res.currency" => vec![
            json!({"id": 1, "name": "KES"}),
            json!({"id": 2, "name": "USD"}),
        ],
        _ => vec![],
    };
    let offset = body["offset"].as_u64().unwrap_or(0) as usize;
    let limit = body["limit"].as_u64().unwrap_or(500) as usize;
    let page: Vec<Value> = rows.into_iter().skip(offset).take(limit).collect();
    (StatusCode::OK, Value::Array(page).to_string())
}

/// Start the fake.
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
