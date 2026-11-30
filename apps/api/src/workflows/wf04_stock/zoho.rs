//! WF-04 Zoho Inventory side (ZW5, contracts §12.11, D-Z11): `GET /itemdetails?item_ids=…` in
//! batches over the mapped items, one `inventory_location` record per item and scope location
//! with `location_stock_on_hand` as read (exact decimal; `""` or no element is unknown, never 0).
//! GET only. Units of the per-location numbers and the batch limit are Z-L12 / Z-L17.

use std::collections::BTreeSet;

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::repo::{Scope, Setup};
use crate::{
    integrations::{
        fetch::Partial,
        providers::zoho::{self, num},
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::read::{ReadError, Tally, dec, unreadable},
};

/// Item ids per `itemdetails` call. shortcut: Zoho documents no limit (Z-L17); 25 keeps the URL
/// short. Raise once the gate shows the real limit.
pub const BATCH: usize = 25;

/// The scope location's element of an item's `locations[]`.
fn location<'a>(item: &'a Value, loc: &str) -> Option<&'a Value> {
    item["locations"]
        .as_array()?
        .iter()
        .find(|l| num::id(&l["location_id"]).as_deref() == Some(loc))
}

/// Read every mapped Zoho item (target ids of `product` mappings), at most `max_calls` calls.
pub async fn stock(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zoho::Client,
    setup: &Setup,
    max_calls: usize,
) -> Result<Tally, ReadError> {
    let ids: Vec<String> = setup
        .items
        .iter()
        .filter_map(|i| num::id(&json!(i.target_id)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut t = Tally::default();
    let mut recs = Vec::new();
    for batch in ids.chunks(BATCH) {
        if t.pages as usize >= max_calls {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        let body = c
            .get_json("/itemdetails", &[("item_ids", &batch.join(","))])
            .await?;
        t.pages += 1;
        let items = body["items"]
            .as_array()
            .ok_or_else(|| ReadError::Provider(unreadable("items")))?;
        // An id Zoho leaves out stores nothing (`item_not_found`, as a NetSuite 404).
        for item in items {
            let Some(id) = num::id(&item["item_id"]).filter(|i| batch.contains(i)) else {
                continue;
            };
            t.rows += 1;
            for Scope {
                netsuite_location_id: loc,
                ..
            } in &setup.scopes
            {
                let row = location(item, loc);
                recs.push(NewRecord {
                    kind: "inventory_location",
                    ext_id: format!("{id}:{loc}"),
                    parent_ext_id: Some(id.clone()),
                    item_ref: Some(id.clone()),
                    uom_ref: None,
                    location_ref: Some(loc.clone()),
                    currency_ref: None,
                    qty: row.and_then(|r| dec(&r["location_stock_on_hand"])),
                    amount: None,
                    doc_date: None,
                    event_at: None,
                    state: None,
                    source_modified_at: None,
                    raw: row.cloned().unwrap_or_else(|| json!({})),
                });
            }
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}
