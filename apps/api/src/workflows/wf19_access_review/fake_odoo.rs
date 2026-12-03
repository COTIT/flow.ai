//! Test-only Odoo on 127.0.0.1 for WF-19: `res.users` (with `group_ids`) and `res.groups` names.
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
    pub users: Vec<Value>,
    pub groups: Vec<Value>,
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
    let rows: Vec<Value> = match model.as_str() {
        "res.users" => db.users.clone(),
        "res.groups" => db.groups.clone(),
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
