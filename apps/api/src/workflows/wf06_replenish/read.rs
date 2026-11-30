//! WF-06 reads into the snapshot (X1/X2): Odoo manual orderpoints, their products, vendor prices,
//! currency decimals and open RFQ lines (R2-O8, R3-F4); NetSuite item `quantityOnOrder` (R2-N5,
//! L9 UNVERIFIED). `search_read` and GET only.

use std::collections::BTreeSet;

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{Partial, encode},
        providers::{netsuite, netsuite::RECORD_PATH, odoo},
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::{
        Limits,
        read::{ReadError, Tally, dec, m2o, odoo_rows, text, unreadable},
    },
};

/// R2-O8 + R3-F4 fields (`location_id` … `company_id` stored, R3-F4).
const OP_FIELDS: &[&str] = &[
    "trigger",
    "product_id",
    "location_id",
    "warehouse_id",
    "company_id",
    "product_min_qty",
    "product_max_qty",
    "qty_forecast",
    "qty_to_order",
    "supplier_id",
    "route_id",
];
/// R2-O8 `product.supplierinfo`.
const PRICE_FIELDS: &[&str] = &[
    "partner_id",
    "product_id",
    "product_tmpl_id",
    "min_qty",
    "price",
    "currency_id",
    "date_start",
    "date_end",
    "delay",
];
const LINE_FIELDS: &[&str] = &["order_id", "product_id", "product_qty", "state"];
/// RFQ states `_quantity_in_progress` counts (R2-O8).
pub const OPEN_RFQ: [&str; 3] = ["draft", "sent", "to approve"];
/// NetSuite item reads per scan; the rest wait (run `partial`, `page_limit`).
pub const ITEM_CAP: usize = 500;

fn id_of(kind: &'static str, row: &Value) -> Result<String, ReadError> {
    Ok(row["id"]
        .as_i64()
        .ok_or_else(|| unreadable(kind))?
        .to_string())
}

