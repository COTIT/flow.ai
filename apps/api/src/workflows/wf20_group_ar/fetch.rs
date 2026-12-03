//! WF-20 provider reads (read-only; GET / `search_read` only): the confirmed customers' open
//! invoices (open amount, invoice and due date) and unapplied customer payments in one entity
//! (WAVE2-PLAN §4.12). Unapplied fields per G9: ERPNext `unallocated_amount` VERIFIED (source);
//! NetSuite `unapplied`, Zoho `unused_amount` and Odoo's receivable-line residual are documented
//! contract only (live-unverified). Records: `invoice` amount = open; `payment` amount = total,
//! qty = unapplied; customer id in `parent_ext_id`, due date in `raw.due_date`.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch,
        providers::{erpnext, netsuite, odoo, zoho},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            LIMITS, Limits,
            read::{Tally, currency_names, dec, id_text, iso, m2o, ns_date, odoo_rows, text},
        },
        wf11_customer_view::{
            fetch::{Fetched, ns_bodies},
            read::blank,
            sources::{Source, zoho_calls},
        },
    },
};

fn doc(
    kind: &'static str,
    id: String,
    customer: Option<String>,
    name: &Value,
    due: Option<NaiveDate>,
) -> NewRecord {
    let mut r = blank(kind, id);
    r.parent_ext_id = customer;
    r.raw = json!({ "name": name, "due_date": due.map(|d| d.to_string()) });
    r
}

/// One entity's open invoices and unapplied payments of `customers`.
pub async fn open_items(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: &Source,
    scope: &str,
    customers: &[String],
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => odoo_open(c, scope, customers, &LIMITS).await,
        Source::NetSuite(c) => netsuite_open(c, scope, customers, &LIMITS).await,
        Source::ErpNext(c) => erpnext_open(c, scope, customers, &LIMITS).await,
        Source::Zoho(c, budget) => match zoho_calls(db, ws, conn, *budget).await? {
            Some(n) => zoho_open(c, customers, n).await,
            None => Err(zoho::budget::exhausted()),
        },
        Source::Fake(p) => Ok(super::fake_rows::open(p, customers)),
        // Office entities are skipped `not_supported` at start; never read here.
        Source::Office(_) => Err(ProviderError {
            class: ErrorClass::Validation,
            detail: "This connection cannot be read for receivables.".into(),
            code: None,
            http_status: None,
        }),
    })
}

/// Unapplied amount of one Odoo payment from its open receivable lines (G9 derived read): the
/// single line's residual in the payment currency, sign flipped. Several lines → None (not
/// matched; the derived read is proven on one line only).
pub fn odoo_unapplied(lines: &[&Value]) -> Option<rust_decimal::Decimal> {
    let [l] = lines else { return None };
    let same = l["currency_id"].get(0).is_some()
        && l["currency_id"].get(0) == l["company_currency_id"].get(0);
    dec(&l[if same {
        "amount_residual"
    } else {
        "amount_residual_currency"
    }])
    .map(|d| -d)
}

