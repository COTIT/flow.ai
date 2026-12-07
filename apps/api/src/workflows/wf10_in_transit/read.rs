//! WF-10 reads (read-only; `search_read` / GET / SuiteQL only): one entity's done shipments to
//! its intercompany customers and done receipts from its intercompany suppliers, dated in a window,
//! with their lines. Records: `delivery` + `delivery_move`, `receipt` + `receipt_line`; the
//! header's `parent_ext_id` is the declared counterparty partner, the line's is its header. Raw
//! keeps only `name`, `ref` (free reference a template is matched against), `icr` (ERPNext
//! `inter_company_reference`), `order` (shipment: its sales order; receipt: its purchase order;
//! ids in WF-16's `external_links` form, for `sayla_link`) and the item label. Linking and
//! quantities happen in SQL.

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::Partial,
        providers::{erpnext, netsuite, odoo},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            LIMITS, Limits,
            read::{RECORD_CAP, Tally, dec, id_text, m2o, ns_date, odoo_rows, text, unreadable},
        },
        wf11_customer_view::{fetch::Fetched, read::blank, sources::Source},
    },
};
use chrono::{Days, NaiveDate};
use serde_json::{Value, json};

/// Shipments dated this many days before the cut-off are read.
// shortcut: fixed look-back, no cursor; a shipment older than this drops out of the list.
pub const LOOKBACK_DAYS: u64 = 180;

/// What one entity reads: shipments to `out` partners, receipts from `inn` partners (partner ids
/// as the entity's ERP knows them), dated `from..=to`. `sayla_out` / `sayla_in`: a `sayla_link`
/// rule ships / receives through this entity, so Odoo reads the picking's order field (needs
/// `sale_stock` / `purchase_stock`; left out otherwise so a plain stock database still reads).
#[derive(Debug, Clone)]
pub struct Want {
    pub out: Vec<String>,
    pub inn: Vec<String>,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub sayla_out: bool,
    pub sayla_in: bool,
}

impl Want {
    /// The read window ending at `as_of`, no order fields.
    pub fn new(out: Vec<String>, inn: Vec<String>, as_of: NaiveDate) -> Self {
        Self {
            out,
            inn,
            from: as_of - Days::new(LOOKBACK_DAYS),
            to: as_of,
            sayla_out: false,
            sayla_in: false,
        }
    }
}

/// Shipment (`out` = true) or receipt header; `order` = the sales (shipment) or purchase
/// (receipt) order it came from.
#[allow(clippy::too_many_arguments)]
pub fn head(
    out: bool,
    ext_id: String,
    partner: &str,
    name: Option<String>,
    date: Option<NaiveDate>,
    r#ref: Option<String>,
    icr: Option<String>,
    order: Option<String>,
) -> NewRecord {
    let mut r = blank(if out { "delivery" } else { "receipt" }, ext_id);
    r.parent_ext_id = Some(partner.to_owned());
    r.doc_date = date;
    r.raw = json!({ "name": name, "ref": r#ref, "icr": icr, "order": order });
    r
}

/// The one order all lines point at; none when no line or several orders.
// shortcut: a document spanning several orders carries none (`sayla_link` leaves it unlinked); upgrade to per-line links when a group needs it.
fn one_order(mut ids: impl Iterator<Item = String>) -> Option<String> {
    let first = ids.next()?;
    ids.all(|o| o == first).then_some(first)
}

/// Shipped (`out` = true) or received line of header `parent`.
pub fn line(
    out: bool,
    ext_id: String,
    parent: &str,
    item: Option<String>,
    label: Option<String>,
    qty: &Value,
) -> NewRecord {
    let mut r = blank(if out { "delivery_move" } else { "receipt_line" }, ext_id);
    r.parent_ext_id = Some(parent.to_owned());
    r.item_ref = item;
    r.qty = dec(qty);
    r.raw = json!({ "item": label });
    r
}

/// The reads of one entity's ERP.
pub async fn fetch(
    erp: &Source,
    scope: &str,
    want: &Want,
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => odoo(c, scope, want, &LIMITS).await,
        Source::ErpNext(c) => erpnext(c, scope, want, &LIMITS).await,
        Source::NetSuite(c) => netsuite(c, scope, want, LIMITS.ceiling).await,
        Source::Fake(p) => Ok(super::fake_rows::read(p, want)),
        // Zoho receives and packages: plan §4.2 PARTIAL (Z-L7); skipped `not_supported` at start.
        Source::Zoho(..) | Source::Office(_) => Err(not_supported()),
    })
}

fn not_supported() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "This connection cannot be read for shipments.".into(),
        code: None,
        http_status: None,
    }
}

// ---------- Odoo (R2-O1, R2-O6, R3-F3: `stock.picking`, `stock.move`) ----------

