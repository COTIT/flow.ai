//! WF-07 provider reads. Odoo: `search_read` only, fields as WF-05 reads them (R2-O6, R3-F2,
//! R2-O1, O1 `write_date` polling). Nothing is written.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{Cursor, ProviderError},
        fetch,
        providers::odoo,
        snapshot::{self, End, NewRecord},
    },
    workflows::wf05_report::read::{dec, m2o, odoo_ts, text},
};

/// `sale.order` fields (same list as WF-05's read; L11 covers them).
pub const ORDER_FIELDS: [&str; 6] = [
    "name",
    "currency_id",
    "amount_untaxed",
    "date_order",
    "state",
    "write_date",
];
/// `stock.picking` fields (same list as WF-05's read).
pub const PICKING_FIELDS: [&str; 5] = ["name", "sale_id", "date_done", "state", "write_date"];
/// Orders read per trigger poll.
pub const POLL_LIMIT: i64 = 100;

/// Confirmed Odoo sale orders changed at or after `after` (`state = 'sale'`, R2-O6), oldest
/// first. The caller skips what the cursor already covers.
pub async fn odoo_orders(c: &odoo::Client, after: &Cursor) -> Result<Vec<Value>, ProviderError> {
    let ts = after.ts.naive_utc().format("%Y-%m-%d %H:%M:%S").to_string();
    let rows = c
        .call(
            "sale.order",
            "search_read",
            json!({
                "domain": [["state", "=", "sale"], ["write_date", ">=", ts]],
                "fields": ORDER_FIELDS,
                "order": "write_date asc, id asc",
                "limit": POLL_LIMIT,
            }),
        )
        .await?;
    Ok(rows.as_array().cloned().unwrap_or_default())
}

/// The newest confirmed Odoo sale order (dry run).
pub async fn odoo_latest_order(c: &odoo::Client) -> Result<Option<Value>, ProviderError> {
    let rows = c
        .call(
            "sale.order",
            "search_read",
            json!({
                "domain": [["state", "=", "sale"]],
                "fields": ORDER_FIELDS,
                "order": "write_date desc, id desc",
                "limit": 1,
            }),
        )
        .await?;
    Ok(rows.as_array().and_then(|a| a.first()).cloned())
}

/// One order as the trigger step's output: id, name, untaxed amount (exact text), currency.
pub fn odoo_order_output(row: &Value) -> Option<(i64, Cursor, Value)> {
    let id = row["id"].as_i64()?;
    let ts = odoo_ts(&row["write_date"])?;
    let out = json!({
        "order_id": id.to_string(),
        "name": text(&row["name"]),
        "amount": dec(&row["amount_untaxed"]).map(|d| d.to_string()),
        "currency": row["currency_id"].get(1).and_then(Value::as_str),
    });
    Some((id, Cursor { ts, id }, out))
}

/// Result of a fulfilment read.
#[derive(Debug, Clone, Copy)]
pub struct Fulfilment {
    pub read_run_id: Uuid,
    pub done: i64,
    pub open: i64,
}

impl Fulfilment {
    /// Verified fulfilment: at least one delivery done, none still open (R2-O6: `state = 'done'`).
    pub fn met(&self) -> bool {
        self.done > 0 && self.open == 0
    }
}

/// Outgoing deliveries of one Odoo sale order into the snapshot (purpose `wf07_custom`), then
/// counted in SQL.
pub async fn odoo_fulfilment(
    db: &PgPool,
    ws: Uuid,
    connection: Uuid,
    c: &odoo::Client,
    order_id: i64,
) -> Result<Result<Fulfilment, ProviderError>, AppError> {
    let run = snapshot::start_run(db, ws, connection, super::WORKFLOW_KEY).await?;
    let read = async {
        let types = fetch::odoo_pages(
            c,
            "stock.picking.type",
            json!([["code", "=", "outgoing"]]),
            &["id"],
            "id asc",
            100,
        )
        .await?;
        let type_ids: Vec<i64> = types.rows.iter().filter_map(|r| r["id"].as_i64()).collect();
        let picks = fetch::odoo_pages(
            c,
            "stock.picking",
            json!([
                ["sale_id", "=", order_id],
                ["picking_type_id", "in", type_ids]
            ]),
            &PICKING_FIELDS,
            "id asc",
            100,
        )
        .await?;
        Ok::<_, ProviderError>((types.pages + picks.pages, picks.rows))
    }
    .await;
    let (pages, picks) = match read {
        Ok(x) => x,
        Err(e) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?;
            return Ok(Err(e));
        }
    };
    let recs: Vec<NewRecord> = picks
        .iter()
        .filter_map(|p| {
            Some(NewRecord {
                kind: "delivery",
                ext_id: p["id"].as_i64()?.to_string(),
                parent_ext_id: m2o(&p["sale_id"]),
                item_ref: None,
                uom_ref: None,
                qty: None,
                currency_ref: None,
                amount: None,
                doc_date: None,
                event_at: odoo_ts(&p["date_done"]),
                state: text(&p["state"]),
                source_modified_at: odoo_ts(&p["write_date"]),
                raw: p.clone(),
            })
        })
        .collect();
    let fetched: DateTime<Utc> = Utc::now();
    snapshot::insert_records(db, ws, run, fetched, &recs).await?;
    let rows = i32::try_from(recs.len()).unwrap_or(i32::MAX);
    snapshot::finish(db, ws, run, pages, rows, End::Succeeded).await?;
    let c = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE state = 'done') AS "done!",
                  count(*) FILTER (WHERE state IS DISTINCT FROM 'done'
                                     AND state IS DISTINCT FROM 'cancel') AS "open!"
           FROM ext_records WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'delivery'"#,
        ws,
        run,
    )
    .fetch_one(db)
    .await?;
    Ok(Ok(Fulfilment {
        read_run_id: run,
        done: c.done,
        open: c.open,
    }))
}