fn record(kind: &'static str, row: &Value) -> Result<NewRecord, ReadError> {
    Ok(NewRecord {
        kind,
        ext_id: id_of(kind, row)?,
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

/// Orderpoint record: `qty` = Odoo `qty_to_order`, `item_ref` = product id.
pub fn orderpoint(row: &Value) -> Result<NewRecord, ReadError> {
    Ok(NewRecord {
        item_ref: m2o(&row["product_id"]),
        qty: Some(dec(&row["qty_to_order"]).ok_or_else(|| unreadable("qty_to_order"))?),
        state: text(&row["trigger"]),
        ..record("orderpoint", row)?
    })
}

/// Open RFQ line record: `parent_ext_id` = order id, `qty` = `product_qty`.
pub fn rfq_line(row: &Value) -> Result<NewRecord, ReadError> {
    Ok(NewRecord {
        parent_ext_id: m2o(&row["order_id"]),
        item_ref: m2o(&row["product_id"]),
        qty: Some(dec(&row["product_qty"]).ok_or_else(|| unreadable("product_qty"))?),
        ..record("purchase_order_line", row)?
    })
}

fn ints(v: impl IntoIterator<Item = Option<String>>) -> Vec<i64> {
    v.into_iter()
        .flatten()
        .filter_map(|s| s.parse().ok())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Open RFQ lines of `products` (R2-O8 states).
pub async fn odoo_rfq_lines(
    c: &odoo::Client,
    products: &[i64],
    lim: &Limits,
    t: &mut Tally,
) -> Result<Vec<NewRecord>, ReadError> {
    if products.is_empty() {
        return Ok(vec![]);
    }
    let domain = json!([["product_id", "in", products], ["state", "in", OPEN_RFQ]]);
    let rows = odoo_rows(c, "purchase.order.line", domain, LINE_FIELDS, lim, t).await?;
    rows.iter().map(rfq_line).collect()
}

/// Orderpoints by id, any trigger (execute pre-check and verify).
pub async fn odoo_orderpoints(
    c: &odoo::Client,
    ids: &[i64],
    lim: &Limits,
    t: &mut Tally,
) -> Result<Vec<NewRecord>, ReadError> {
    let domain = json!([["id", "in", ids]]);
    let rows = odoo_rows(c, "stock.warehouse.orderpoint", domain, OP_FIELDS, lim, t).await?;
    rows.iter().map(orderpoint).collect()
}

/// Scan read into `run`: manual orderpoints (D-62), products, vendor prices, currencies, open
/// RFQ lines. Returns the product ids read.
pub async fn odoo_scan(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    lim: &Limits,
) -> Result<(Tally, Vec<i64>), ReadError> {
    let mut t = Tally::default();
    let domain = json!([["trigger", "=", "manual"]]);
    let ops = odoo_rows(
        c,
        "stock.warehouse.orderpoint",
        domain,
        OP_FIELDS,
        lim,
        &mut t,
    )
    .await?;
    let mut recs: Vec<NewRecord> = ops.iter().map(orderpoint).collect::<Result<_, _>>()?;
    let products = ints(ops.iter().map(|o| m2o(&o["product_id"])));
    if !products.is_empty() {
        // UNVERIFIED (L11): `product_tmpl_id` on `product.product` is in no facts pack.
        let prods = odoo_rows(
            c,
            "product.product",
            json!([["id", "in", products]]),
            &["uom_id", "product_tmpl_id"],
            lim,
            &mut t,
        )
        .await?;
        let tmpls = ints(prods.iter().map(|p| m2o(&p["product_tmpl_id"])));
        for p in &prods {
            recs.push(NewRecord {
                item_ref: Some(id_of("product", p)?),
                uom_ref: m2o(&p["uom_id"]),
                ..record("product_policy", p)?
            });
        }
        let domain = json!([
            "|",
            ["product_id", "in", products],
            ["product_tmpl_id", "in", tmpls]
        ]);
        let prices =
            odoo_rows(c, "product.supplierinfo", domain, PRICE_FIELDS, lim, &mut t).await?;
        let currencies = ints(prices.iter().map(|p| m2o(&p["currency_id"])));
        let cur = if currencies.is_empty() {
            vec![]
        } else {
            odoo_rows(
                c,
                "res.currency",
                json!([["id", "in", currencies]]),
                &["name", "decimal_places"],
                lim,
                &mut t,
            )
            .await?
        };
        for p in &prices {
            let c = cur
                .iter()
                .find(|c| c["id"].as_i64() == p["currency_id"][0].as_i64());
            let mut raw = p.clone();
            // currency decimals ride on the price row: the SQL estimate rounds with them
            raw["currency_decimals"] = c.map_or(Value::Null, |c| c["decimal_places"].clone());
            recs.push(NewRecord {
                item_ref: m2o(&p["product_id"]),
                currency_ref: c.and_then(|c| text(&c["name"])),
                amount: Some(dec(&p["price"]).ok_or_else(|| unreadable("price"))?),
                raw,
                ..record("supplier_price", p)?
            });
        }
        recs.extend(odoo_rfq_lines(c, &products, lim, &mut t).await?);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok((t, products))
}

/// NetSuite coverage hint: `quantityOnOrder` of each mapped item, all locations (Q5). `items`:
/// (Odoo product id, NetSuite item id). A 404 item is skipped.
pub async fn netsuite_on_order(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &netsuite::Client,
    items: &[(String, String)],
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let mut recs = vec![];
    for (product, item) in items.iter().take(ITEM_CAP) {
        t.pages += 1;
        let body = match c
            .get_json(&format!("{RECORD_PATH}/inventoryItem/{}", encode(item)))
            .await
        {
            Ok(b) => b,
            Err(e) if e.class == ErrorClass::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        t.rows += 1;
        recs.push(NewRecord {
            kind: "inventory_location",
            ext_id: item.clone(),
            parent_ext_id: None,
            item_ref: Some(product.clone()),
            uom_ref: None,
            location_ref: None,
            currency_ref: None,
            // UNVERIFIED (L9): unit of the number; read as the item's own unit
            qty: dec(&body["quantityOnOrder"]),
            amount: None,
            doc_date: None,
            event_at: None,
            state: None,
            source_modified_at: None,
            raw: json!({"quantityOnOrder": body["quantityOnOrder"]}),
        });
    }
    if items.len() > ITEM_CAP {
        t.partial = Some(Partial::PageLimit);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// RFQ id from the `action_replenish` notification link (L12 observed shape, undocumented).
pub fn rfq_from_reply(v: &Value) -> Option<i64> {
    v["params"]["links"][0]["url"]
        .as_str()?
        .rsplit('/')
        .next()?
        .parse()
        .ok()
}

/// Odoo exception body on an error reply: nothing was committed (JSON-2 [DOC] transaction rule).
pub fn odoo_rejected(e: &ProviderError) -> bool {
    e.http_status.is_some()
        && e.code
            .as_deref()
            .is_some_and(|n| n.starts_with("odoo.exceptions."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfq_id_from_observed_link() {
        let v = json!({"params": {"links": [{"label": "P00011", "url": "/odoo/action-purchase.action_rfq_form/11"}]}});
        assert_eq!(rfq_from_reply(&v), Some(11));
        assert_eq!(rfq_from_reply(&json!({})), None);
    }

    #[test]
    fn exception_body_means_rejected() {
        let e = |status: Option<u16>, code: Option<&str>| ProviderError {
            class: ErrorClass::Transient,
            detail: String::new(),
            code: code.map(str::to_owned),
            http_status: status,
        };
        assert!(odoo_rejected(&e(
            Some(500),
            Some("odoo.exceptions.RedirectWarning")
        )));
        assert!(!odoo_rejected(&e(Some(502), None)));
        assert!(!odoo_rejected(&e(None, None)));
    }
}
