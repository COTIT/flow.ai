//! WF-13 source reads (read-only): posted customer invoices and credit notes of one entity to one IC
//! partner, with their lines (contracts §16.3 `invoice_line`). Headers are `invoice` records:
//! `parent_ext_id` partner, `amount` untaxed total as read (NULL = SQL sums the lines), `state`
//! `posted`, raw `{name, credit_note, decimals?}`. Lines: `parent_ext_id` invoice, `item_ref`,
//! `uom_ref`, `qty`, `amount` untaxed subtotal, raw `{account, price_unit, label}`. Field names per
//! R2-O6 / R2-N7 / facts §11.7 / facts §11; live-unverified until W2-L5..L8.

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

/// Invoices read per scan and entity; the rest waits for the next scan (15 min).
// shortcut: one GET per invoice for its lines (ERPNext, Zoho); upgrade to child-table list reads after W2-L7/L8.
const MAX_INVOICES: usize = 50;

fn unsupported() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "This connection cannot be read for intercompany invoices.".into(),
        code: None,
        http_status: None,
    }
}

/// Invoice header record.
pub fn header(id: String, partner: Option<String>, currency: Option<String>) -> NewRecord {
    let mut r = blank("invoice", id);
    r.parent_ext_id = partner;
    r.currency_ref = currency;
    r.state = Some("posted".into());
    r
}

/// Invoice line record (`ext_id` = line id, unique within the read).
pub fn line(invoice: &str, id: String, raw: Value) -> NewRecord {
    let mut r = blank("invoice_line", id);
    r.parent_ext_id = Some(invoice.to_owned());
    r.raw = raw;
    r
}

/// Posted invoices and credit notes of entity `scope` to `partner`.
pub async fn invoices(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: &Source,
    scope: &str,
    partner: &str,
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => odoo_invoices(c, scope, partner, &LIMITS).await,
        Source::NetSuite(c) => netsuite_invoices(c, scope, partner).await,
        Source::ErpNext(c) => erpnext_invoices(c, scope, partner).await,
        Source::Zoho(c, budget) => match zoho_calls(db, ws, conn, *budget).await? {
            Some(n) => zoho_invoices(c, partner, n).await,
            None => Err(zoho::budget::exhausted()),
        },
        Source::Fake(p) => Ok(super::fake_rows::invoices(p, partner)),
        Source::Office(_) => Err(unsupported()),
    })
}

/// Odoo company `company`: posted `out_invoice` / `out_refund` moves and their product lines.
pub async fn odoo_invoices(
    c: &odoo::Client,
    company: &str,
    partner: &str,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let bad = |w: &str| crate::workflows::wf05_report::read::unreadable(w);
    let co: i64 = company.parse().map_err(|_| bad("company id"))?;
    let p: i64 = partner.parse().map_err(|_| bad("partner id"))?;
    let mut t = Tally::default();
    let moves = odoo_rows(
        c,
        "account.move",
        json!([
            ["company_id", "=", co],
            ["partner_id", "=", p],
            ["move_type", "in", ["out_invoice", "out_refund"]],
            ["state", "=", "posted"]
        ]),
        &[
            "name",
            "partner_id",
            "currency_id",
            "amount_untaxed",
            "invoice_date",
            "move_type",
        ],
        lim,
        &mut t,
    )
    .await?;
    let ids: Vec<i64> = moves.iter().filter_map(|m| m["id"].as_i64()).collect();
    let lines = if ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "account.move.line",
            json!([["move_id", "in", ids], ["display_type", "=", "product"]]),
            &[
                "move_id",
                "name",
                "product_id",
                "product_uom_id",
                "quantity",
                "price_unit",
                "price_subtotal",
                "account_id",
            ],
            lim,
            &mut t,
        )
        .await?
    };
    let cur: BTreeSet<i64> = moves
        .iter()
        .filter_map(|m| m["currency_id"][0].as_i64())
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    Ok(Fetched {
        records: odoo_records(&moves, &lines, &names),
        tally: t,
    }
    .done())
}