/// Odoo company `company`: done outgoing pickings to each `out` partner (or its contacts) and done
/// incoming pickings from each `inn` partner, then their done moves (`quantity` = moved).
pub async fn odoo(
    c: &odoo::Client,
    company: &str,
    w: &Want,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let co: i64 = company.parse().map_err(|_| unreadable("company id"))?;
    let (lo, hi) = (w.from.to_string(), (w.to + Days::new(1)).to_string());
    let mut t = Tally::default();
    let mut records = Vec::new();
    let mut picks: Vec<(bool, i64)> = Vec::new();
    // facts odoo-19-ops: `sale_id` (sale_stock, stored = first move's SO), `purchase_id`
    // (purchase_stock, related = first move's PO).
    // shortcut: a picking merging several orders carries its first one; upgrade by reading moves' `sale_line_id` / `purchase_line_id` orders.
    for (out, code, order, sayla, partners) in [
        (true, "outgoing", "sale_id", w.sayla_out, &w.out),
        (false, "incoming", "purchase_id", w.sayla_in, &w.inn),
    ] {
        let fields = ["name", "partner_id", "date_done", "origin", order];
        // order field only for a `sayla_link` rule: absent unless sale_stock / purchase_stock
        let fields = if sayla { &fields[..] } else { &fields[..4] };
        for p in partners {
            let pid: i64 = p.parse().map_err(|_| unreadable("partner id"))?;
            let rows = odoo_rows(
                c,
                "stock.picking",
                json!([
                    ["picking_type_code", "=", code],
                    ["state", "=", "done"],
                    ["company_id", "=", co],
                    ["partner_id", "child_of", pid],
                    ["date_done", ">=", lo],
                    ["date_done", "<", hi]
                ]),
                fields,
                lim,
                &mut t,
            )
            .await?;
            for r in &rows {
                let id = r["id"].as_i64().ok_or_else(|| unreadable("picking id"))?;
                picks.push((out, id));
                records.push(head(
                    out,
                    id.to_string(),
                    p,
                    text(&r["name"]),
                    ns_date(&r["date_done"]),
                    text(&r["origin"]),
                    None,
                    m2o(&r[order]),
                ));
            }
        }
    }
    if !picks.is_empty() {
        let ids: Vec<i64> = picks.iter().map(|(_, id)| *id).collect();
        let moves = odoo_rows(
            c,
            "stock.move",
            json!([["picking_id", "in", ids], ["state", "=", "done"]]),
            &["picking_id", "product_id", "quantity"],
            lim,
            &mut t,
        )
        .await?;
        for m in &moves {
            let id = m["id"].as_i64().ok_or_else(|| unreadable("move id"))?;
            let Some(pk) = m["picking_id"].get(0).and_then(Value::as_i64) else {
                continue;
            };
            let out = picks.iter().any(|&(o, p)| o && p == pk);
            records.push(line(
                out,
                id.to_string(),
                &pk.to_string(),
                m2o(&m["product_id"]),
                m["product_id"].get(1).and_then(text),
                &m["quantity"],
            ));
        }
    }
    Ok(Fetched { records, tally: t }.done())
}

// ---------- ERPNext (facts §11.3, §11.7; `inter_company_reference` A-Q4, gate E-L13) ----------

/// ERPNext company `company`: submitted Delivery Notes to `out` customers and Purchase Receipts
/// from `inn` suppliers (no returns), each read whole for its items (at most [`RECORD_CAP`]
/// reads, then `partial(page_limit)`). Quantities in stock UOM.
pub async fn erpnext(
    c: &erpnext::Client,
    company: &str,
    w: &Want,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let dates = json!([w.from.to_string(), w.to.to_string()]);
    for (out, doctype, who, partners) in [
        (true, "Delivery Note", "customer", &w.out),
        (false, "Purchase Receipt", "supplier", &w.inn),
    ] {
        if partners.is_empty() {
            continue;
        }
        let list = c
            .pages(
                doctype,
                &json!(["name", who, "posting_date"]),
                &json!([
                    [who, "in", partners],
                    ["company", "=", company],
                    ["docstatus", "=", 1],
                    ["is_return", "=", 0],
                    ["posting_date", "between", dates]
                ]),
                "name asc",
                lim.ceiling,
            )
            .await?;
        f.take(&list);
        for row in &list.rows {
            if f.tally.pages >= RECORD_CAP {
                f.tally.partial = f.tally.partial.or(Some(Partial::PageLimit));
                break;
            }
            let name = text(&row["name"]).ok_or_else(|| unreadable(doctype))?;
            f.tally.pages += 1;
            let d = c.get_doc(doctype, &name).await?;
            let partner = text(&d[who]).unwrap_or_default();
            let r#ref = if out {
                None
            } else {
                text(&d["supplier_delivery_note"])
            };
            let items = d["items"].as_array().map(Vec::as_slice).unwrap_or_default();
            // item fields: DN `against_sales_order` (facts §11.7), PR `purchase_order` (§11.3)
            let of = if out {
                "against_sales_order"
            } else {
                "purchase_order"
            };
            f.records.push(head(
                out,
                name.clone(),
                &partner,
                Some(name.clone()),
                ns_date(&d["posting_date"]),
                r#ref,
                text(&d["inter_company_reference"]),
                one_order(items.iter().filter_map(|it| text(&it[of]))),
            ));
            for it in items {
                let Some(row_id) = text(&it["name"]) else {
                    continue;
                };
                let qty = if out {
                    &it["stock_qty"]
                } else if it["received_stock_qty"].is_number() {
                    &it["received_stock_qty"]
                } else {
                    &it["stock_qty"]
                };
                f.records.push(line(
                    out,
                    row_id,
                    &name,
                    text(&it["item_code"]),
                    text(&it["item_name"]),
                    qty,
                ));
            }
        }
    }
    Ok(f.done())
}

