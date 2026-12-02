//! WF-17 provider reads (read-only; GET / `search_read` only): one party's open invoices and open
//! orders in one entity, plus the ERP's own credit limit for display (WAVE2-PLAN §4.9). Field
//! names per A-Q6 / R2-N7, live-unverified (G9). Records carry the open amount as `amount`
//! (ERPNext orders: `grand_total` + raw `per_billed`, the unbilled part is SQL); the customer id
//! is `parent_ext_id`. Sums and comparisons happen in SQL (`repo::store_lines`).

use std::collections::BTreeSet;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, encode},
        providers::{
            erpnext,
            netsuite::{self, RECORD_PATH},
            odoo, zoho,
        },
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

/// NetSuite sales order states that still count as open (refName, R2-N7 meanings unverified).
const NS_OPEN_ORDER: &[&str] = &[
    "Pending Fulfillment",
    "Partially Fulfilled",
    "Pending Billing/Partially Fulfilled",
    "Pending Billing",
];

fn doc(kind: &'static str, id: String, customer: Option<String>) -> NewRecord {
    let mut r = blank(kind, id);
    r.parent_ext_id = customer;
    r
}

/// ERP credit limit of one customer record (`partner` record, amount = the limit).
fn erp_limit(id: String, limit: &Value) -> NewRecord {
    let mut r = blank("partner", id);
    r.amount = dec(limit);
    r.raw = json!({});
    r
}

/// One party's open documents in entity `scope` of the source's connection.
pub async fn open_docs(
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
            detail: "This connection cannot be read for credit exposure.".into(),
            code: None,
            http_status: None,
        }),
    })
}

/// Odoo company `company`: confirmed orders not fully invoiced (`amount_to_invoice`), posted
/// customer invoices not paid (`amount_residual`), the partners' `credit_limit`.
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
    let sos = odoo_rows(
        c,
        "sale.order",
        json!([
            ["partner_id", "in", ids],
            ["company_id", "=", co],
            ["state", "=", "sale"],
            ["invoice_status", "!=", "invoiced"]
        ]),
        &["name", "partner_id", "currency_id", "amount_to_invoice"],
        lim,
        &mut t,
    )
    .await?;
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
        &["name", "partner_id", "currency_id", "amount_residual"],
        lim,
        &mut t,
    )
    .await?;
    // shortcut: credit_limit is company-dependent; read without a company context (display only).
    let partners = odoo_rows(
        c,
        "res.partner",
        json!([["id", "in", ids]]),
        &["credit_limit"],
        lim,
        &mut t,
    )
    .await?;
    let cur: BTreeSet<i64> = sos
        .iter()
        .chain(&invs)
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    let mut records = Vec::with_capacity(sos.len() + invs.len() + partners.len());
    for (kind, rows, field) in [
        ("sales_order", &sos, "amount_to_invoice"),
        ("invoice", &invs, "amount_residual"),
    ] {
        for r in rows {
            let Some(id) = r["id"].as_i64() else { continue };
            let mut d = doc(kind, id.to_string(), m2o(&r["partner_id"]));
            d.currency_ref = iso(&names, r);
            d.amount = dec(&r[field]);
            d.raw = json!({ "name": r["name"] });
            records.push(d);
        }
    }
    for p in &partners {
        if let Some(id) = p["id"].as_i64() {
            records.push(erp_limit(id.to_string(), &p["credit_limit"]));
        }
    }
    Ok(Fetched { records, tally: t }.done())
}