/// Odoo company `company`: posted customer invoices not paid (`amount_residual`), inbound customer
/// payments not reconciled, their open receivable lines (`account.move.line.payment_id`).
pub async fn odoo_open(
    c: &odoo::Client,
    company: &str,
    customers: &[String],
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let ids: Vec<i64> = customers.iter().filter_map(|s| s.parse().ok()).collect();
    let co: i64 = company
        .parse()
        .map_err(|_| crate::workflows::wf05_report::read::unreadable("company id"))?;
    let mut t = Tally::default();
    let invs = odoo_rows(
        c,
        "account.move",
        json!([
            ["partner_id", "in", ids],
            ["company_id", "=", co],
            ["move_type", "=", "out_invoice"],
            ["state", "=", "posted"],
            ["payment_state", "in", ["not_paid", "partial"]]
        ]),
        &[
            "name",
            "partner_id",
            "currency_id",
            "amount_residual",
            "invoice_date",
            "invoice_date_due",
        ],
        lim,
        &mut t,
    )
    .await?;
    let pays = odoo_rows(
        c,
        "account.payment",
        json!([
            ["partner_id", "in", ids],
            ["company_id", "=", co],
            ["payment_type", "=", "inbound"],
            ["partner_type", "=", "customer"],
            ["state", "in", ["in_process", "paid"]],
            ["is_reconciled", "=", false]
        ]),
        &["name", "partner_id", "currency_id", "amount", "date"],
        lim,
        &mut t,
    )
    .await?;
    let pay_ids: Vec<i64> = pays.iter().filter_map(|p| p["id"].as_i64()).collect();
    let lines = if pay_ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "account.move.line",
            json!([
                ["payment_id", "in", pay_ids],
                ["account_id.account_type", "=", "asset_receivable"],
                ["reconciled", "=", false]
            ]),
            &[
                "payment_id",
                "currency_id",
                "company_currency_id",
                "amount_residual",
                "amount_residual_currency",
            ],
            lim,
            &mut t,
        )
        .await?
    };
    let cur: BTreeSet<i64> = invs
        .iter()
        .chain(&pays)
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    let day = |v: &Value| ns_date(v);
    let mut records = Vec::with_capacity(invs.len() + pays.len());
    for r in &invs {
        let Some(id) = r["id"].as_i64() else { continue };
        let mut d = doc(
            "invoice",
            id.to_string(),
            m2o(&r["partner_id"]),
            &r["name"],
            day(&r["invoice_date_due"]),
        );
        d.currency_ref = iso(&names, r);
        d.amount = dec(&r["amount_residual"]);
        d.doc_date = day(&r["invoice_date"]);
        records.push(d);
    }
    for p in &pays {
        let Some(id) = p["id"].as_i64() else { continue };
        let mine: Vec<&Value> = lines
            .iter()
            .filter(|l| l["payment_id"].get(0).and_then(Value::as_i64) == Some(id))
            .collect();
        let mut d = doc(
            "payment",
            id.to_string(),
            m2o(&p["partner_id"]),
            &p["name"],
            None,
        );
        d.currency_ref = iso(&names, p);
        d.amount = dec(&p["amount"]);
        d.qty = odoo_unapplied(&mine);
        d.doc_date = day(&p["date"]);
        records.push(d);
    }
    Ok(Fetched { records, tally: t }.done())
}

/// NetSuite subsidiary `subsidiary`: invoices with `amountRemaining` > 0 and customer payments with
/// `unapplied` > 0. The `q` grammar and `unapplied` meaning are documented, live-unverified (G9).
pub async fn netsuite_open(
    c: &netsuite::Client,
    subsidiary: &str,
    customers: &[String],
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let ids = customers.join(",");
    let inv_q = format!("entity ANY_OF [{ids}] AND amountRemaining GREATER 0");
    let pay_q = format!("customer ANY_OF [{ids}] AND unapplied GREATER 0");
    for (kind, path, q) in [
        ("invoice", "invoice", inv_q),
        ("payment", "customerPayment", pay_q),
    ] {
        let list = fetch::netsuite_pages_capped(c, path, &q, lim.page, lim.ceiling).await?;
        for b in ns_bodies(c, path, &list, &mut f).await? {
            let sub = b["subsidiary"].get("id").and_then(id_text);
            if sub.as_deref().is_some_and(|s| s != subsidiary) {
                continue;
            }
            let Some(id) = id_text(&b["id"]) else {
                continue;
            };
            let who = if kind == "invoice" {
                "entity"
            } else {
                "customer"
            };
            let due = if kind == "invoice" {
                ns_date(&b["dueDate"])
            } else {
                None
            };
            let mut d = doc(
                kind,
                id,
                b[who].get("id").and_then(id_text),
                &b["tranId"],
                due,
            );
            d.currency_ref = b["currency"]
                .get("refName")
                .and_then(text)
                .or_else(|| b["currency"].get("id").and_then(id_text));
            d.doc_date = ns_date(&b["tranDate"]);
            if kind == "invoice" {
                d.amount = dec(&b["amountRemaining"]);
            } else {
                d.amount = dec(&b["payment"]);
                d.qty = dec(&b["unapplied"]);
            }
            f.records.push(d);
        }
    }
    Ok(f.done())
}

/// `(kind, path, node, query)` of one Zoho list.
type ZohoList<'a> = (
    &'static str,
    &'static str,
    &'static str,
    Vec<(&'static str, &'a str)>,
);

