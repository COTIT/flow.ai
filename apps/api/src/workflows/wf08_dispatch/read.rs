//! WF-08 Odoo read into the snapshot (X1/X2): one sale order, its open deliveries, their moves and
//! the products' free stock in the order's warehouse. `search_read` / `read` only (R4-D1, R4-D2).

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        capability::ProviderError,
        providers::odoo,
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::{
        Limits,
        read::{ReadError, Tally, dec, m2o, odoo_rows, odoo_ts, text, unreadable},
    },
};

/// Moves per order we prepare here; a bigger order is done in Odoo.
pub const MOVE_CAP: usize = 200;

const ORDER_FIELDS: &[&str] = &[
    "name",
    "state",
    "commitment_date",
    "expected_date",
    "picking_policy",
    "warehouse_id",
];
const PICKING_FIELDS: &[&str] = &[
    "name",
    "state",
    "picking_type_code",
    "move_type",
    "backorder_id",
];
const MOVE_FIELDS: &[&str] = &[
    "picking_id",
    "product_id",
    "product_uom_qty",
    "product_qty",
    "product_uom",
    "quantity",
    "state",
    "picked",
    "forecast_expected_date",
];

/// What the read found.
pub enum Found {
    /// No sale order with that name.
    NoOrder,
    /// More delivery moves than [`MOVE_CAP`].
    TooLarge,
    /// Stored; `order_id` is the Odoo id.
    Order { order_id: i64, tally: Tally },
}

fn rec(kind: &'static str, row: &Value) -> Result<NewRecord, ProviderError> {
    Ok(NewRecord {
        kind,
        ext_id: row["id"]
            .as_i64()
            .ok_or_else(|| unreadable(kind))?
            .to_string(),
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        currency_ref: None,
        qty: None,
        amount: None,
        doc_date: None,
        event_at: None,
        state: text(&row["state"]),
        source_modified_at: None,
        raw: row.clone(),
    })
}

fn id_list(rows: &[Value]) -> Vec<i64> {
    rows.iter().filter_map(|r| r["id"].as_i64()).collect()
}

/// Read order `name` (exact match) into read run `run`.
pub async fn order(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    name: &str,
    lim: &Limits,
) -> Result<Found, ReadError> {
    let mut tally = Tally::default();
    let orders = odoo_rows(
        c,
        "sale.order",
        json!([["name", "=", name]]),
        ORDER_FIELDS,
        lim,
        &mut tally,
    )
    .await?;
    let [so] = orders.as_slice() else {
        return Ok(Found::NoOrder);
    };
    let order_id = so["id"].as_i64().ok_or_else(|| unreadable("sale.order"))?;
    let pickings = odoo_rows(
        c,
        "stock.picking",
        json!([
            ["sale_id", "=", order_id],
            ["state", "not in", ["done", "cancel"]]
        ]),
        PICKING_FIELDS,
        lim,
        &mut tally,
    )
    .await?;
    let moves = if pickings.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "stock.move",
            json!([
                ["picking_id", "in", id_list(&pickings)],
                ["state", "not in", ["done", "cancel"]]
            ]),
            MOVE_FIELDS,
            lim,
            &mut tally,
        )
        .await?
    };
    if moves.len() > MOVE_CAP {
        return Ok(Found::TooLarge);
    }
    let mut products: Vec<i64> = moves
        .iter()
        .filter_map(|m| m["product_id"].get(0).and_then(Value::as_i64))
        .collect();
    products.sort_unstable();
    products.dedup();
    let stock = match (products.is_empty(), so["warehouse_id"].get(0)) {
        (false, Some(wh)) => {
            // R2-O5: free_qty scoped to the order's warehouse through the JSON-2 context.
            let reply = c
                .call(
                    "product.product",
                    "read",
                    json!({"ids": products, "fields": ["display_name", "uom_id", "free_qty"],
                           "context": {"warehouse_id": wh}}),
                )
                .await?;
            tally.pages += 1;
            reply.as_array().cloned().unwrap_or_default()
        }
        _ => vec![],
    };

    let mut records = Vec::with_capacity(1 + pickings.len() + moves.len() + stock.len());
    let mut head = rec("sales_order", so)?;
    head.event_at = odoo_ts(&so["commitment_date"]).or_else(|| odoo_ts(&so["expected_date"]));
    records.push(head);
    for p in &pickings {
        records.push(rec("delivery", p)?);
    }
    for m in &moves {
        let mut r = rec("delivery_move", m)?;
        r.parent_ext_id = m2o(&m["picking_id"]);
        r.item_ref = m2o(&m["product_id"]);
        r.uom_ref = m2o(&m["product_uom"]);
        r.qty = dec(&m["product_qty"]);
        r.event_at = odoo_ts(&m["forecast_expected_date"]);
        records.push(r);
    }
    for s in &stock {
        let mut r = rec("product_stock", s)?;
        r.uom_ref = m2o(&s["uom_id"]);
        r.qty = dec(&s["free_qty"]);
        records.push(r);
    }
    tally.rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &records).await?;
    Ok(Found::Order { order_id, tally })
}

/// Verify read after a write: picking `picking` (or its open backorders when `backorders`) and the
/// moves of `picking`, into read run `run`. No product stock: `take` is 0 there.
pub async fn picking(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    picking: i64,
    backorders: bool,
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut tally = Tally::default();
    let mut pickings = odoo_rows(
        c,
        "stock.picking",
        json!([["id", "in", [picking]]]),
        PICKING_FIELDS,
        lim,
        &mut tally,
    )
    .await?;
    if backorders {
        pickings.extend(
            odoo_rows(
                c,
                "stock.picking",
                json!([
                    ["backorder_id", "in", [picking]],
                    ["state", "not in", ["done", "cancel"]]
                ]),
                PICKING_FIELDS,
                lim,
                &mut tally,
            )
            .await?,
        );
    }
    let moves = odoo_rows(
        c,
        "stock.move",
        json!([
            ["picking_id", "in", [picking]],
            ["state", "not in", ["done", "cancel"]]
        ]),
        MOVE_FIELDS,
        lim,
        &mut tally,
    )
    .await?;
    let mut records = Vec::with_capacity(pickings.len() + moves.len());
    for p in &pickings {
        records.push(rec("delivery", p)?);
    }
    for m in &moves {
        let mut r = rec("delivery_move", m)?;
        r.parent_ext_id = m2o(&m["picking_id"]);
        r.item_ref = m2o(&m["product_id"]);
        r.qty = dec(&m["product_qty"]);
        records.push(r);
    }
    tally.rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &records).await?;
    Ok(tally)
}
