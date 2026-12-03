//! WF-16 source reads (read-only): confirmed purchase orders of one buyer entity to its IC vendor,
//! with their lines (reused kinds `purchase_order` / `purchase_order_line`). Headers: `parent_ext_id`
//! vendor, `amount` untaxed total as read (NULL = SQL sums the lines), `state` `confirmed` (RFQs and
//! drafts are never read), raw `{name}`. Lines: `parent_ext_id` PO, `item_ref`, `uom_ref`, `qty`,
//! `amount` untaxed subtotal, raw `{price_unit, label}`. Field names per R2-O2 / R2-N3 / facts §11.2
//! / facts §7 (WF-02 reads); the vendor and status filters are live-unverified until W2-L11.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        providers::{erpnext, netsuite, odoo, zoho},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            LIMITS, Limits,
            read::{Tally, currency_names, dec, id_text, iso, m2o, ns_date, odoo_rows, text},
        },
        wf11_customer_view::{
            fetch::Fetched,
            read::blank,
            sources::{Source, zoho_calls},
        },
    },
};

/// Orders read per scan and entity; the rest waits for the next scan (15 min).
// shortcut: one GET per order for its lines (ERPNext, Zoho); upgrade to child-table list reads after W2-L11.
const MAX_ORDERS: usize = 50;

fn unsupported() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "This connection cannot be read for intercompany purchase orders.".into(),
        code: None,
        http_status: None,
    }
}

/// PO header record.
pub fn header(id: String, vendor: Option<String>, currency: Option<String>) -> NewRecord {
    let mut r = blank("purchase_order", id);
    r.parent_ext_id = vendor;
    r.currency_ref = currency;
    r.state = Some("confirmed".into());
    r
}

/// PO line record (`ext_id` = line id, unique within the read).
pub fn line(po: &str, id: String, raw: Value) -> NewRecord {
    let mut r = blank("purchase_order_line", id);
    r.parent_ext_id = Some(po.to_owned());
    r.raw = raw;
    r
}

/// Confirmed purchase orders of entity `scope` to `vendor`.
pub async fn orders(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: &Source,
    scope: &str,
    vendor: &str,
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => odoo_orders(c, scope, vendor, &LIMITS).await,
        Source::NetSuite(c) => netsuite_orders(c, scope, vendor).await,
        Source::ErpNext(c) => erpnext_orders(c, scope, vendor).await,
        Source::Zoho(c, budget) => match zoho_calls(db, ws, conn, *budget).await? {
            Some(n) => zoho_orders(c, vendor, n).await,
            None => Err(zoho::budget::exhausted()),
        },
        Source::Fake(p) => Ok(super::fake_rows::orders(p, vendor)),
        Source::Office(_) => Err(unsupported()),
    })
}

/// Odoo company `company`: confirmed POs (`purchase`, `done`; RFQs skipped) and their product lines.
pub async fn odoo_orders(
    c: &odoo::Client,
    company: &str,
    vendor: &str,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let bad = |w: &str| crate::workflows::wf05_report::read::unreadable(w);
    let co: i64 = company.parse().map_err(|_| bad("company id"))?;
    let p: i64 = vendor.parse().map_err(|_| bad("partner id"))?;
    let mut t = Tally::default();
    let pos = odoo_rows(
        c,
        "purchase.order",
        json!([
            ["company_id", "=", co],
            ["partner_id", "=", p],
            ["state", "in", ["purchase", "done"]]
        ]),
        &[
            "name",
            "partner_id",
            "currency_id",
            "amount_untaxed",
            "date_order",
        ],
        lim,
        &mut t,
    )
    .await?;
    let ids: Vec<i64> = pos.iter().filter_map(|m| m["id"].as_i64()).collect();
    let lines = if ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "purchase.order.line",
            json!([["order_id", "in", ids], ["display_type", "=", false]]),
            &[
                "order_id",
                "name",
                "product_id",
                "product_uom_id",
                "product_qty",
                "price_unit",
                "price_subtotal",
            ],
            lim,
            &mut t,
        )
        .await?
    };
    let cur: BTreeSet<i64> = pos
        .iter()
        .filter_map(|m| m["currency_id"][0].as_i64())
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    Ok(Fetched {
        records: odoo_records(&pos, &lines, &names),
        tally: t,
    }
    .done())
}

/// Odoo rows → records (pure; tested on doc-shaped rows).
pub fn odoo_records(pos: &[Value], lines: &[Value], names: &[(String, String)]) -> Vec<NewRecord> {
    let mut out = vec![];
    for m in pos {
        let Some(id) = id_text(&m["id"]) else {
            continue;
        };
        let mut h = header(id, m2o(&m["partner_id"]), iso(names, m));
        h.amount = dec(&m["amount_untaxed"]);
        h.doc_date = ns_date(&m["date_order"]);
        h.raw = json!({"name": text(&m["name"])});
        out.push(h);
    }
    for l in lines {
        let (Some(id), Some(po)) = (id_text(&l["id"]), m2o(&l["order_id"])) else {
            continue;
        };
        let mut r = line(
            &po,
            id,
            json!({"price_unit": dec(&l["price_unit"]).map(|d| d.to_string()), "label": text(&l["name"])}),
        );
        r.item_ref = m2o(&l["product_id"]);
        r.uom_ref = m2o(&l["product_uom_id"]);
        r.qty = dec(&l["product_qty"]);
        r.amount = dec(&l["price_subtotal"]);
        out.push(r);
    }
    out
}

