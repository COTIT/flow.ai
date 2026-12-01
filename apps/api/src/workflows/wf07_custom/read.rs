//! WF-07 provider reads. Odoo: `search_read` only, fields as WF-05 reads them (R2-O6, R3-F2,
//! R2-O1, O1 `write_date` polling). NetSuite: GET only (R2-N7, N2). Zoho Inventory: GET only
//! (contracts §12.13). Nothing is written.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{Cursor, ErrorClass, ProviderError},
        fetch,
        providers::{netsuite, odoo, zoho as zi},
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
    Some((
        id,
        Cursor {
            ts,
            id: id.to_string(),
        },
        out,
    ))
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
                location_ref: None,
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

/// NetSuite SO ids changed on or after `since` (`q=lastModifiedDate ON_OR_AFTER "m/d/yyyy"`, the
/// date form WF-05 uses for `tranDate`). UNVERIFIED until L10: `lastModifiedDate` is filterable.
/// shortcut: date granularity re-lists the cursor day; runs dedupe by correlation id.
pub async fn ns_order_ids(
    c: &netsuite::Client,
    since: DateTime<Utc>,
) -> Result<Vec<String>, ProviderError> {
    let q = format!(
        "lastModifiedDate ON_OR_AFTER \"{}\"",
        since.format("%-m/%-d/%Y")
    );
    let page = fetch::netsuite_pages_capped(
        c,
        "salesOrder",
        &q,
        POLL_LIMIT as usize,
        POLL_LIMIT as usize,
    )
    .await?;
    Ok(page
        .rows
        .iter()
        .filter_map(|r| match &r["id"] {
            Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() => {
                Some(s.clone())
            }
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .collect())
}

/// One SO with its item sublist (R2-N7).
pub async fn ns_order(c: &netsuite::Client, id: &str) -> Result<Value, ProviderError> {
    c.record(&format!("salesOrder/{id}?expandSubResources=true"))
        .await
}

/// Trigger output of a NetSuite SO: id, `tranId`, `total` (exact text), currency name.
pub fn ns_order_output(id: &str, body: &Value) -> Value {
    json!({
        "order_id": id,
        "name": body["tranId"].as_str(),
        "amount": dec(&body["total"]).map(|d| d.to_string()),
        "currency": body["currency"]["refName"].as_str(),
    })
}

/// `lastModifiedDate` of a NetSuite record (RFC 3339).
pub fn ns_modified(body: &Value) -> Option<DateTime<Utc>> {
    body["lastModifiedDate"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

/// SO lines summed in SQL `numeric`: open lines fully fulfilled, any quantity invoiced.
#[derive(Debug, Clone, Copy)]
pub struct Lines {
    pub open: i64,
    pub fulfilled: i64,
    pub billed: bool,
}

pub async fn ns_lines(db: &PgPool, body: &Value) -> Result<Lines, AppError> {
    let r = sqlx::query!(
        r#"SELECT count(*) AS "open!",
                  count(*) FILTER (WHERE coalesce((l->>'quantityFulfilled')::numeric, 0)
                                         >= (l->>'quantity')::numeric) AS "fulfilled!",
                  coalesce(bool_or(coalesce((l->>'quantityBilled')::numeric, 0) > 0), false) AS "billed!"
           FROM jsonb_array_elements(coalesce($1::jsonb #> '{item,items}', '[]')) l
           WHERE NOT coalesce((l->>'isClosed')::boolean, false)"#,
        body,
    )
    .fetch_one(db)
    .await?;
    Ok(Lines {
        open: r.open,
        fulfilled: r.fulfilled,
        billed: r.billed,
    })
}

/// NetSuite fulfilment of one SO: header stored in the snapshot (`sales_order`), lines compared
/// in SQL. Done = every open line `quantityFulfilled >= quantity`. UNVERIFIED (L13).
pub async fn ns_fulfilment(
    db: &PgPool,
    ws: Uuid,
    connection: Uuid,
    c: &netsuite::Client,
    order: &str,
) -> Result<Result<Fulfilment, ProviderError>, AppError> {
    let run = snapshot::start_run(db, ws, connection, super::WORKFLOW_KEY).await?;
    let body = match ns_order(c, order).await {
        Ok(b) => b,
        Err(e) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Ok(Err(e));
        }
    };
    let mut raw = body.clone();
    if let Some(o) = raw.as_object_mut() {
        o.remove("item");
    }
    let rec = NewRecord {
        kind: "sales_order",
        ext_id: order.to_owned(),
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        qty: None,
        currency_ref: None,
        amount: dec(&body["total"]),
        doc_date: None,
        event_at: None,
        state: None,
        source_modified_at: ns_modified(&body),
        raw,
    };
    snapshot::insert_records(db, ws, run, Utc::now(), &[rec]).await?;
    snapshot::finish(db, ws, run, 1, 1, End::Succeeded).await?;
    let l = ns_lines(db, &body).await?;
    Ok(Ok(Fulfilment {
        read_run_id: run,
        done: l.fulfilled,
        open: l.open - l.fulfilled,
    }))
}

/// What `check_stock` found for one Odoo sale order.
#[derive(Debug, Clone)]
pub struct Stock {
    pub read_run_id: Uuid,
    /// Σ over products of what the order needs beyond on-hand stock (decimal text, SQL).
    pub short_qty: String,
    /// Products whose order unit differs from the stock unit (not compared).
    pub unit_differs: i64,
    pub products: i64,
}

/// `check_stock` (B4 C4): the order's lines (`sale.order.line`: `product_id`, `product_uom_qty`,
/// `product_uom_id`; R3-F2, L11), then WF-04's own Odoo read (product unit, scope locations,
/// quants; R2-O5) over the chosen WF-04 pair's locations, all in one read run. Short quantity is
/// computed in SQL; quants count only at `internal` locations (as WF-04).
pub async fn odoo_stock_check(
    db: &PgPool,
    ws: Uuid,
    connection: Uuid,
    c: &odoo::Client,
    order_id: i64,
    scopes: Vec<crate::workflows::wf04_stock::repo::Scope>,
) -> Result<Result<Stock, ProviderError>, AppError> {
    use crate::workflows::{
        wf04_stock::{
            read::odoo_stock,
            repo::{Item, Setup},
        },
        wf05_report::{LIMITS, read::ReadError},
    };
    let run = snapshot::start_run(db, ws, connection, super::WORKFLOW_KEY).await?;
    let lines = match fetch::odoo_pages(
        c,
        "sale.order.line",
        json!([["order_id", "=", order_id], ["display_type", "=", false]]),
        &["product_id", "product_uom_qty", "product_uom_id"],
        "id asc",
        100,
    )
    .await
    {
        Ok(p) => p.rows,
        Err(e) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Ok(Err(e));
        }
    };
    let need: Vec<Value> = lines
        .iter()
        .filter_map(|l| {
            Some(json!({
                "product": m2o(&l["product_id"])?,
                "uom": m2o(&l["product_uom_id"]),
                "qty": dec(&l["product_uom_qty"])?.to_string(),
            }))
        })
        .collect();
    let items = need
        .iter()
        .filter_map(|n| n["product"].as_str())
        .map(|p| Item {
            source_id: p.to_owned(),
            target_id: String::new(),
        })
        .collect();
    let setup = Setup { scopes, items };
    match odoo_stock(db, ws, run, c, &setup, &LIMITS).await {
        Ok(t) => {
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, run, t.pages + 1, t.rows, end).await?;
        }
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Ok(Err(e));
        }
        Err(ReadError::Db(e)) => return Err(e.into()),
    }
    let s = sqlx::query!(
        r#"WITH lines AS (
               SELECT l->>'product' AS product, l->>'uom' AS uom, (l->>'qty')::numeric AS qty
               FROM jsonb_array_elements($3::jsonb) l),
           need AS (SELECT product, min(uom) AS uom, count(DISTINCT uom) AS units, sum(qty) AS qty
                    FROM lines GROUP BY product),
           unit AS (SELECT item_ref, uom_ref FROM ext_records
                    WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'product_policy'),
           loc AS (SELECT ext_id FROM ext_records
                   WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'stock_location'
                     AND state = 'internal'),
           have AS (SELECT item_ref, sum(qty) AS qty FROM ext_records
                    WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'stock_quant'
                      AND location_ref IN (SELECT ext_id FROM loc)
                    GROUP BY item_ref)
           SELECT coalesce(sum(greatest(n.qty - coalesce(h.qty, 0), 0)), 0)::text AS "short!",
                  count(*) FILTER (WHERE n.units > 1 OR u.uom_ref IS DISTINCT FROM n.uom) AS "unit_differs!",
                  count(*) AS "products!"
           FROM need n
           LEFT JOIN unit u ON u.item_ref = n.product
           LEFT JOIN have h ON h.item_ref = n.product"#,
        ws,
        run,
        Value::Array(need),
    )
    .fetch_one(db)
    .await?;
    Ok(Ok(Stock {
        read_run_id: run,
        short_qty: s.short,
        unit_differs: s.unit_differs,
        products: s.products,
    }))
}

/// Zoho SO list pages one trigger poll reads: no modified filter or sort is documented (Z-L7).
pub const ZOHO_POLL_PAGES: usize = 2;
/// Minutes between Zoho reads of one trigger or one waiting order (daily call budget).
pub const ZOHO_SPACING_MINUTES: i64 = 15;

/// A Zoho read skipped for the call budget or the spacing: the next tick may read.
pub fn zoho_later() -> ProviderError {
    ProviderError {
        class: ErrorClass::Transient,
        detail: "Zoho Inventory is read again later (call budget).".into(),
        code: None,
        http_status: None,
    }
}

/// Zoho `last_modified_time`: RFC 3339 (`…000Z`) or an offset without colon (`…+0530`).
pub fn zoho_ts(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%z"))
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// Trigger output of a Zoho SO list row (YML/salesorders): id, number, `total` (exact text; tax
/// included, the list has no untaxed figure), currency code. Draft, void and pending-approval
/// orders start nothing.
pub fn zoho_order_output(conn: Uuid, row: &Value) -> Option<(String, Cursor, Value)> {
    let id = zi::num::id(&row["salesorder_id"])?;
    let status = row["status"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(status.as_str(), "draft" | "void" | "pending_approval") {
        return None;
    }
    let ts = zoho_ts(&row["last_modified_time"])?;
    let out = json!({
        "order_id": id,
        "name": text(&row["salesorder_number"]),
        "amount": dec(&row["total"]).map(|d| d.to_string()),
        "currency": text(&row["currency_code"]),
    });
    Some((
        format!("zoho_inventory:{conn}:salesorder:{id}"),
        Cursor { ts, id: id.clone() },
        out,
    ))
}

/// Zoho fulfilment of one SO (`GET /salesorders/{id}`), at most once per order every
/// `ZOHO_SPACING_MINUTES` and within the daily budget. Done = every line
/// `quantity_shipped >= quantity` (SQL). UNVERIFIED: shipped vs delivered (Z-L13).
pub async fn zoho_fulfilment(
    db: &PgPool,
    ws: Uuid,
    connection: Uuid,
    c: &zi::Client,
    budget: i64,
    order: &str,
) -> Result<Result<Fulfilment, ProviderError>, AppError> {
    let recent = sqlx::query_scalar!(
        r#"SELECT EXISTS (
             SELECT 1 FROM ext_records r
             JOIN ext_read_runs rr ON rr.workspace_id = r.workspace_id AND rr.id = r.read_run_id
             WHERE r.workspace_id = $1 AND rr.connection_id = $2 AND r.kind = 'sales_order'
               AND r.ext_id = $3 AND rr.started_at > now() - make_interval(mins => $4)
           ) AS "recent!""#,
        ws,
        connection,
        order,
        ZOHO_SPACING_MINUTES as i32,
    )
    .fetch_one(db)
    .await?;
    if recent || !zi::budget::allows(db, ws, connection, 1, budget).await? {
        return Ok(Err(zoho_later()));
    }
    let run = snapshot::start_run(db, ws, connection, super::WORKFLOW_KEY).await?;
    let body = match c.get_json(&format!("/salesorders/{order}"), &[]).await {
        Ok(b) => b,
        Err(e) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Ok(Err(e));
        }
    };
    let so = body["salesorder"].clone();
    let rec = NewRecord {
        kind: "sales_order",
        ext_id: order.to_owned(),
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        qty: None,
        currency_ref: None,
        amount: dec(&so["total"]),
        doc_date: None,
        event_at: None,
        state: None,
        source_modified_at: zoho_ts(&so["last_modified_time"]),
        raw: so.clone(),
    };
    snapshot::insert_records(db, ws, run, Utc::now(), &[rec]).await?;
    snapshot::finish(db, ws, run, 1, 1, End::Succeeded).await?;
    let r = sqlx::query!(
        r#"SELECT count(*) AS "lines!",
                  count(*) FILTER (WHERE coalesce(nullif(l->>'quantity_shipped', '')::numeric, 0)
                                         >= (l->>'quantity')::numeric) AS "shipped!"
           FROM jsonb_array_elements(coalesce($1::jsonb -> 'line_items', '[]')) l"#,
        so,
    )
    .fetch_one(db)
    .await?;
    Ok(Ok(Fulfilment {
        read_run_id: run,
        done: r.shipped,
        open: r.lines - r.shipped,
    }))
}