// ---------- NetSuite (R2-N1, R2-N7; SuiteQL columns UNVERIFIED, gate W2-L4) ----------

/// NetSuite subsidiary `subsidiary`: item fulfillment lines to `out` customers and item receipt
/// lines from `inn` vendors (SuiteQL, `memo` as the free reference).
pub async fn netsuite(
    c: &netsuite::Client,
    subsidiary: &str,
    w: &Want,
    ceiling: usize,
) -> Result<Fetched, ProviderError> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(subsidiary) || !w.out.iter().chain(&w.inn).all(|p| digits(p)) {
        return Err(unreadable("subsidiary or partner id"));
    }
    let mut f = Fetched::default();
    for (out, partners) in [(true, &w.out), (false, &w.inn)] {
        if partners.is_empty() {
            continue;
        }
        let q = netsuite::wf10::transit_query(out, subsidiary, partners, w.from, w.to);
        let p = c.suiteql(&q, ceiling).await?;
        f.take(&p);
        let mut seen: Vec<String> = Vec::new();
        for r in &p.rows {
            let txn = id_text(&r["txn"]).ok_or_else(|| unreadable("transaction id"))?;
            let partner = id_text(&r["entity"]).unwrap_or_default();
            if !seen.contains(&txn) {
                seen.push(txn.clone());
                f.records.push(head(
                    out,
                    txn.clone(),
                    &partner,
                    text(&r["tranid"]),
                    ns_suiteql_date(&r["trandate"]),
                    text(&r["memo"]),
                    None,
                    id_text(&r["created_from"]),
                ));
            }
            let ln = id_text(&r["line"]).unwrap_or_default();
            f.records.push(line(
                out,
                format!("{txn}:{ln}"),
                &txn,
                id_text(&r["item"]),
                text(&r["item_name"]),
                &r["qty"],
            ));
        }
    }
    Ok(f.done())
}

/// SuiteQL dates come as the account's date format; ISO and `M/D/YYYY` are read.
fn ns_suiteql_date(v: &Value) -> Option<NaiveDate> {
    let s = v.as_str()?;
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(s, "%m/%d/%Y"))
        .ok()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;

    use super::*;

    #[test]
    fn wf10_records_keep_only_names_refs_and_item_labels() {
        let h = head(
            false,
            "MAT-PRE-1".into(),
            "SUP-RETAIL",
            Some("MAT-PRE-1".into()),
            NaiveDate::from_ymd_opt(2026, 11, 20),
            Some("WH/OUT/00021".into()),
            None,
            Some("PUR-ORD-1".into()),
        );
        assert_eq!(
            (h.kind, h.parent_ext_id.as_deref()),
            ("receipt", Some("SUP-RETAIL"))
        );
        assert_eq!(
            (&h.raw["ref"], &h.raw["order"]),
            (&json!("WH/OUT/00021"), &json!("PUR-ORD-1"))
        );
        let keys: Vec<_> = h.raw.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["icr", "name", "order", "ref"]);
        let l = line(
            true,
            "7".into(),
            "21",
            Some("17".into()),
            Some("Maize".into()),
            &json!(10.5),
        );
        assert_eq!(
            (l.kind, l.qty),
            ("delivery_move", Some(Decimal::from_str("10.5").unwrap()))
        );
        assert_eq!(l.raw, json!({"item": "Maize"}));
    }

    #[test]
    fn wf10_one_order_or_none() {
        let o = |v: &[&str]| one_order(v.iter().map(|s| (*s).to_owned()));
        assert_eq!(o(&["SO-1", "SO-1"]), Some("SO-1".into()));
        assert_eq!(o(&["SO-1", "SO-2"]), None);
        assert_eq!(o(&[]), None);
    }

    #[test]
    fn wf10_window_ends_at_cutoff() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let w = Want::new(vec![], vec![], d);
        assert_eq!((w.to, (w.to - w.from).num_days()), (d, 180));
    }

    #[test]
    fn wf10_suiteql_dates() {
        assert_eq!(
            ns_suiteql_date(&json!("11/3/2026")),
            NaiveDate::from_ymd_opt(2026, 11, 3)
        );
        assert_eq!(
            ns_suiteql_date(&json!("2026-11-03")),
            NaiveDate::from_ymd_opt(2026, 11, 3)
        );
    }
}