/// Zoho: unpaid invoices of each customer (`balance`, `due_date`) and customer payments with
/// `unused_amount` > 0 (no customer-id filter documented: one list, filtered here).
pub async fn zoho_open(
    c: &zoho::Client,
    customers: &[String],
    max_calls: usize,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let mut lists: Vec<ZohoList<'_>> = customers
        .iter()
        .map(|id| {
            (
                "invoice",
                "/invoices",
                "invoices",
                vec![("customer_id", id.as_str())],
            )
        })
        .collect();
    lists.push(("payment", "/customerpayments", "customerpayments", vec![]));
    for (kind, path, node, query) in lists {
        let left = max_calls.saturating_sub(usize::try_from(f.tally.pages).unwrap_or(usize::MAX));
        if left == 0 {
            f.tally.partial = Some(crate::integrations::fetch::Partial::PageLimit);
            break;
        }
        let list = c.pages(path, node, &query, zoho::PER_PAGE, left).await?;
        f.take(&list);
        for r in &list.rows {
            let customer = id_text(&r["customer_id"]);
            if !customer.as_ref().is_some_and(|c| customers.contains(c)) {
                continue;
            }
            let (id_f, name_f) = if kind == "invoice" {
                let status = r["status"].as_str().map(str::to_ascii_lowercase);
                if matches!(status.as_deref(), Some("paid" | "void" | "draft")) {
                    continue;
                }
                ("invoice_id", "invoice_number")
            } else {
                ("payment_id", "payment_number")
            };
            let Some(id) = id_text(&r[id_f]) else {
                continue;
            };
            let due = if kind == "invoice" {
                ns_date(&r["due_date"])
            } else {
                None
            };
            let mut d = doc(kind, id, customer, &r[name_f], due);
            d.currency_ref = text(&r["currency_code"]);
            d.doc_date = ns_date(&r["date"]);
            if kind == "invoice" {
                d.amount = dec(&r["balance"]);
            } else {
                d.amount = dec(&r["amount"]);
                d.qty = dec(&r["unused_amount"]);
            }
            f.records.push(d);
        }
    }
    Ok(f.done())
}

/// ERPNext company `company`: submitted Sales Invoices with `outstanding_amount` > 0 and submitted
/// Payment Entries (Receive, Customer) with `unallocated_amount` > 0 (G9 VERIFIED, source).
pub async fn erpnext_open(
    c: &erpnext::Client,
    company: &str,
    customers: &[String],
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let inv = c
        .pages(
            "Sales Invoice",
            &json!([
                "name",
                "customer",
                "currency",
                "outstanding_amount",
                "posting_date",
                "due_date"
            ]),
            &json!([
                ["customer", "in", customers],
                ["company", "=", company],
                ["docstatus", "=", 1],
                ["outstanding_amount", ">", 0]
            ]),
            "name asc",
            lim.ceiling,
        )
        .await?;
    f.take(&inv);
    for r in &inv.rows {
        let Some(id) = text(&r["name"]) else { continue };
        let mut d = doc(
            "invoice",
            id,
            text(&r["customer"]),
            &r["name"],
            ns_date(&r["due_date"]),
        );
        d.currency_ref = text(&r["currency"]);
        d.amount = dec(&r["outstanding_amount"]);
        d.doc_date = ns_date(&r["posting_date"]);
        f.records.push(d);
    }
    let pay = c
        .pages(
            "Payment Entry",
            &json!([
                "name",
                "party",
                "paid_from_account_currency",
                "paid_amount",
                "unallocated_amount",
                "posting_date"
            ]),
            &json!([
                ["payment_type", "=", "Receive"],
                ["party_type", "=", "Customer"],
                ["party", "in", customers],
                ["company", "=", company],
                ["docstatus", "=", 1],
                ["unallocated_amount", ">", 0]
            ]),
            "name asc",
            lim.ceiling,
        )
        .await?;
    f.take(&pay);
    for r in &pay.rows {
        let Some(id) = text(&r["name"]) else { continue };
        let mut d = doc("payment", id, text(&r["party"]), &r["name"], None);
        d.currency_ref = text(&r["paid_from_account_currency"]);
        d.amount = dec(&r["paid_amount"]);
        d.qty = dec(&r["unallocated_amount"]);
        d.doc_date = ns_date(&r["posting_date"]);
        f.records.push(d);
    }
    Ok(f.done())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn wf20_odoo_unapplied_from_one_receivable_line() {
        let same = json!({"currency_id": [1, "KES"], "company_currency_id": [1, "KES"],
            "amount_residual": "-500.00", "amount_residual_currency": "-1.00"});
        assert_eq!(odoo_unapplied(&[&same]).unwrap().to_string(), "500.00");
        let foreign = json!({"currency_id": [2, "USD"], "company_currency_id": [1, "KES"],
            "amount_residual": "-64500.00", "amount_residual_currency": "-500.00"});
        assert_eq!(odoo_unapplied(&[&foreign]).unwrap().to_string(), "500.00");
        assert_eq!(
            odoo_unapplied(&[&same, &foreign]),
            None,
            "several lines: not guessed"
        );
        assert_eq!(odoo_unapplied(&[]), None);
    }
}
