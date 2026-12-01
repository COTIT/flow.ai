//! WF-05 provider reads into the snapshot (X1/X2). Odoo: `search_read` only. NetSuite: GET only.
//! Fields are the documented ones (R2-O1, R2-O6, R3-F2; R2-N7, N2); nothing is written.

use std::{collections::BTreeSet, str::FromStr};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Limits, repo};
use crate::integrations::{
    capability::{ErrorClass, ProviderError},
    fetch::{self, Pages, Partial, encode},
    providers::{
        netsuite::{self, RECORD_PATH},
        odoo,
    },
    snapshot::{self, NewRecord},
};

/// Ids per Odoo `["id", "in", …]` domain.
const ID_BATCH: usize = 1000;

/// One-by-one NetSuite record reads per run; past it the read is `partial` (`page_limit`).
/// shortcut: serial GETs; upgrade to SuiteQL once gate L8 passes.
pub const RECORD_CAP: i32 = 5000;

/// A read's tally for `ext_read_runs`.
#[derive(Debug, Default)]
pub struct Tally {
    pub pages: i32,
    pub rows: i32,
    pub partial: Option<Partial>,
}

impl Tally {
    fn add(&mut self, p: &Pages) {
        self.pages += p.pages;
        self.rows += i32::try_from(p.rows.len()).unwrap_or(i32::MAX);
        self.partial = self.partial.or(p.partial);
    }
}

/// A read failure, or a database failure while storing.
#[derive(Debug)]
pub enum ReadError {
    Provider(ProviderError),
    Db(sqlx::Error),
}

impl From<ProviderError> for ReadError {
    fn from(e: ProviderError) -> Self {
        Self::Provider(e)
    }
}

impl From<sqlx::Error> for ReadError {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e)
    }
}

pub(crate) fn unreadable(what: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: format!("A record could not be read ({what})."),
        code: None,
        http_status: None,
    }
}

/// Odoo many2one `[id, name]` → id text; `false` → None.
pub(crate) fn m2o(v: &Value) -> Option<String> {
    v.get(0).and_then(Value::as_i64).map(|i| i.to_string())
}

pub(crate) fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Exact decimal from a JSON number (arbitrary_precision keeps the digits) or string.
pub(crate) fn dec(v: &Value) -> Option<Decimal> {
    match v {
        Value::Number(n) => Decimal::from_str(&n.to_string())
            .or_else(|_| Decimal::from_scientific(&n.to_string()))
            .ok(),
        Value::String(s) => Decimal::from_str(s).ok(),
        _ => None,
    }
}

/// Odoo datetime text is naive UTC (R2-O7).
pub(crate) fn odoo_ts(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok())
        .map(|t| t.and_utc())
}

/// NetSuite `Date` stays a plain date, never shifted.
pub(crate) fn ns_date(v: &Value) -> Option<NaiveDate> {
    v.as_str()
        .and_then(|s| NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok())
}