/// NetSuite subsidiary `subsidiary`: approved purchase orders (`PurchOrd`, not pending supervisor
/// approval, rejected or closed) to vendor `vendor` and their item lines, by SuiteQL. Header amount
/// NULL: SQL sums the lines.
pub async fn netsuite_orders(
    c: &netsuite::Client,
    subsidiary: &str,
    vendor: &str,
) -> Result<Fetched, ProviderError> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(subsidiary) || !digits(vendor) {
        return Err(crate::workflows::wf05_report::read::unreadable(
            "subsidiary or vendor id",
        ));
    }
    let heads = c
        .suiteql(
            &format!(
                "SELECT t.id, t.tranid, t.entity, BUILTIN.DF(t.currency) AS currency, t.trandate \
                 FROM transaction t JOIN transactionline m ON m.transaction = t.id \
                 AND m.mainline = 'T' WHERE t.type = 'PurchOrd' \
                 AND t.status NOT IN ('PurchOrd:A', 'PurchOrd:C', 'PurchOrd:H') \
                 AND t.entity = {vendor} AND m.subsidiary = {subsidiary} ORDER BY t.id"
            ),
            MAX_ORDERS,
        )
        .await?;
    let ids: Vec<String> = heads
        .rows
        .iter()
        .filter_map(|r| id_text(&r["id"]))
        .collect();
    let lines = if ids.is_empty() {
        crate::integrations::fetch::Pages::default()
    } else {
        c.suiteql(
            &format!(
                "SELECT tl.transaction, tl.id, tl.item, tl.units, tl.quantity, tl.rate, \
                 tl.netamount, tl.memo FROM transactionline tl WHERE tl.transaction IN ({}) \
                 AND tl.mainline = 'F' AND tl.itemtype IS NOT NULL AND tl.taxline = 'F' \
                 ORDER BY tl.transaction, tl.id",
                ids.join(", ")
            ),
            LIMITS.ceiling,
        )
        .await?
    };
    let mut f = Fetched {
        records: netsuite_records(&heads.rows, &lines.rows),
        ..Fetched::default()
    };
    f.take(&heads);
    f.take(&lines);
    Ok(f.done())
}

