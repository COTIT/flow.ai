//! WF-04 reads into the snapshot (X1/X2). Odoo: `search_read` only (R2-O5, R3-F3). NetSuite: one
//! `GET inventoryItem/{id}?expandSubResources=true` per mapped item (R2-N5). Zoho Inventory:
//! `GET /itemdetails` batched over mapped item ids (contracts §12.10). Nothing is written.

use std::collections::BTreeSet;

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::repo::{Scope, Setup};
use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{Partial, encode},
        providers::{
            netsuite::{self, RECORD_PATH},
            odoo, zoho,
        },
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::{
        Limits,
        read::{
            RECORD_CAP, ReadError, Tally, dec, id_text, m2o, odoo_rows, odoo_ts, text, unreadable,
        },
    },
};

/// Item ids per `GET /itemdetails` call.
/// shortcut: the documented limit is unknown (Z-L17); the doc example sends 3. Raise after Z-L17.
pub const ZOHO_ITEMDETAILS_BATCH: usize = 25;

/// Done move lines kept per discrepancy line (contracts §11.8 evidence).
pub const MOVES_PER_LINE: usize = 20;

fn rec(kind: &'static str, row: &Value) -> Result<NewRecord, ReadError> {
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
        state: None,
        source_modified_at: None,
        raw: row.clone(),
    })
}

