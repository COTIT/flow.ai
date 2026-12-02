//! WF-08 read into the snapshot (X1/X2). Odoo: one sale order, its open deliveries, their moves
//! and the products' free stock in the order's warehouse; `search_read` / `read` only (R4-D1,
//! R4-D2). NetSuite: one sales order with its lines (R2-N7, R4-N1); GET only. Zoho Inventory: one
//! sales order with its lines and the line locations' stock (contracts §12.14); GET only.

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::encode,
        providers::{
            netsuite::{self, RECORD_PATH},
            odoo, zoho as zi,
        },
        snapshot::{self, NewRecord},
    },
    workflows::wf04_stock::read::ZOHO_ITEMDETAILS_BATCH,
    workflows::wf05_report::{
        Limits,
        read::{
            ReadError, Tally, dec, id_text, m2o, ns_date, odoo_rows, odoo_ts, text, unreadable,
        },
    },
};

/// Moves per order we prepare here; a bigger order is done in Odoo.
pub const MOVE_CAP: usize = 200;

const ORDER_FIELDS: &[&str] = &[
    "name",
    "partner_id",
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
    /// Stored; `order_id` is the ERP's id.
    Order { order_id: String, tally: Tally },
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
    head.parent_ext_id = m2o(&so["partner_id"]);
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
    Ok(Found::Order {
        order_id: order_id.to_string(),
        tally,
    })
}

/// NetSuite: the sales order whose `tranId` is `name`, with its lines (`expandSubResources`).
/// Lines are stored as `delivery_move` (the open quantity to deliver), parent = the order id.
pub async fn netsuite_order(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &netsuite::Client,
    name: &str,
) -> Result<Found, ReadError> {
    let mut tally = Tally {
        pages: 1,
        ..Tally::default()
    };
    let q = encode(&format!("tranId IS \"{}\"", name.replace('"', "")));
    let found = c
        .get_json(&format!("{RECORD_PATH}/salesOrder?q={q}"))
        .await?;
    let ids: Vec<String> = found["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| id_text(&i["id"]))
        .collect();
    let [id] = ids.as_slice() else {
        return Ok(Found::NoOrder);
    };
    tally.pages += 1;
    let path = format!(
        "{RECORD_PATH}/salesOrder/{}?expandSubResources=true",
        encode(id)
    );
    let so = match c.get_json(&path).await {
        Ok(b) => b,
        Err(e) if e.class == ErrorClass::NotFound => return Ok(Found::NoOrder),
        Err(e) => return Err(ReadError::Provider(e)),
    };
    let lines = so["item"]["items"].as_array().cloned().unwrap_or_default();
    if lines.len() > MOVE_CAP {
        return Ok(Found::TooLarge);
    }
    let mut records = Vec::with_capacity(1 + lines.len());
    let mut head = rec_ns("sales_order", id.clone(), &so);
    head.parent_ext_id = so["entity"].get("id").and_then(id_text);
    head.raw = json!({"tranId": so["tranId"], "shipDate": so["shipDate"], "status": so["status"]});
    // shortcut: the ship date as midnight UTC; use the workspace zone if it ever shows a day off.
    head.event_at = ns_date(&so["shipDate"])
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|t| t.and_utc());
    records.push(head);
    for (i, l) in lines.iter().enumerate() {
        let no = id_text(&l["line"]).unwrap_or_else(|| (i + 1).to_string());
        let mut r = rec_ns("delivery_move", no, l);
        r.parent_ext_id = Some(id.clone());
        r.item_ref = l["item"].get("id").and_then(id_text);
        r.qty = dec(&l["quantity"]);
        records.push(r);
    }
    tally.rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &records).await?;
    Ok(Found::Order {
        order_id: id.clone(),
        tally,
    })
}

