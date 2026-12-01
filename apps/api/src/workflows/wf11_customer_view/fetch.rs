//! WF-11 provider reads (read-only; GET / `search_read` only): customer masters for the party
//! scan and one party's documents in a date window for a run. Rows are mapped by `read`; storing
//! is the caller's job. Filters a provider does not document are applied here, after the list.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use serde_json::{Value, json};

use super::read;
use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, Pages, Partial, encode},
        providers::{
            erpnext,
            netsuite::{self, RECORD_PATH},
            odoo, zoho,
        },
        snapshot::NewRecord,
    },
    workflows::wf05_report::{
        Limits,
        read::{RECORD_CAP, Tally, currency_names, id_text, iso, odoo_rows, unreadable},
    },
};

/// The documents a customer view shows (contracts §16.11 `CustomerView.totals[].kind`).
pub const DOC_KINDS: [&str; 3] = ["sales_order", "delivery", "invoice"];

/// Records read plus the read's tally.
#[derive(Debug, Default)]
pub struct Fetched {
    pub records: Vec<NewRecord>,
    pub tally: Tally,
}

impl Fetched {
    fn take(&mut self, p: &Pages) {
        self.tally.pages += p.pages;
        self.tally.partial = self.tally.partial.or(p.partial);
    }

    fn done(mut self) -> Self {
        self.tally.rows = i32::try_from(self.records.len()).unwrap_or(i32::MAX);
        self
    }
}

fn day(v: &Value, field: &str) -> Option<NaiveDate> {
    v[field]
        .as_str()
        .and_then(|s| NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok())
}

// ---------- Odoo ----------

/// Odoo customers: `res.partner` with `customer_rank > 0` (G5).
pub async fn odoo_partners(c: &odoo::Client, lim: &Limits) -> Result<Fetched, ProviderError> {
    let mut t = Tally::default();
    let rows = odoo_rows(
        c,
        "res.partner",
        json!([["customer_rank", ">", 0]]),
        &["name", "vat", "email", "write_date"],
        lim,
        &mut t,
    )
    .await?;
    let records = rows
        .iter()
        .map(read::odoo_partner)
        .collect::<Result<_, _>>()?;
    Ok(Fetched { records, tally: t }.done())
}