/// Odoo ids as numbers; scope ids are digit strings (checked on save).
fn nums<'a>(ids: impl Iterator<Item = &'a String>) -> Vec<i64> {
    ids.filter_map(|s| s.parse().ok())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Odoo side: each mapped product's default unit, the scope locations and their quants.
pub async fn odoo_stock(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    setup: &Setup,
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let products = nums(setup.items.iter().map(|i| &i.source_id));
    let locations = nums(setup.scopes.iter().flat_map(|s| s.odoo_location_ids.iter()));
    if products.is_empty() || locations.is_empty() {
        return Ok(t);
    }
    // quant quantity is in the product's default UoM (R2-O5); `uom_id` read OBSERVED in L11
    let units = odoo_rows(
        c,
        "product.product",
        json!([["id", "in", products]]),
        &["uom_id"],
        lim,
        &mut t,
    )
    .await?;
    let locs = odoo_rows(
        c,
        "stock.location",
        json!([["id", "in", locations]]),
        &["usage", "warehouse_id"],
        lim,
        &mut t,
    )
    .await?;
    // exact location ids only: a child location not in the scope is not summed (§5.5)
    let quants = odoo_rows(
        c,
        "stock.quant",
        json!([
            ["location_id", "in", locations],
            ["product_id", "in", products]
        ]),
        &["product_id", "location_id", "quantity", "in_date"],
        lim,
        &mut t,
    )
    .await?;
    let mut recs = Vec::with_capacity(units.len() + locs.len() + quants.len());
    for u in &units {
        // Q2: X1 has no `product` kind; the product's unit is stored as its policy record
        let mut r = rec("product_policy", u)?;
        r.item_ref = Some(r.ext_id.clone());
        r.uom_ref = m2o(&u["uom_id"]);
        recs.push(r);
    }
    for l in &locs {
        let mut r = rec("stock_location", l)?;
        r.state = text(&l["usage"]);
        recs.push(r);
    }
    for q in &quants {
        let mut r = rec("stock_quant", q)?;
        r.item_ref = m2o(&q["product_id"]);
        r.location_ref = m2o(&q["location_id"]);
        r.qty = dec(&q["quantity"]);
        r.event_at = odoo_ts(&q["in_date"]);
        recs.push(r);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// The last done move lines of `product` into or out of `locations` (R2-O5 "Recent movements").
/// UNVERIFIED: the `'|'` domain operator over JSON-2 is standard Odoo domain syntax but not probed
/// live (parent probes it in the L11 step).
pub async fn odoo_moves(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    product: &str,
    locations: &[String],
    t: &mut Tally,
) -> Result<(), ReadError> {
    let (Ok(product), locations) = (product.parse::<i64>(), nums(locations.iter())) else {
        return Ok(());
    };
    let args = json!({
        "domain": [["state", "=", "done"], ["product_id", "=", product], "|",
                   ["location_id", "in", locations], ["location_dest_id", "in", locations]],
        "fields": ["date", "state", "is_inventory", "product_id", "location_id", "location_dest_id", "quantity"],
        "order": "date desc, id desc", "limit": MOVES_PER_LINE, "offset": 0,
    });
    let rows = match c.call("stock.move.line", "search_read", args).await? {
        Value::Array(rows) => rows,
        _ => return Err(ReadError::Provider(unreadable("stock.move.line"))),
    };
    t.pages += 1;
    t.rows += i32::try_from(rows.len()).unwrap_or(i32::MAX);
    let mut recs = Vec::with_capacity(rows.len());
    for m in &rows {
        let mut r = rec("stock_move_line", m)?;
        r.item_ref = m2o(&m["product_id"]);
        r.location_ref = m2o(&m["location_id"]);
        r.qty = dec(&m["quantity"]);
        r.event_at = odoo_ts(&m["date"]);
        r.state = text(&m["state"]);
        recs.push(r);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(())
}

/// The `locations` element of an item for NetSuite location `loc`.
/// UNVERIFIED (L9): the `{"items":[…]}` wrapper is copied from the documented `item` sublist
/// samples; the RAB names `location` (reference) and `locationId` (int64) on the element.
fn location_row<'a>(item: &'a Value, loc: &str) -> Option<&'a Value> {
    item["locations"]["items"].as_array()?.iter().find(|e| {
        e["location"]["id"].as_str() == Some(loc)
            || e["locationId"].as_i64().map(|i| i.to_string()).as_deref() == Some(loc)
    })
}

/// NetSuite side: per mapped item, one `inventory_location` record per scope location with
/// `quantityOnHand` (R2-N5). An item that is gone (404) stores nothing (`item_not_found`).
/// UNVERIFIED: which unit the per-location numbers use (L9); read permission (L13).
pub async fn netsuite_stock(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &netsuite::Client,
    setup: &Setup,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let items: BTreeSet<String> = setup
        .items
        .iter()
        .filter_map(|i| id_text(&json!(i.target_id)))
        .collect();
    let mut recs = Vec::new();
    for id in &items {
        if t.rows >= RECORD_CAP {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        t.pages += 1;
        let path = format!(
            "{RECORD_PATH}/inventoryItem/{}?expandSubResources=true",
            encode(id)
        );
        let item = match c.get_json(&path).await {
            Ok(b) => b,
            Err(e) if e.class == ErrorClass::NotFound => continue,
            Err(e) => return Err(ReadError::Provider(e)),
        };
        t.rows += 1;
        for Scope {
            netsuite_location_id: loc,
            ..
        } in &setup.scopes
        {
            let row = location_row(&item, loc);
            recs.push(NewRecord {
                kind: "inventory_location",
                ext_id: format!("{id}:{loc}"),
                parent_ext_id: Some(id.clone()),
                item_ref: Some(id.clone()),
                uom_ref: None,
                location_ref: Some(loc.clone()),
                currency_ref: None,
                // no element for this location: read as 0 on hand (UNVERIFIED, L9)
                qty: row.and_then(|r| dec(&r["quantityOnHand"])),
                amount: None,
                doc_date: None,
                event_at: None,
                state: None,
                source_modified_at: None,
                raw: row.cloned().unwrap_or_else(|| json!({})),
            });
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// A provider failure that is not ours to retry or explain.
pub fn not_live(provider: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("Stock checks need a live {provider} connection."),
        code: None,
        http_status: None,
    }
}

/// Mapped Zoho item ids (digits only; others never match and read as item not found).
fn zoho_items(setup: &Setup) -> Vec<String> {
    let ids: BTreeSet<String> = setup
        .items
        .iter()
        .filter_map(|i| zoho::num::id(&json!(i.target_id)))
        .collect();
    ids.into_iter().collect()
}

/// Zoho calls one stock read needs, capped at the per-run call cap.
pub fn zoho_calls(setup: &Setup) -> usize {
    zoho_items(setup)
        .len()
        .div_ceil(ZOHO_ITEMDETAILS_BATCH)
        .min(zoho::RUN_CALL_CAP)
}

/// Zoho Inventory per-location on hand (§12.10): `GET /itemdetails?item_ids=…` in batches, one
/// `inventory_location` record per returned item and scope location. `location_stock_on_hand`
/// `""` or a missing location row is stored as NULL with state `unknown` (Z-L12), never 0.
pub async fn zoho_stock(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zoho::Client,
    setup: &Setup,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let mut recs = Vec::new();
    for chunk in zoho_items(setup).chunks(ZOHO_ITEMDETAILS_BATCH) {
        if t.pages as usize >= zoho::RUN_CALL_CAP {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        t.pages += 1;
        let body = c
            .get_json("/itemdetails", &[("item_ids", &chunk.join(","))])
            .await?;
        let rows = body["items"]
            .as_array()
            .ok_or_else(|| unreadable("items"))?;
        for item in rows {
            let id = zoho::num::id(&item["item_id"]).ok_or_else(|| unreadable("item_id"))?;
            if !chunk.contains(&id) {
                continue;
            }
            t.rows += 1;
            for Scope {
                netsuite_location_id: loc,
                ..
            } in &setup.scopes
            {
                let row = item["locations"].as_array().and_then(|ls| {
                    ls.iter()
                        .find(|l| zoho::num::id(&l["location_id"]).as_deref() == Some(loc))
                });
                let qty = row.and_then(|r| dec(&r["location_stock_on_hand"]));
                recs.push(NewRecord {
                    kind: "inventory_location",
                    ext_id: format!("{id}:{loc}"),
                    parent_ext_id: Some(id.clone()),
                    item_ref: Some(id.clone()),
                    uom_ref: None,
                    location_ref: Some(loc.clone()),
                    currency_ref: None,
                    qty,
                    amount: None,
                    doc_date: None,
                    event_at: None,
                    state: qty.is_none().then(|| "unknown".to_owned()),
                    source_modified_at: None,
                    raw: row.cloned().unwrap_or_else(|| json!({})),
                });
            }
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}
