//! Test-only Odoo on 127.0.0.1 for WF-09: `account.move.line` `search_read` filtered by company,
//! partner, accounts, posted state and date (facts R5 G1), plus `res.currency` names. Logs every
//! call; answers only reads.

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

/// One posted or draft ledger line as Odoo stores it.
#[derive(Clone, Debug)]
pub struct Line {
    pub id: i64,
    pub company: i64,
    pub partner: i64,
    pub account: i64,
    pub state: &'static str,
    pub date: &'static str,
    pub currency: (i64, &'static str),
    pub amount_currency: &'static str,
    pub mv: &'static str,
    pub r#ref: &'static str,
}

#[derive(Default)]
pub struct Db {
    pub lines: Vec<Line>,
    pub calls: Vec<(String, Value)>,
    /// Reply status for the next `account.move.line` call (one shot).
    pub fail: Option<u16>,
}

pub type Shared = Arc<Mutex<Db>>;

fn cond<'a>(domain: &'a [Value], field: &str) -> Option<&'a Value> {
    domain.iter().find(|d| d[0] == field).map(|d| &d[2])
}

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
    let domain = body["domain"].as_array().cloned().unwrap_or_default();
    let rows: Vec<Value> = match model.as_str() {
        "account.move.line" => {
            if let Some(s) = db.fail.take() {
                return (StatusCode::from_u16(s).unwrap(), "{}".into());
            }
            // Partner and accounts filter only when asked (WF-12 reads a whole company).
            let accounts: Option<Vec<i64>> = cond(&domain, "account_id")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_i64).collect());
            let partner = cond(&domain, "partner_id").map(|p| p.as_i64());
            let until = cond(&domain, "date")
                .and_then(Value::as_str)
                .unwrap_or("9999");
            db.lines
                .iter()
                .filter(|l| {
                    Some(l.company) == cond(&domain, "company_id").and_then(Value::as_i64)
                        && partner.is_none_or(|p| p == Some(l.partner))
                        && accounts.as_ref().is_none_or(|a| a.contains(&l.account))
                        && l.state == "posted"
                        && l.date <= until
                })
                .map(|l| {
                    json!({"id": l.id, "account_id": [l.account, "IC"], "partner_id": [l.partner, "P"],
                           "balance": l.amount_currency, "amount_currency": l.amount_currency,
                           "currency_id": [l.currency.0, l.currency.1], "date": l.date,
                           "move_id": [l.id * 10, l.mv],
                           "ref": if l.r#ref.is_empty() { json!(false) } else { json!(l.r#ref) }})
                })
                .collect()
        }
        "res.currency" => db
            .lines
            .iter()
            .map(|l| json!({"id": l.currency.0, "name": l.currency.1}))
            .collect(),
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
