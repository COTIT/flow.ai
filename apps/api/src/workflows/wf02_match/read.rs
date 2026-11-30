//! WF-02 Odoo triad read into the snapshot (X1/X2): one PO, its lines, control policies, receipts,
//! bills and bill lines. `search_read` only (O1); fields per R2-O1..O3, R3-F1, O6.

use std::collections::BTreeSet;

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        providers::odoo,
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::{
        Limits,
        read::{
            ReadError, Tally, currency_names, dec, iso, m2o, odoo_rows, odoo_ts, text, unreadable,
        },
    },
};

const PO_FIELDS: &[&str] = &[
    "name",
    "state",
    "currency_id",
    "write_date",
    "invoice_ids",
    "picking_ids",
];
const LINE_FIELDS: &[&str] = &[
    "order_id",
    "display_type",
    "product_id",
    "product_qty",
    "product_uom_id",
    "qty_received",
    "qty_invoiced",
    "price_unit",
    "price_subtotal",
];
const BILL_FIELDS: &[&str] = &["name", "move_type", "state", "payment_state", "currency_id"];
const BILL_LINE_FIELDS: &[&str] = &[
    "move_id",
    "purchase_line_id",
    "quantity",
    "price_unit",
    "price_subtotal",
    "currency_id",
    "display_type",
];

fn ids(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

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
        state: text(&row["state"]),
        source_modified_at: None,
        raw: row.clone(),
    })
}

/// Read PO `po_id` and everything WF-02 compares into read run `run`. A PO that is gone stores
/// nothing (the matcher then supersedes its cases).
pub async fn odoo_po(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    po_id: i64,
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let pos = odoo_rows(
        c,
        "purchase.order",
        json!([["id", "in", [po_id]]]),
        PO_FIELDS,
        lim,
        &mut t,
    )
    .await?;
    let Some(po) = pos.first() else {
        return Ok(t);
    };
    let lines = odoo_rows(
        c,
        "purchase.order.line",
        json!([["order_id", "=", po_id]]),
        LINE_FIELDS,
        lim,
        &mut t,
    )
    .await?;
    // section/note lines carry no quantity (R2-O2 `invoice_status` counts non-display lines only)
    let lines: Vec<&Value> = lines
        .iter()
        .filter(|l| !l["display_type"].as_str().is_some_and(|s| !s.is_empty()))
        .collect();
    let products: BTreeSet<i64> = lines
        .iter()
        .filter_map(|l| l["product_id"].get(0).and_then(Value::as_i64))
        .collect();
    // UNVERIFIED (Q1, gate L11): `purchase_method` lives on `product.template` (R2-O2); reading it
    // through `product.product` relies on Odoo's template delegation, which no facts pack states.
    let policies = if products.is_empty() {
        vec![]
    } else {
        let p: Vec<i64> = products.into_iter().collect();
        odoo_rows(
            c,
            "product.product",
            json!([["id", "in", p]]),
            &["purchase_method"],
            lim,
            &mut t,
        )
        .await?
    };
    let picking_ids = ids(&po["picking_ids"]);
    let pickings = if picking_ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "stock.picking",
            json!([["id", "in", picking_ids]]),
            &["name", "state", "date_done", "backorder_id", "return_id"],
            lim,
            &mut t,
        )
        .await?
    };
    let bill_ids = ids(&po["invoice_ids"]);
    let bills = if bill_ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "account.move",
            json!([
                ["id", "in", bill_ids],
                ["move_type", "in", ["in_invoice", "in_refund"]]
            ]),
            BILL_FIELDS,
            lim,
            &mut t,
        )
        .await?
    };
    // R2-O3: the reliable bill→PO link is the bill line's `purchase_line_id`.
    let bill_lines = odoo_rows(
        c,
        "account.move.line",
        json!([["purchase_line_id.order_id", "=", po_id]]),
        BILL_LINE_FIELDS,
        lim,
        &mut t,
    )
    .await?;
    let cur: BTreeSet<i64> = std::iter::once(po)
        .chain(bills.iter())
        .chain(bill_lines.iter())
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;

    let po_ext = po_id.to_string();
    let po_cur = iso(&names, po);
    let mut recs =
        Vec::with_capacity(2 + lines.len() * 2 + pickings.len() + bills.len() + bill_lines.len());
    let mut r = rec("purchase_order", po)?;
    r.currency_ref = po_cur.clone();
    r.source_modified_at = odoo_ts(&po["write_date"]);
    recs.push(r);
    for l in &lines {
        let mut r = rec("purchase_order_line", l)?;
        r.parent_ext_id = Some(po_ext.clone());
        r.item_ref = m2o(&l["product_id"]);
        r.uom_ref = m2o(&l["product_uom_id"]);
        r.qty = dec(&l["product_qty"]);
        r.amount = dec(&l["price_subtotal"]);
        r.currency_ref = po_cur.clone();
        recs.push(r);
    }
    for p in &policies {
        let mut r = rec("product_policy", p)?;
        r.state = text(&p["purchase_method"]);
        recs.push(r);
    }
    for p in &pickings {
        let mut r = rec("receipt", p)?;
        r.parent_ext_id = Some(po_ext.clone());
        r.event_at = odoo_ts(&p["date_done"]);
        recs.push(r);
    }
    for b in &bills {
        let mut r = rec("bill", b)?;
        r.parent_ext_id = Some(po_ext.clone());
        r.currency_ref = iso(&names, b);
        recs.push(r);
    }
    for l in &bill_lines {
        let mut r = rec("bill_line", l)?;
        r.parent_ext_id = m2o(&l["purchase_line_id"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["price_subtotal"]);
        r.currency_ref = iso(&names, l);
        recs.push(r);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// Scan: confirmed POs whose `write_date` is after `after` (O1 cursor, ordered `write_date, id`).
/// UNVERIFIED (Q6, gate L11): no facts pack says a receipt or bill bumps the PO's `write_date`;
/// `…/matches/{po_ref}/rerun` covers a missed change.
pub async fn changed_pos(
    c: &odoo::Client,
    after: &str,
    lim: &Limits,
) -> Result<Vec<(i64, String)>, ReadError> {
    let rows = crate::integrations::fetch::odoo_pages_capped(
        c,
        "purchase.order",
        json!([["state", "=", "purchase"], ["write_date", ">", after]]),
        &["write_date"],
        "write_date asc, id asc",
        lim.page,
        lim.ceiling,
    )
    .await?;
    Ok(rows
        .rows
        .iter()
        .filter_map(|r| Some((r["id"].as_i64()?, r["write_date"].as_str()?.to_owned())))
        .collect())
}

/// The PO's `write_date` now (decide's freshness check, contracts §11.3). `None`: the PO is gone.
pub async fn po_write_date(
    c: &odoo::Client,
    po_id: i64,
) -> Result<Option<chrono::DateTime<Utc>>, ReadError> {
    let mut t = Tally::default();
    let lim = crate::workflows::wf05_report::LIMITS;
    let rows = odoo_rows(
        c,
        "purchase.order",
        json!([["id", "in", [po_id]]]),
        &["write_date"],
        &lim,
        &mut t,
    )
    .await?;
    Ok(rows.first().and_then(|r| odoo_ts(&r["write_date"])))
}
