//! WF-17 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed:
//! Odoo customer 7 "Duka Bora Ltd" has open order S00003 (1000.00 KES to invoice) and unpaid
//! invoice INV/2026/0005 (1160.50 KES), Odoo limit 2000; customer 8 an unpaid 90.00 KES invoice.
//! ERPNext "CUST-0001" has unpaid ACC-SINV-2026-00001 (500.00 KES), order SAL-ORD-2026-00002
//! (800.00 KES, 50 % billed: 400.00 open in SQL) and unpaid ACC-SINV-2026-00002 (120.00 USD).
//! Duka Bora's group exposure: 3060.50 KES and 120.00 USD.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::json;

use crate::workflows::{
    wf05_report::read::Tally,
    wf11_customer_view::{fetch::Fetched, read::blank},
};

/// `(kind, ext id, customer, name, currency, amount, per_billed)`.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
);

fn rows(provider: &str) -> &'static [Row] {
    match provider {
        "odoo" => &[
            ("sales_order", "3", "7", "S00003", "KES", "1000.00", None),
            ("invoice", "5", "7", "INV/2026/0005", "KES", "1160.50", None),
            ("invoice", "6", "8", "INV/2026/0006", "KES", "90.00", None),
        ],
        "erpnext" => &[
            (
                "invoice",
                "ACC-SINV-2026-00001",
                "CUST-0001",
                "ACC-SINV-2026-00001",
                "KES",
                "500.00",
                None,
            ),
            (
                "sales_order",
                "SAL-ORD-2026-00002",
                "CUST-0001",
                "SAL-ORD-2026-00002",
                "KES",
                "800.00",
                Some("50"),
            ),
            (
                "invoice",
                "ACC-SINV-2026-00002",
                "CUST-0001",
                "ACC-SINV-2026-00002",
                "USD",
                "120.00",
                None,
            ),
        ],
        _ => &[],
    }
}

/// `(customer, ERP credit limit)`.
fn limits(provider: &str) -> &'static [(&'static str, &'static str)] {
    match provider {
        "odoo" => &[("7", "2000.00")],
        _ => &[],
    }
}

/// The fake provider's open documents of `customers`.
pub fn open(provider: &str, customers: &[String]) -> Fetched {
    let mine = |c: &str| customers.iter().any(|x| x == c);
    let mut records: Vec<_> = rows(provider)
        .iter()
        .filter(|r| mine(r.2))
        .map(|(kind, id, cust, name, cur, amount, billed)| {
            let mut r = blank(kind, (*id).to_owned());
            r.parent_ext_id = Some((*cust).to_owned());
            r.currency_ref = Some((*cur).to_owned());
            r.amount = Decimal::from_str(amount).ok();
            r.raw = json!({ "name": name, "per_billed": billed });
            r
        })
        .collect();
    for (cust, limit) in limits(provider).iter().filter(|l| mine(l.0)) {
        let mut r = blank("partner", (*cust).to_owned());
        r.amount = Decimal::from_str(limit).ok();
        r.raw = json!({});
        records.push(r);
    }
    let rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    Fetched {
        records,
        tally: Tally {
            pages: 1,
            rows,
            partial: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wf17_fake_rows_filter_customer() {
        assert_eq!(open("odoo", &["7".into()]).records.len(), 3);
        assert_eq!(open("erpnext", &["CUST-0001".into()]).records.len(), 3);
        assert!(open("odoo", &["9".into()]).records.is_empty());
        assert!(open("zoho_inventory", &["7".into()]).records.is_empty());
    }
}