/// NetSuite subsidiary `subsidiary`: invoices with `amountRemaining` > 0, open sales orders
/// (total), each customer's `creditLimit`. The `q` grammar is documented, live-unverified (W2-L8).
pub async fn netsuite_open(
    c: &netsuite::Client,
    subsidiary: &str,
    customers: &[String],
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let who = format!("entity ANY_OF [{}]", customers.join(","));
    let inv_q = format!("{who} AND amountRemaining GREATER 0");
    for (kind, path, q) in [
        ("invoice", "invoice", inv_q.as_str()),
        ("sales_order", "salesOrder", who.as_str()),
    ] {
        let list = fetch::netsuite_pages_capped(c, path, q, lim.page, lim.ceiling).await?;
        for b in ns_bodies(c, path, &list, &mut f).await? {
            let sub = b["subsidiary"].get("id").and_then(id_text);
            let status = b["status"].get("refName").and_then(text);
            let open = kind == "invoice"
                || status
                    .as_deref()
                    .is_some_and(|s| NS_OPEN_ORDER.contains(&s));
            if !open || sub.as_deref().is_some_and(|s| s != subsidiary) {
                continue;
            }
            let Some(id) = id_text(&b["id"]) else {
                continue;
            };
            let mut d = doc(kind, id, b["entity"].get("id").and_then(id_text));
            d.currency_ref = b["currency"]
                .get("refName")
                .and_then(text)
                .or_else(|| b["currency"].get("id").and_then(id_text));
            // shortcut: an order partly billed counts in full (no unbilled total on the header).
            d.amount = dec(&b[if kind == "invoice" {
                "amountRemaining"
            } else {
                "total"
            }]);
            d.state = status;
            d.raw = json!({ "name": b["tranId"] });
            f.records.push(d);
        }
    }
    for id in customers {
        f.tally.pages += 1;
        match c
            .get_json(&format!("{RECORD_PATH}/customer/{}", encode(id)))
            .await
        {
            Ok(b) => f.records.push(erp_limit(id.clone(), &b["creditLimit"])),
            Err(e) if e.class == ErrorClass::NotFound => {}
            Err(e) => return Err(e),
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

/// Zoho: unpaid invoices of each customer (`balance`), sales orders not void, draft, closed or
/// fully invoiced (`total`); filtered here where no filter is documented. Zoho has no limit.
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
    lists.push(("sales_order", "/salesorders", "salesorders", vec![]));
    for (kind, path, node, query) in lists {
        let left = max_calls.saturating_sub(usize::try_from(f.tally.pages).unwrap_or(usize::MAX));
        if left == 0 {
            f.tally.partial = Some(crate::integrations::fetch::Partial::PageLimit);
            break;
        }
        let list = c.pages(path, node, &query, zoho::PER_PAGE, left).await?;
        f.take(&list);
        for r in &list.rows {
            let status = r["status"].as_str().map(str::to_ascii_lowercase);
            let customer = id_text(&r["customer_id"]);
            let (id_f, amount_f, open) = if kind == "invoice" {
                let open = !matches!(status.as_deref(), Some("paid" | "void" | "draft"));
                ("invoice_id", "balance", open)
            } else {
                let done = matches!(status.as_deref(), Some("void" | "draft" | "closed"))
                    || r["invoiced_status"].as_str() == Some("invoiced");
                ("salesorder_id", "total", !done)
            };
            if !open || !customer.as_ref().is_some_and(|c| customers.contains(c)) {
                continue;
            }
            let Some(id) = id_text(&r[id_f]) else {
                continue;
            };
            let mut d = doc(kind, id, customer);
            d.currency_ref = text(&r["currency_code"]);
            d.amount = dec(&r[amount_f]);
            d.doc_date = r["date"].as_str().and_then(|s| ns_date(&json!(s)));
            d.state = status;
            d.raw = json!({ "name": r[if kind == "invoice" { "invoice_number" } else { "salesorder_number" }] });
            f.records.push(d);
        }
    }
    Ok(f.done())
}

/// ERPNext company `company`: submitted invoices with `outstanding_amount` > 0, submitted orders
/// not fully billed (`grand_total`, raw `per_billed`), each customer's `credit_limits` row.
pub async fn erpnext_open(
    c: &erpnext::Client,
    company: &str,
    customers: &[String],
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    for (kind, doctype, amount, filter, fields) in [
        (
            "invoice",
            "Sales Invoice",
            "outstanding_amount",
            json!(["outstanding_amount", ">", 0]),
            json!([
                "name",
                "customer",
                "currency",
                "outstanding_amount",
                "status"
            ]),
        ),
        (
            "sales_order",
            "Sales Order",
            "grand_total",
            json!(["per_billed", "<", 100]),
            json!([
                "name",
                "customer",
                "currency",
                "grand_total",
                "per_billed",
                "status"
            ]),
        ),
    ] {
        let p = c
            .pages(
                doctype,
                &fields,
                &json!([
                    ["customer", "in", customers],
                    ["company", "=", company],
                    ["docstatus", "=", 1],
                    [
                        "status",
                        "not in",
                        ["Closed", "Completed", "On Hold", "Cancelled"]
                    ],
                    filter
                ]),
                "name asc",
                lim.ceiling,
            )
            .await?;
        f.take(&p);
        for r in &p.rows {
            let Some(id) = text(&r["name"]) else { continue };
            let mut d = doc(kind, id.clone(), text(&r["customer"]));
            d.currency_ref = text(&r["currency"]);
            d.amount = dec(&r[amount]);
            d.state = text(&r["status"]);
            d.raw = if kind == "sales_order" {
                json!({ "name": id, "per_billed": dec(&r["per_billed"]).map(|p| p.to_string()) })
            } else {
                json!({ "name": id })
            };
            f.records.push(d);
        }
    }
    for id in customers {
        f.tally.pages += 1;
        let body = match c.get_doc("Customer", id).await {
            Ok(b) => b,
            Err(e) if e.class == ErrorClass::NotFound => continue,
            Err(e) => return Err(e),
        };
        let row = body["credit_limits"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["company"].as_str() == Some(company)));
        if let Some(row) = row {
            f.records.push(erp_limit(id.clone(), &row["credit_limit"]));
        }
    }
    Ok(f.done())
}