fn rec_ns(kind: &'static str, ext_id: String, row: &Value) -> NewRecord {
    NewRecord {
        kind,
        ext_id,
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        currency_ref: None,
        qty: None,
        amount: None,
        doc_date: None,
        event_at: None,
        state: None,
        source_modified_at: None,
        raw: row.clone(),
    }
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

/// SO list pages one Zoho order lookup reads: no `salesorder_number` filter is documented (Z-L24).
pub const ZOHO_LOOKUP_PAGES: usize = 5;

/// Zoho Inventory (contracts §12.14): find SO `name` by `salesorder_number` in `GET /salesorders`
/// (≤ 5 pages), read it (`GET /salesorders/{id}`), then the stock of its items at each line's
/// location (`GET /itemdetails`, `location_available_stock`; Z-L25). GET only. Exactly one match
/// or the order is not found.
pub async fn zoho_order(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zi::Client,
    name: &str,
) -> Result<Found, ReadError> {
    let mut tally = Tally::default();
    let list = c
        .pages(
            "/salesorders",
            "salesorders",
            &[],
            zi::PER_PAGE,
            ZOHO_LOOKUP_PAGES,
        )
        .await?;
    tally.pages += list.pages;
    let ids: Vec<String> = list
        .rows
        .iter()
        .filter(|r| r["salesorder_number"].as_str() == Some(name.trim()))
        .filter_map(|r| zi::num::id(&r["salesorder_id"]))
        .collect();
    let [id] = ids.as_slice() else {
        // shortcut: a capped list proves nothing; reads as "not found" until Z-L24 shows a filter.
        return Ok(Found::NoOrder);
    };
    tally.pages += 1;
    let so = match c.get_json(&format!("/salesorders/{id}"), &[]).await {
        Ok(b) => b["salesorder"].clone(),
        Err(e) if e.class == ErrorClass::NotFound => return Ok(Found::NoOrder),
        Err(e) => return Err(ReadError::Provider(e)),
    };
    let lines = so["line_items"].as_array().cloned().unwrap_or_default();
    if lines.len() > MOVE_CAP {
        return Ok(Found::TooLarge);
    }
    let head_loc = zi::num::id(&so["location_id"]);
    let mut records = Vec::with_capacity(1 + 2 * lines.len());
    let mut head = rec_ns("sales_order", id.clone(), &so);
    head.parent_ext_id = zi::num::id(&so["customer_id"]);
    head.raw = json!({"salesorder_number": so["salesorder_number"],
                      "shipment_date": so["shipment_date"], "status": so["status"]});
    head.state = so["status"].as_str().map(str::to_ascii_lowercase);
    // shortcut: the shipment date as midnight UTC, as NetSuite's ship date.
    head.event_at = ns_date(&so["shipment_date"])
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|t| t.and_utc());
    records.push(head);
    let mut wanted: Vec<(String, String)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let no = zi::num::id(&l["line_item_id"]).unwrap_or_else(|| (i + 1).to_string());
        let mut r = rec_ns("delivery_move", no, l);
        r.parent_ext_id = Some(id.clone());
        r.item_ref = zi::num::id(&l["item_id"]);
        r.location_ref = zi::num::id(&l["location_id"]).or_else(|| head_loc.clone());
        r.qty = dec(&l["quantity"]);
        if let (Some(item), Some(loc)) = (&r.item_ref, &r.location_ref) {
            wanted.push((item.clone(), loc.clone()));
        }
        records.push(r);
    }
    let mut items: Vec<String> = wanted.iter().map(|(i, _)| i.clone()).collect();
    items.sort();
    items.dedup();
    for chunk in items.chunks(ZOHO_ITEMDETAILS_BATCH) {
        tally.pages += 1;
        let body = c
            .get_json("/itemdetails", &[("item_ids", &chunk.join(","))])
            .await?;
        for row in body["items"].as_array().into_iter().flatten() {
            let Some(item) = zi::num::id(&row["item_id"]) else {
                continue;
            };
            let mut locs: Vec<&String> = wanted
                .iter()
                .filter(|(i, _)| *i == item)
                .map(|(_, l)| l)
                .collect();
            locs.dedup();
            for loc in locs {
                let Some(l) = row["locations"].as_array().and_then(|ls| {
                    ls.iter()
                        .find(|l| zi::num::id(&l["location_id"]).as_deref() == Some(loc))
                }) else {
                    continue;
                };
                let mut s = rec_ns("product_stock", format!("{item}:{loc}"), l);
                s.item_ref = Some(item.clone());
                s.location_ref = Some(loc.clone());
                s.qty = dec(&l["location_available_stock"]);
                records.push(s);
            }
        }
    }
    tally.rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &records).await?;
    Ok(Found::Order {
        order_id: id.clone(),
        tally,
    })
}