/// One party's Odoo documents in company `company` dated `from..=to`: sale orders (not
/// cancelled), done outgoing pickings, posted customer invoices.
pub async fn odoo_docs(
    c: &odoo::Client,
    company: &str,
    customers: &[String],
    (from, to): (NaiveDate, NaiveDate),
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let ids: Vec<i64> = customers.iter().filter_map(|s| s.parse().ok()).collect();
    let co: i64 = company.parse().map_err(|_| unreadable("company id"))?;
    let (lo, hi) = (from.to_string(), (to + chrono::Days::new(1)).to_string());
    let mut t = Tally::default();
    let base = |field: &str| {
        json!([
            ["partner_id", "in", ids],
            ["company_id", "=", co],
            [field, ">=", lo],
            [field, "<", hi]
        ])
    };
    let mut so_dom = base("date_order");
    so_dom
        .as_array_mut()
        .into_iter()
        .for_each(|d| d.push(json!(["state", "!=", "cancel"])));
    let sos = odoo_rows(
        c,
        "sale.order",
        so_dom,
        &[
            "name",
            "partner_id",
            "currency_id",
            "amount_total",
            "date_order",
            "state",
            "write_date",
        ],
        lim,
        &mut t,
    )
    .await?;
    let mut pk_dom = base("date_done");
    pk_dom.as_array_mut().into_iter().for_each(|d| {
        d.push(json!(["picking_type_code", "=", "outgoing"]));
        d.push(json!(["state", "=", "done"]));
    });
    let picks = odoo_rows(
        c,
        "stock.picking",
        pk_dom,
        &["name", "partner_id", "date_done", "state", "write_date"],
        lim,
        &mut t,
    )
    .await?;
    let mut inv_dom = base("invoice_date");
    inv_dom.as_array_mut().into_iter().for_each(|d| {
        d.push(json!(["move_type", "=", "out_invoice"]));
        d.push(json!(["state", "=", "posted"]));
    });
    let invs = odoo_rows(
        c,
        "account.move",
        inv_dom,
        &[
            "name",
            "partner_id",
            "currency_id",
            "amount_total",
            "invoice_date",
            "state",
            "write_date",
        ],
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
    let mut records = Vec::with_capacity(sos.len() + picks.len() + invs.len());
    for r in &sos {
        records.push(read::odoo_doc("sales_order", r, iso(&names, r))?);
    }
    for r in &picks {
        records.push(read::odoo_doc("delivery", r, None)?);
    }
    for r in &invs {
        records.push(read::odoo_doc("invoice", r, iso(&names, r))?);
    }
    Ok(Fetched { records, tally: t }.done())
}

// ---------- NetSuite ----------

/// One record body by id; 404 = gone (skipped).
async fn ns_get(
    c: &netsuite::Client,
    path: &str,
    id: &str,
) -> Result<Option<Value>, ProviderError> {
    match c
        .get_json(&format!("{RECORD_PATH}/{path}/{}", encode(id)))
        .await
    {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.class == ErrorClass::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Read each listed id one by one, at most [`RECORD_CAP`] per read (then `page_limit`).
async fn ns_bodies(
    c: &netsuite::Client,
    path: &str,
    list: &Pages,
    f: &mut Fetched,
) -> Result<Vec<Value>, ProviderError> {
    f.take(list);
    let mut out = Vec::with_capacity(list.rows.len());
    for item in &list.rows {
        if f.tally.pages >= RECORD_CAP {
            f.tally.partial = f.tally.partial.or(Some(Partial::PageLimit));
            break;
        }
        let id = id_text(&item["id"]).ok_or_else(|| unreadable("record id"))?;
        f.tally.pages += 1;
        if let Some(b) = ns_get(c, path, &id).await? {
            out.push(b);
        }
    }
    Ok(out)
}

/// NetSuite active customers, each read for name, tax id, email (G5).
pub async fn netsuite_partners(
    c: &netsuite::Client,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let list =
        fetch::netsuite_pages_capped(c, "customer", "isInactive IS false", lim.page, lim.ceiling)
            .await?;
    for b in ns_bodies(c, "customer", &list, &mut f).await? {
        f.records.push(read::netsuite_partner(&b)?);
    }
    Ok(f.done())
}

/// One party's NetSuite transactions in subsidiary `subsidiary` dated `from..=to`. The list filter
/// `entity ANY_OF` is documented grammar, live-unverified (W2-L8); subsidiary is checked on the body.
pub async fn netsuite_docs(
    c: &netsuite::Client,
    subsidiary: &str,
    customers: &[String],
    (from, to): (NaiveDate, NaiveDate),
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let q = format!(
        "entity ANY_OF [{}] AND tranDate ON_OR_AFTER \"{from}\" AND tranDate ON_OR_BEFORE \"{to}\"",
        customers.join(",")
    );
    for (kind, path) in [
        ("sales_order", "salesOrder"),
        ("delivery", "itemFulfillment"),
        ("invoice", "invoice"),
    ] {
        let list = fetch::netsuite_pages_capped(c, path, &q, lim.page, lim.ceiling).await?;
        for b in ns_bodies(c, path, &list, &mut f).await? {
            let sub = b["subsidiary"].get("id").and_then(id_text);
            if sub.as_deref().is_none_or(|s| s == subsidiary) {
                f.records.push(read::netsuite_doc(kind, &b)?);
            }
        }
    }
    Ok(f.done())
}

// ---------- Zoho Inventory ----------

/// Zoho active customers from the contacts list (no `contact_type` filter documented: vendors
/// dropped here), at most `max_calls` calls.
pub async fn zoho_partners(c: &zoho::Client, max_calls: usize) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let list = c
        .pages(
            "/contacts",
            "contacts",
            &[("filter_by", "Status.Active")],
            zoho::PER_PAGE,
            max_calls,
        )
        .await?;
    f.take(&list);
    for r in &list.rows {
        if let Some(p) = read::zoho_partner(r)? {
            f.records.push(p);
        }
    }
    Ok(f.done())
}

/// One party's Zoho documents dated `from..=to` from list rows: sales orders and invoices (no
/// customer or date filter documented: filtered here), packages (`date_start`/`date_end`).
/// `max_calls` is shared by the three lists; past it the read is `partial(page_limit)`.
pub async fn zoho_docs(
    c: &zoho::Client,
    customers: &[String],
    (from, to): (NaiveDate, NaiveDate),
    max_calls: usize,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let (lo, hi) = (from.to_string(), to.to_string());
    for (kind, path, node, query) in [
        ("sales_order", "/salesorders", "salesorders", vec![]),
        ("invoice", "/invoices", "invoices", vec![]),
        (
            "delivery",
            "/packages",
            "packages",
            vec![("date_start", lo.as_str()), ("date_end", hi.as_str())],
        ),
    ] {
        let left = max_calls.saturating_sub(usize::try_from(f.tally.pages).unwrap_or(usize::MAX));
        if left == 0 {
            f.tally.partial = Some(Partial::PageLimit);
            break;
        }
        let list = c.pages(path, node, &query, zoho::PER_PAGE, left).await?;
        f.take(&list);
        for r in &list.rows {
            let mine = id_text(&r["customer_id"]).is_some_and(|id| customers.contains(&id));
            let dated = day(r, "date").is_some_and(|d| (from..=to).contains(&d));
            let live = !matches!(
                r["status"].as_str().map(str::to_ascii_lowercase).as_deref(),
                Some("void" | "draft")
            );
            if mine && dated && live {
                f.records.push(read::zoho_doc(kind, r)?);
            }
        }
    }
    Ok(f.done())
}

// ---------- ERPNext ----------

/// ERPNext enabled customers (`tax_id`, `email_id` per G5).
pub async fn erpnext_partners(c: &erpnext::Client, lim: &Limits) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let p = c
        .pages(
            "Customer",
            &json!(["name", "customer_name", "tax_id", "email_id", "modified"]),
            &json!([["disabled", "=", 0]]),
            "modified asc",
            lim.ceiling,
        )
        .await?;
    f.take(&p);
    for r in &p.rows {
        f.records.push(read::erpnext_partner(r)?);
    }
    Ok(f.done())
}

/// One party's submitted ERPNext documents in company `company` dated `from..=to`.
pub async fn erpnext_docs(
    c: &erpnext::Client,
    company: &str,
    customers: &[String],
    (from, to): (NaiveDate, NaiveDate),
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    for (kind, doctype, date) in [
        ("sales_order", "Sales Order", "transaction_date"),
        ("delivery", "Delivery Note", "posting_date"),
        ("invoice", "Sales Invoice", "posting_date"),
    ] {
        let p = c
            .pages(
                doctype,
                &json!([
                    "name",
                    "customer",
                    "currency",
                    "grand_total",
                    date,
                    "status"
                ]),
                &json!([
                    ["customer", "in", customers],
                    ["company", "=", company],
                    ["docstatus", "=", 1],
                    [date, "between", [from.to_string(), to.to_string()]]
                ]),
                "name asc",
                lim.ceiling,
            )
            .await?;
        f.take(&p);
        for r in &p.rows {
            f.records.push(read::erpnext_doc(kind, r)?);
        }
    }
    Ok(f.done())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::integrations::providers::zoho::fake;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn contacts(n: usize) -> Vec<Value> {
        (0..n)
            .map(|i| {
                json!({"contact_id": format!("46{i}"), "contact_name": format!("C{i}"),
                       "contact_type": if i % 2 == 0 { "customer" } else { "vendor" },
                       "email": format!("c{i}@x.io")})
            })
            .collect()
    }

    #[tokio::test]
    async fn wf11_zoho_scan_respects_budget() {
        let (base, z) = fake::start().await;
        z.lock()
            .unwrap()
            .lists
            .insert("contacts".into(), contacts(450));
        let c = fake::client(&base);
        // 450 rows = 3 pages of 200; a budget of 2 calls stops after page 2, labelled
        let f = zoho_partners(&c, 2).await.unwrap();
        assert_eq!(f.tally.pages, 2);
        assert_eq!(f.tally.partial, Some(Partial::PageLimit));
        assert_eq!(f.records.len(), 200, "customers only, of 400 rows read");
        assert_eq!(fake::api_calls(&z).len(), 2);
        let all = zoho_partners(&c, 10).await.unwrap();
        assert_eq!((all.tally.partial, all.records.len()), (None, 225));
    }

    #[tokio::test]
    async fn wf11_zoho_docs_filter_customer_date_status_and_share_budget() {
        let (base, z) = fake::start().await;
        {
            let mut s = z.lock().unwrap();
            s.lists.insert(
                "salesorders".into(),
                vec![
                    json!({"salesorder_id": "1", "customer_id": "460", "date": "2026-11-03",
                           "status": "confirmed", "total": 10, "currency_code": "KES"}),
                    json!({"salesorder_id": "2", "customer_id": "999", "date": "2026-11-03",
                           "status": "confirmed", "total": 10}),
                    json!({"salesorder_id": "3", "customer_id": "460", "date": "2026-10-01",
                           "status": "confirmed", "total": 10}),
                    json!({"salesorder_id": "4", "customer_id": "460", "date": "2026-11-04",
                           "status": "void", "total": 10}),
                ],
            );
            s.lists.insert(
                "invoices".into(),
                vec![json!({"invoice_id": "5",
                "customer_id": "460", "date": "2026-11-05", "status": "sent", "total": "116.00",
                "currency_code": "KES"})],
            );
            s.lists.insert("packages".into(), vec![]);
        }
        let c = fake::client(&base);
        let win = (d("2026-11-01"), d("2026-11-30"));
        let f = zoho_docs(&c, &["460".into()], win, 10).await.unwrap();
        let got: Vec<_> = f
            .records
            .iter()
            .map(|r| (r.kind, r.ext_id.as_str()))
            .collect();
        assert_eq!(got, [("sales_order", "1"), ("invoice", "5")]);
        assert!(fake::api_calls(&z).iter().any(|s| s.path.ends_with("/packages")
            && s.query.contains("date_start=2026-11-01")));
        let cut = zoho_docs(&c, &["460".into()], win, 1).await.unwrap();
        assert_eq!(
            (cut.tally.pages, cut.tally.partial),
            (1, Some(Partial::PageLimit))
        );
    }
}
