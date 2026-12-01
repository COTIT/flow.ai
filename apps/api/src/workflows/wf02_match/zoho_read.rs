//! WF-02 Zoho Inventory triad read into the snapshot (contracts §12.8): `GET /purchaseorders/{id}`
//! (lines, `purchasereceives[]`, `bills[]`), then `GET /bills/{id}` per bill. GET only. Bill lines
//! carry their bill's status and currency as read, so the matcher needs no bill join.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        providers::zoho::{self, num::id},
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::read::{ReadError, Tally, dec, text, unreadable},
};

/// `last_modified_time` as Zoho documents it (`2015-05-28T00:00:00.000Z`); an offset form
/// (`+0530`) is accepted too. Exact format is gate Z-L7.
pub fn zoho_ts(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%z"))
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|t| t.and_utc())
        })
}

fn rec(kind: &'static str, ext_id: String, raw: &Value) -> NewRecord {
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
        state: text(&raw["status"]),
        source_modified_at: None,
        raw: raw.clone(),
    }
}

fn need_id(v: &Value, what: &str) -> Result<String, ReadError> {
    id(v).ok_or_else(|| ReadError::Provider(unreadable(what)))
}

/// Read PO `po_id` and its bills into read run `run`. A PO Zoho no longer has stores nothing.
pub async fn po(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zoho::Client,
    po_id: &str,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let body = match c.get_json(&format!("/purchaseorders/{po_id}"), &[]).await {
        Ok(b) => b,
        Err(e) if e.class == crate::integrations::capability::ErrorClass::NotFound => {
            t.pages = 1;
            return Ok(t);
        }
        Err(e) => return Err(e.into()),
    };
    t.pages += 1;
    let po = &body["purchase_order"];
    if !po.is_object() {
        return Err(ReadError::Provider(unreadable("purchase_order")));
    }
    let po_ext = need_id(&po["purchaseorder_id"], "purchaseorder_id")?;
    let cur = text(&po["currency_code"]);
    let mut recs = Vec::new();
    let mut r = rec("purchase_order", po_ext.clone(), po);
    r.currency_ref = cur.clone();
    r.source_modified_at = zoho_ts(&po["last_modified_time"]);
    recs.push(r);
    for l in po["line_items"].as_array().into_iter().flatten() {
        let mut r = rec(
            "purchase_order_line",
            need_id(&l["line_item_id"], "line_item_id")?,
            l,
        );
        r.parent_ext_id = Some(po_ext.clone());
        r.item_ref = id(&l["item_id"]);
        r.uom_ref = text(&l["unit"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["item_total"]);
        r.currency_ref = cur.clone();
        recs.push(r);
    }
    for p in po["purchasereceives"].as_array().into_iter().flatten() {
        let mut r = rec("receipt", need_id(&p["receive_id"], "receive_id")?, p);
        r.parent_ext_id = Some(po_ext.clone());
        r.doc_date = p["date"]
            .as_str()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        recs.push(r);
    }
    let bill_ids: Vec<String> = po["bills"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| need_id(&b["bill_id"], "bill_id"))
        .collect::<Result<_, _>>()?;
    for bid in bill_ids {
        let body = c.get_json(&format!("/bills/{bid}"), &[]).await?;
        t.pages += 1;
        let b = &body["bill"];
        if !b.is_object() {
            return Err(ReadError::Provider(unreadable("bill")));
        }
        let state = text(&b["status"]);
        let bcur = text(&b["currency_code"]);
        let mut r = rec("bill", bid.clone(), b);
        r.parent_ext_id = Some(po_ext.clone());
        r.currency_ref = bcur.clone();
        recs.push(r);
        for l in b["line_items"].as_array().into_iter().flatten() {
            let mut r = rec(
                "bill_line",
                need_id(&l["line_item_id"], "bill line_item_id")?,
                l,
            );
            // §12.8: the PO line this bill line bills, and its bill's status and currency.
            r.parent_ext_id = id(&l["purchaseorder_item_id"]);
            r.state = state.clone();
            r.currency_ref = bcur.clone();
            r.qty = dec(&l["quantity"]);
            r.amount = dec(&l["item_total"]);
            recs.push(r);
        }
    }
    t.rows = i32::try_from(recs.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// One PO list row the scan acts on.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub status: String,
    pub modified: Option<DateTime<Utc>>,
}

/// Every PO list row (`page`/`per_page` only, facts §6a), at most `max_calls` pages.
pub async fn list_pos(c: &zoho::Client, max_calls: usize) -> Result<(Vec<Row>, i32), ReadError> {
    let p = c
        .pages(
            "/purchaseorders",
            "purchaseorders",
            &[],
            zoho::PER_PAGE,
            max_calls,
        )
        .await?;
    let rows = p
        .rows
        .iter()
        .filter_map(|r| {
            Some(Row {
                id: id(&r["purchaseorder_id"])?,
                status: text(&r["status"]).unwrap_or_default(),
                modified: zoho_ts(&r["last_modified_time"]),
            })
        })
        .collect();
    Ok((rows, p.pages))
}

/// The PO's `last_modified_time` now (decide's freshness check). `None`: the PO is gone.
pub async fn po_modified(
    c: &zoho::Client,
    po_id: &str,
) -> Result<Option<DateTime<Utc>>, ReadError> {
    match c.get_json(&format!("/purchaseorders/{po_id}"), &[]).await {
        Ok(b) => Ok(zoho_ts(&b["purchase_order"]["last_modified_time"])),
        Err(e) if e.class == crate::integrations::capability::ErrorClass::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
