//! WF-05 `shipped_not_invoiced` read (contracts §12.9): `GET /salesorders` pages, then
//! `GET /salesorders/{id}` for each order dated in the window that is not void or draft. GET only.
//! Quantities and rates are stored as read; the open amount is computed in SQL (repo).

use chrono::{NaiveDate, Utc};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use super::read::{ReadError, Tally, dec, text, unreadable};
use crate::integrations::{
    capability::ErrorClass,
    fetch::Partial,
    providers::zoho::{self, num::id},
    snapshot::{self, NewRecord},
};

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

fn date(v: &Value) -> Option<NaiveDate> {
    v.as_str()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
}

/// Read the sales orders dated `from..=to` (SO `date` is already the org's local date) into
/// read run `run`, at most `max_calls` Zoho calls; past it the read is `partial(page_limit)`.
pub async fn sales_orders(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zoho::Client,
    (from, to): (NaiveDate, NaiveDate),
    max_calls: usize,
) -> Result<Tally, ReadError> {
    let list = c
        .pages(
            "/salesorders",
            "salesorders",
            &[],
            zoho::PER_PAGE,
            max_calls,
        )
        .await?;
    let mut t = Tally {
        pages: list.pages,
        rows: 0,
        partial: list.partial,
    };
    // shortcut: no documented date/status filter on the list (facts §11, Z-L7); filter here.
    let wanted: Vec<String> = list
        .rows
        .iter()
        .filter(|r| date(&r["date"]).is_some_and(|d| (from..=to).contains(&d)))
        .filter(|r| {
            let s = text(&r["status"]).unwrap_or_default().to_ascii_lowercase();
            s != "void" && s != "draft"
        })
        .map(|r| id(&r["salesorder_id"]).ok_or_else(|| unreadable("salesorder_id")))
        .collect::<Result<_, _>>()?;
    let mut recs = Vec::new();
    for so_id in wanted {
        if t.pages as usize >= max_calls {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        let body = match c.get_json(&format!("/salesorders/{so_id}"), &[]).await {
            Ok(b) => b,
            // Deleted between the list and the read: nothing to report.
            Err(e) if e.class == ErrorClass::NotFound => {
                t.pages += 1;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        t.pages += 1;
        let so = &body["salesorder"];
        if !so.is_object() {
            return Err(ReadError::Provider(unreadable("salesorder")));
        }
        let cur = text(&so["currency_code"]);
        let mut r = rec("sales_order", so_id.clone(), so);
        r.currency_ref = cur.clone();
        r.doc_date = date(&so["date"]);
        recs.push(r);
        for l in so["line_items"].as_array().into_iter().flatten() {
            let line = id(&l["line_item_id"]).ok_or_else(|| unreadable("line_item_id"))?;
            let mut r = rec("sales_order_line", line, l);
            r.parent_ext_id = Some(so_id.clone());
            r.item_ref = id(&l["item_id"]);
            r.uom_ref = text(&l["unit"]);
            r.currency_ref = cur.clone();
            r.qty = dec(&l["quantity"]);
            r.doc_date = date(&so["date"]);
            r.state = text(&so["status"]);
            recs.push(r);
        }
    }
    t.rows = i32::try_from(recs.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// `shipped_not_invoiced` rows (§12.9): each SO line of `read_run` with shipped > invoiced is an
/// `unmatched` row. Amount = (shipped − invoiced) × rate, rounded half away from zero to the
/// order's `price_precision` (unrounded when Zoho sent none), before discounts and tax. A line
/// whose shipped or invoiced quantity is not a number is left out (not provable).
pub async fn join_shipped(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    read_run: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"WITH n AS (
               SELECT l.id, l.currency_ref,
                      CASE WHEN l.raw->>'quantity_shipped' ~ '^-?[0-9]+(\.[0-9]+)?$'
                           THEN (l.raw->>'quantity_shipped')::numeric END AS shipped,
                      CASE WHEN l.raw->>'quantity_invoiced' ~ '^-?[0-9]+(\.[0-9]+)?$'
                           THEN (l.raw->>'quantity_invoiced')::numeric END AS invoiced,
                      CASE WHEN l.raw->>'rate' ~ '^-?[0-9]+(\.[0-9]+)?$'
                           THEN (l.raw->>'rate')::numeric END AS rate,
                      CASE WHEN so.raw->>'price_precision' ~ '^[0-9]{1,2}$'
                           THEN (so.raw->>'price_precision')::int END AS prec
               FROM ext_records l
               JOIN ext_records so ON so.workspace_id = l.workspace_id
                    AND so.read_run_id = l.read_run_id AND so.kind = 'sales_order'
                    AND so.ext_id = l.parent_ext_id
               WHERE l.workspace_id = $1 AND l.read_run_id = $3 AND l.kind = 'sales_order_line')
           INSERT INTO report_rows (workspace_id, run_id, left_record_id, match_state,
                                    currency_ref, amount)
           SELECT $1, $2, id, 'unmatched', currency_ref,
                  CASE WHEN prec IS NULL THEN (shipped - invoiced) * rate
                       ELSE round((shipped - invoiced) * rate, prec) END
           FROM n WHERE shipped > invoiced ORDER BY id"#,
        ws,
        run,
        read_run,
    )
    .execute(db)
    .await?;
    Ok(())
}