/// Odoo rows → records (pure; tested on doc-shaped rows).
pub fn odoo_records(
    moves: &[Value],
    lines: &[Value],
    names: &[(String, String)],
) -> Vec<NewRecord> {
    let mut out = vec![];
    for m in moves {
        let Some(id) = id_text(&m["id"]) else {
            continue;
        };
        let mut h = header(id, m2o(&m["partner_id"]), iso(names, m));
        h.amount = dec(&m["amount_untaxed"]);
        h.doc_date = ns_date(&m["invoice_date"]);
        h.raw = json!({"name": text(&m["name"]),
                       "credit_note": m["move_type"] == "out_refund"});
        out.push(h);
    }
    for l in lines {
        let (Some(id), Some(inv)) = (id_text(&l["id"]), m2o(&l["move_id"])) else {
            continue;
        };
        let mut r = line(
            &inv,
            id,
            json!({"account": m2o(&l["account_id"]), "price_unit": dec(&l["price_unit"]).map(|d| d.to_string()),
                   "label": text(&l["name"])}),
        );
        r.item_ref = m2o(&l["product_id"]);
        r.uom_ref = m2o(&l["product_uom_id"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["price_subtotal"]);
        out.push(r);
    }
    out
}

/// NetSuite subsidiary `subsidiary`: posted invoices (`CustInvc`) and credit memos (`CustCred`) to
/// customer `partner` and their item lines, by SuiteQL. Amounts are as stored (income lines
/// negative); SQL takes the absolute value. Header amount NULL: SQL sums the lines.
pub async fn netsuite_invoices(
    c: &netsuite::Client,
    subsidiary: &str,
    partner: &str,
) -> Result<Fetched, ProviderError> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(subsidiary) || !digits(partner) {
        return Err(crate::workflows::wf05_report::read::unreadable(
            "subsidiary or customer id",
        ));
    }
    let heads = c
        .suiteql(
            &format!(
                "SELECT t.id, t.tranid, t.entity, BUILTIN.DF(t.currency) AS currency, t.trandate, \
                 t.type FROM transaction t JOIN transactionline m ON m.transaction = t.id \
                 AND m.mainline = 'T' WHERE t.type IN ('CustInvc', 'CustCred') \
                 AND t.posting = 'T' AND t.entity = {partner} AND m.subsidiary = {subsidiary} \
                 ORDER BY t.id"
            ),
            MAX_INVOICES,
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
                 tl.netamount, tl.memo, tal.account FROM transactionline tl \
                 LEFT JOIN transactionaccountingline tal ON tal.transaction = tl.transaction \
                 AND tal.transactionline = tl.id WHERE tl.transaction IN ({}) \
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

/// SuiteQL rows → records (pure).
pub fn netsuite_records(heads: &[Value], lines: &[Value]) -> Vec<NewRecord> {
    let mut out = vec![];
    for h in heads {
        let Some(id) = id_text(&h["id"]) else {
            continue;
        };
        let mut r = header(id, id_text(&h["entity"]), text(&h["currency"]));
        r.doc_date = ns_date(&h["trandate"]);
        r.raw = json!({"name": text(&h["tranid"]), "credit_note": h["type"] == "CustCred"});
        out.push(r);
    }
    for l in lines {
        let (Some(id), Some(inv)) = (id_text(&l["id"]), id_text(&l["transaction"])) else {
            continue;
        };
        let mut r = line(
            &inv,
            format!("{inv}:{id}"),
            json!({"account": id_text(&l["account"]), "price_unit": dec(&l["rate"]).map(|d| d.to_string()),
                   "label": text(&l["memo"]), "negate": true}),
        );
        r.item_ref = id_text(&l["item"]);
        r.uom_ref = id_text(&l["units"]);
        r.qty = dec(&l["quantity"]);
        r.amount = dec(&l["netamount"]);
        out.push(r);
    }
    out
}

/// ERPNext company `company`: submitted Sales Invoices (returns = credit notes) to `customer`.
pub async fn erpnext_invoices(
    c: &erpnext::Client,
    company: &str,
    customer: &str,
) -> Result<Fetched, ProviderError> {
    let p = c
        .pages(
            "Sales Invoice",
            &json!(["name"]),
            &json!([
                ["company", "=", company],
                ["customer", "=", customer],
                ["docstatus", "=", 1]
            ]),
            "name asc",
            MAX_INVOICES,
        )
        .await?;
    let mut f = Fetched::default();
    f.take(&p);
    for r in &p.rows {
        let Some(name) = text(&r["name"]) else {
            continue;
        };
        let doc = c.get_doc("Sales Invoice", &name).await?;
        f.tally.pages += 1;
        f.records.extend(erpnext_records(&doc));
    }
    Ok(f.done())
}

/// One Sales Invoice document → records (pure).
pub fn erpnext_records(d: &Value) -> Vec<NewRecord> {
    let Some(name) = text(&d["name"]) else {
        return vec![];
    };
    let mut h = header(name.clone(), text(&d["customer"]), text(&d["currency"]));
    h.amount = dec(&d["net_total"]);
    h.doc_date = ns_date(&d["posting_date"]);
    h.raw = json!({"name": name, "credit_note": d["is_return"] == json!(1)});
    let mut out = vec![h];
    for l in d["items"].as_array().into_iter().flatten() {
        let Some(id) = text(&l["name"]) else {
            continue;
        };
        let mut r = line(
            &name,
            id,
            json!({"account": text(&l["income_account"]), "price_unit": dec(&l["net_rate"]).or(dec(&l["rate"])).map(|d| d.to_string()),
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

/// Zoho organization: sent / paid invoices of `customer` (drafts and void skipped) and their
/// lines. Zoho credit notes sit in another module and are not read (D-W11 lists only).
pub async fn zoho_invoices(
    c: &zoho::Client,
    customer: &str,
    calls: usize,
) -> Result<Fetched, ProviderError> {
    let p = c
        .pages("invoices", "invoices", &[("customer_id", customer)], 200, 1)
        .await?;
    let mut f = Fetched::default();
    f.take(&p);
    let open = p
        .rows
        .iter()
        .filter(|r| !matches!(r["status"].as_str(), Some("draft" | "void")))
        .filter_map(|r| id_text(&r["invoice_id"]))
        .take(calls.saturating_sub(1).min(MAX_INVOICES));
    for id in open {
        let v = c.get_json(&format!("invoices/{id}"), &[]).await?;
        f.tally.pages += 1;
        f.records.extend(zoho_records(&v["invoice"]));
    }
    Ok(f.done())
}

/// One Zoho invoice → records (pure).
pub fn zoho_records(d: &Value) -> Vec<NewRecord> {
    let Some(id) = id_text(&d["invoice_id"]) else {
        return vec![];
    };
    let mut h = header(
        id.clone(),
        id_text(&d["customer_id"]),
        text(&d["currency_code"]),
    );
    h.amount = dec(&d["sub_total"]);
    h.doc_date = ns_date(&d["date"]);
    h.raw = json!({"name": text(&d["invoice_number"]), "credit_note": false});
    let mut out = vec![h];
    for l in d["line_items"].as_array().into_iter().flatten() {
        let Some(lid) = id_text(&l["line_item_id"]) else {
            continue;
        };
        let mut r = line(
            &id,
            lid,
            json!({"account": id_text(&l["account_id"]), "price_unit": dec(&l["rate"]).map(|d| d.to_string()),
                   "label": text(&l["name"])}),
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
    fn odoo_rows_become_headers_and_lines_exactly() {
        let moves = [
            json!({"id": 41, "name": "INV/2026/0041", "partner_id": [9, "Mfg Ltd"],
            "currency_id": [1, "KES"], "amount_untaxed": "1160.50", "invoice_date": "2026-12-01",
            "move_type": "out_invoice"}),
        ];
        let lines = [
            json!({"id": 410, "move_id": [41, "INV/2026/0041"], "name": "Maize",
            "product_id": [3, "Maize"], "product_uom_id": [1, "Units"], "quantity": "10.0",
            "price_unit": "116.05", "price_subtotal": "1160.50", "account_id": [700, "Sales"]}),
        ];
        let r = odoo_records(&moves, &lines, &[("1".into(), "KES".into())]);
        assert_eq!(r[0].amount.unwrap().to_string(), "1160.50");
        assert_eq!(r[0].currency_ref.as_deref(), Some("KES"));
        assert_eq!(r[0].raw["credit_note"], false);
        assert_eq!(r[1].parent_ext_id.as_deref(), Some("41"));
        assert_eq!(r[1].raw["account"], "700");
        assert_eq!(r[1].amount.unwrap().to_string(), "1160.50");
    }

    #[test]
    fn netsuite_credit_memo_is_marked() {
        let h = [
            json!({"id": "77", "tranid": "CM-7", "entity": "12", "currency": "KES",
                        "trandate": "2026-12-01", "type": "CustCred"}),
        ];
        let r = netsuite_records(&h, &[]);
        assert_eq!(r[0].raw["credit_note"], true);
        assert!(r[0].amount.is_none());
    }

    #[test]
    fn zoho_invoice_lines_keep_item_totals() {
        let d = json!({"invoice_id": "460000000001", "invoice_number": "INV-1", "customer_id": "55",
            "currency_code": "KES", "sub_total": 300.5, "date": "2026-12-01",
            "line_items": [{"line_item_id": "9", "item_id": "8", "unit": "pcs", "quantity": 2,
                            "rate": 150.25, "item_total": 300.5, "account_id": "1"}]});
        let r = zoho_records(&d);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].amount.unwrap().to_string(), "300.5");
    }
}