/// SuiteQL rows → records (pure). PO lines are stored as read (positive, UNVERIFIED W2-L11).
pub fn netsuite_records(heads: &[Value], lines: &[Value]) -> Vec<NewRecord> {
    let mut out = vec![];
    for h in heads {
        let Some(id) = id_text(&h["id"]) else {
            continue;
        };
        let mut r = header(id, id_text(&h["entity"]), text(&h["currency"]));
        r.doc_date = ns_date(&h["trandate"]);
        r.raw = json!({"name": text(&h["tranid"])});
        out.push(r);
    }
    for l in lines {
        let (Some(id), Some(po)) = (id_text(&l["id"]), id_text(&l["transaction"])) else {
            continue;
        };
        let mut r = line(
            &po,
            format!("{po}:{id}"),
            json!({"price_unit": dec(&l["rate"]).map(|d| d.to_string()), "label": text(&l["memo"])}),
        );
        r.item_ref = id_text(&l["item"]);
        r.uom_ref = id_text(&l["units"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["netamount"]);
        out.push(r);
    }
    out
}

/// ERPNext company `company`: submitted Purchase Orders (drafts skipped) to `supplier`.
pub async fn erpnext_orders(
    c: &erpnext::Client,
    company: &str,
    supplier: &str,
) -> Result<Fetched, ProviderError> {
    let p = c
        .pages(
            "Purchase Order",
            &json!(["name"]),
            &json!([
                ["company", "=", company],
                ["supplier", "=", supplier],
                ["docstatus", "=", 1]
            ]),
            "name asc",
            MAX_ORDERS,
        )
        .await?;
    let mut f = Fetched::default();
    f.take(&p);
    for r in &p.rows {
        let Some(name) = text(&r["name"]) else {
            continue;
        };
        let doc = c.get_doc("Purchase Order", &name).await?;
        f.tally.pages += 1;
        f.records.extend(erpnext_records(&doc));
    }
    Ok(f.done())
}

/// One Purchase Order document → records (pure).
pub fn erpnext_records(d: &Value) -> Vec<NewRecord> {
    let Some(name) = text(&d["name"]) else {
        return vec![];
    };
    let mut h = header(name.clone(), text(&d["supplier"]), text(&d["currency"]));
    h.amount = dec(&d["net_total"]);
    h.doc_date = ns_date(&d["transaction_date"]);
    h.raw = json!({"name": name});
    let mut out = vec![h];
    for l in d["items"].as_array().into_iter().flatten() {
        let Some(id) = text(&l["name"]) else {
            continue;
        };
        let mut r = line(
            &name,
            id,
            json!({"price_unit": dec(&l["net_rate"]).or(dec(&l["rate"])).map(|d| d.to_string()),
                   "label": text(&l["item_name"])}),
        );
        r.item_ref = text(&l["item_code"]);
        r.uom_ref = text(&l["uom"]);
        r.qty = dec(&l["qty"]);
        r.amount = dec(&l["net_amount"]).or(dec(&l["amount"]));
        out.push(r);
    }
    out
}

/// Zoho organization: issued purchase orders of `vendor` (drafts and cancelled skipped) and their
/// lines.
pub async fn zoho_orders(
    c: &zoho::Client,
    vendor: &str,
    calls: usize,
) -> Result<Fetched, ProviderError> {
    let p = c
        .pages(
            "purchaseorders",
            "purchaseorders",
            &[("vendor_id", vendor)],
            200,
            1,
        )
        .await?;
    let mut f = Fetched::default();
    f.take(&p);
    let open = p
        .rows
        .iter()
        .filter(|r| !matches!(r["status"].as_str(), Some("draft" | "cancelled")))
        .filter_map(|r| id_text(&r["purchaseorder_id"]))
        .take(calls.saturating_sub(1).min(MAX_ORDERS));
    for id in open {
        let v = c.get_json(&format!("purchaseorders/{id}"), &[]).await?;
        f.tally.pages += 1;
        f.records.extend(zoho_records(&v["purchaseorder"]));
    }
    Ok(f.done())
}

/// One Zoho purchase order → records (pure).
pub fn zoho_records(d: &Value) -> Vec<NewRecord> {
    let Some(id) = id_text(&d["purchaseorder_id"]) else {
        return vec![];
    };
    let mut h = header(
        id.clone(),
        id_text(&d["vendor_id"]),
        text(&d["currency_code"]),
    );
    h.amount = dec(&d["sub_total"]);
    h.doc_date = ns_date(&d["date"]);
    h.raw = json!({"name": text(&d["purchaseorder_number"])});
    let mut out = vec![h];
    for l in d["line_items"].as_array().into_iter().flatten() {
        let Some(lid) = id_text(&l["line_item_id"]) else {
            continue;
        };
        let mut r = line(
            &id,
            lid,
            json!({"price_unit": dec(&l["rate"]).map(|d| d.to_string()), "label": text(&l["name"])}),
        );
        r.item_ref = id_text(&l["item_id"]);
        r.uom_ref = text(&l["unit"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["item_total"]);
        out.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odoo_rows_become_confirmed_headers_and_lines_exactly() {
        let pos = [
            json!({"id": 41, "name": "P00041", "partner_id": [9, "HQ Ltd"],
            "currency_id": [1, "KES"], "amount_untaxed": "1160.50", "date_order": "2026-12-01 08:00:00"}),
        ];
        let lines = [
            json!({"id": 410, "order_id": [41, "P00041"], "name": "Maize",
            "product_id": [3, "Maize"], "product_uom_id": [1, "Units"], "product_qty": "10.0",
            "price_unit": "116.05", "price_subtotal": "1160.50"}),
        ];
        let r = odoo_records(&pos, &lines, &[("1".into(), "KES".into())]);
        assert_eq!(r[0].kind, "purchase_order");
        assert_eq!(r[0].state.as_deref(), Some("confirmed"));
        assert_eq!(r[0].amount.unwrap().to_string(), "1160.50");
        assert_eq!(r[1].parent_ext_id.as_deref(), Some("41"));
        assert_eq!(r[1].raw["price_unit"], "116.05");
        assert_eq!(r[1].qty.unwrap().to_string(), "10.0");
    }

    #[test]
    fn netsuite_header_sums_in_sql() {
        let h = [
            json!({"id": "77", "tranid": "PO-7", "entity": "12", "currency": "KES",
                        "trandate": "2026-12-01"}),
        ];
        let r = netsuite_records(&h, &[]);
        assert_eq!(r[0].raw["name"], "PO-7");
        assert!(r[0].amount.is_none());
    }

    #[test]
    fn zoho_order_lines_keep_item_totals() {
        let d = json!({"purchaseorder_id": "460000000001", "purchaseorder_number": "PO-1",
            "vendor_id": "55", "currency_code": "KES", "sub_total": 300.5, "date": "2026-12-01",
            "line_items": [{"line_item_id": "9", "item_id": "8", "unit": "pcs", "quantity": 2,
                            "rate": 150.25, "item_total": 300.5}]});
        let r = zoho_records(&d);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].amount.unwrap().to_string(), "300.5");
    }
}