fn ns_ts(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

/// A provider id that is safe as one URL path segment (`[0-9A-Za-z_-]`, 1..100).
pub(crate) fn id_text(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let ok = (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then_some(s)
}

pub(crate) async fn odoo_rows(
    c: &odoo::Client,
    model: &str,
    domain: Value,
    fields: &[&str],
    lim: &Limits,
    tally: &mut Tally,
) -> Result<Vec<Value>, ProviderError> {
    let p =
        fetch::odoo_pages_capped(c, model, domain, fields, "id asc", lim.page, lim.ceiling).await?;
    tally.add(&p);
    Ok(p.rows)
}

/// ISO names of Odoo currency ids (same read WF-01 does, O2).
pub(crate) async fn currency_names(
    c: &odoo::Client,
    ids: BTreeSet<i64>,
    lim: &Limits,
    tally: &mut Tally,
) -> Result<Vec<(String, String)>, ProviderError> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<i64> = ids.into_iter().collect();
    let rows = odoo_rows(
        c,
        "res.currency",
        json!([["id", "in", ids]]),
        &["name"],
        lim,
        tally,
    )
    .await?;
    Ok(rows
        .iter()
        .filter_map(|r| Some((r["id"].as_i64()?.to_string(), text(&r["name"])?)))
        .collect())
}

pub(crate) fn iso(names: &[(String, String)], row: &Value) -> Option<String> {
    let id = m2o(&row["currency_id"])?;
    names.iter().find(|(i, _)| *i == id).map(|(_, n)| n.clone())
}

fn odoo_order(
    kind: &'static str,
    row: &Value,
    names: &[(String, String)],
) -> Result<NewRecord, ProviderError> {
    Ok(NewRecord {
        kind,
        ext_id: row["id"]
            .as_i64()
            .ok_or_else(|| unreadable("order id"))?
            .to_string(),
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        qty: None,
        currency_ref: iso(names, row),
        amount: dec(&row["amount_untaxed"]),
        doc_date: None,
        event_at: None,
        state: text(&row["state"]),
        source_modified_at: odoo_ts(&row["write_date"]),
        raw: row.clone(),
    })
}

/// Odoo side of `fulfilled_without_invoice`: done outgoing pickings in the window, their sale
/// orders, currency names.
pub async fn odoo_deliveries(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    bounds: &(String, String),
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let types = odoo_rows(
        c,
        "stock.picking.type",
        json!([["code", "=", "outgoing"]]),
        &["id"],
        lim,
        &mut t,
    )
    .await?;
    let type_ids: Vec<i64> = types.iter().filter_map(|r| r["id"].as_i64()).collect();
    let picks = odoo_rows(
        c,
        "stock.picking",
        json!([
            ["picking_type_id", "in", type_ids],
            ["state", "=", "done"],
            ["date_done", ">=", bounds.0],
            ["date_done", "<", bounds.1]
        ]),
        &["name", "sale_id", "date_done", "state", "write_date"],
        lim,
        &mut t,
    )
    .await?;
    let sale_ids: BTreeSet<i64> = picks
        .iter()
        .filter_map(|p| p["sale_id"].get(0).and_then(Value::as_i64))
        .collect();
    let ids: Vec<i64> = sale_ids.into_iter().collect();
    let mut sales = Vec::with_capacity(ids.len());
    // one `in` domain per ID_BATCH ids keeps each provider request bounded
    for batch in ids.chunks(ID_BATCH) {
        sales.extend(
            odoo_rows(
                c,
                "sale.order",
                json!([["id", "in", batch]]),
                &[
                    "name",
                    "currency_id",
                    "amount_untaxed",
                    "date_order",
                    "state",
                    "write_date",
                ],
                lim,
                &mut t,
            )
            .await?,
        );
    }
    let cur: BTreeSet<i64> = sales
        .iter()
        .filter_map(|s| s["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    let mut recs = Vec::with_capacity(picks.len() + sales.len());
    for p in &picks {
        recs.push(NewRecord {
            kind: "delivery",
            ext_id: p["id"]
                .as_i64()
                .ok_or_else(|| unreadable("delivery id"))?
                .to_string(),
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
        });
    }
    for s in &sales {
        recs.push(odoo_order("sales_order", s, &names)?);
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// Odoo side of `rfq_vs_po`: RFQs (WF-01 eligible states) whose `write_date` is in the window
/// ("changed in window", §11.17 B1.2-B).
pub async fn odoo_rfqs(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    bounds: &(String, String),
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let rows = odoo_rows(
        c,
        "purchase.order",
        json!([
            ["state", "in", odoo::ELIGIBLE],
            ["write_date", ">=", bounds.0],
            ["write_date", "<", bounds.1]
        ]),
        &[
            "name",
            "currency_id",
            "amount_untaxed",
            "state",
            "write_date",
        ],
        lim,
        &mut t,
    )
    .await?;
    let cur: BTreeSet<i64> = rows
        .iter()
        .filter_map(|s| s["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    let recs = rows
        .iter()
        .map(|r| odoo_order("purchase_order", r, &names))
        .collect::<Result<Vec<_>, _>>()?;
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// Documented body fields kept as `raw` (keeps records small; sublists are never expanded).
const NS_FIELDS: &[&str] = &[
    "id",
    "externalId",
    "tranId",
    "tranDate",
    "createdFrom",
    "currency",
    "subtotal",
    "total",
    "lastModifiedDate",
];

/// One NetSuite record by id; a 404 means it is gone and is skipped.
async fn ns_record(
    c: &netsuite::Client,
    kind: &'static str,
    path: &str,
    id: &str,
    t: &mut Tally,
) -> Result<Option<NewRecord>, ProviderError> {
    t.pages += 1;
    let body = match c
        .get_json(&format!("{RECORD_PATH}/{path}/{}", encode(id)))
        .await
    {
        Ok(b) => b,
        Err(e) if e.class == ErrorClass::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    t.rows += 1;
    let raw: serde_json::Map<String, Value> = NS_FIELDS
        .iter()
        .filter_map(|f| body.get(*f).map(|v| ((*f).to_owned(), v.clone())))
        .collect();
    Ok(Some(NewRecord {
        kind,
        ext_id: id_text(&body["id"]).unwrap_or_else(|| id.to_owned()),
        parent_ext_id: body["createdFrom"].get("id").and_then(id_text),
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        qty: None,
        currency_ref: body["currency"].get("id").and_then(id_text),
        amount: dec(&body["total"]),
        doc_date: ns_date(&body["tranDate"]),
        event_at: None,
        state: None,
        source_modified_at: ns_ts(&body["lastModifiedDate"]),
        raw: Value::Object(raw),
    }))
}

/// NetSuite side of `fulfilled_without_invoice`: SOs by templated externalId (N2), then invoices
/// dated on or after the earliest found SO (§11.17 B1.2-C), each read for `createdFrom` (R2-N7).
pub async fn netsuite_invoices(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    odoo_run: Uuid,
    c: &netsuite::Client,
    template: &str,
    lim: &Limits,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let sales = repo::ids(db, ws, odoo_run, "sales_order").await?;
    let mut recs = Vec::new();
    for (sale, _) in &sales {
        if t.rows >= RECORD_CAP {
            t.partial = t.partial.or(Some(Partial::PageLimit));
            break;
        }
        let eid = template.replace("{source_id}", sale);
        let q = encode(&format!("externalId IS \"{eid}\""));
        t.pages += 1;
        let found = c
            .get_json(&format!("{RECORD_PATH}/salesOrder?q={q}"))
            .await?;
        for item in found["items"].as_array().into_iter().flatten() {
            let id = id_text(&item["id"]).ok_or_else(|| unreadable("sales order id"))?;
            if let Some(r) = ns_record(c, "sales_order", "salesOrder", &id, &mut t).await? {
                recs.push(r);
            }
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    let Some(since) = repo::earliest_so_date(db, ws, run).await? else {
        return Ok(t);
    };
    let page = fetch::netsuite_pages_capped(
        c,
        "invoice",
        &format!("tranDate ON_OR_AFTER \"{since}\""),
        lim.page,
        lim.ceiling,
    )
    .await?;
    t.pages += page.pages;
    t.partial = t.partial.or(page.partial);
    let mut invs = Vec::with_capacity(page.rows.len());
    for item in &page.rows {
        if t.rows >= RECORD_CAP {
            t.partial = t.partial.or(Some(Partial::PageLimit));
            break;
        }
        let id = id_text(&item["id"]).ok_or_else(|| unreadable("invoice id"))?;
        if let Some(r) = ns_record(c, "invoice", "invoice", &id, &mut t).await? {
            invs.push(r);
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &invs).await?;
    Ok(t)
}

/// NetSuite side of `rfq_vs_po`: every PO WF-01 linked to a read RFQ, by id.
pub async fn netsuite_linked_pos(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    ids: &[String],
    c: &netsuite::Client,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let mut recs = Vec::with_capacity(ids.len());
    for id in ids {
        if t.rows >= RECORD_CAP {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        if let Some(r) = ns_record(c, "purchase_order", "purchaseOrder", id, &mut t).await? {
            recs.push(r);
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}
