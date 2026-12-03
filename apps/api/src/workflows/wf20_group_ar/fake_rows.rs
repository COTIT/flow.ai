//! WF-20 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Dates
//! are relative to today so ageing stays stable. Odoo customer 7 "Duka Bora Ltd": open invoice
//! INV/2026/0005 (1160.50 KES, 15 days past due), unapplied payments PBNK1/2026/00011 (500.00 KES)
//! and PBNK1/2026/00013 (90.00 KES); customer 8 an open 90.00 KES invoice. ERPNext "CUST-0001":
//! open ACC-SINV-2026-00001 (500.00 KES, 70 days past due), ACC-SINV-2026-00002 (120.00 USD, no
//! due date, 120 days old), unapplied ACC-PAY-2026-00001 (75.00 KES); "CUST-0002" open
//! ACC-SINV-2026-00003 (90.00 KES). So Odoo's 500.00 payment is probably for ERPNext's invoice.

use std::str::FromStr;

use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use serde_json::json;

use crate::workflows::{
    wf05_report::read::Tally,
    wf11_customer_view::{fetch::Fetched, read::blank},
};

/// `(kind, ext id, customer, name, currency, amount, unapplied, days ago, due in days)`.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    i64,
    Option<i64>,
);

fn rows(provider: &str) -> &'static [Row] {
    match provider {
        "odoo" => &[
            (
                "invoice",
                "5",
                "7",
                "INV/2026/0005",
                "KES",
                "1160.50",
                None,
                45,
                Some(-15),
            ),
            (
                "invoice",
                "6",
                "8",
                "INV/2026/0006",
                "KES",
                "90.00",
                None,
                10,
                Some(20),
            ),
            (
                "payment",
                "11",
                "7",
                "PBNK1/2026/00011",
                "KES",
                "500.00",
                Some("500.00"),
                3,
                None,
            ),
            (
                "payment",
                "13",
                "7",
                "PBNK1/2026/00013",
                "KES",
                "90.00",
                Some("90.00"),
                2,
                None,
            ),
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
                100,
                Some(-70),
            ),
            (
                "invoice",
                "ACC-SINV-2026-00002",
                "CUST-0001",
                "ACC-SINV-2026-00002",
                "USD",
                "120.00",
                None,
                120,
                None,
            ),
            (
                "invoice",
                "ACC-SINV-2026-00003",
                "CUST-0002",
                "ACC-SINV-2026-00003",
                "KES",
                "90.00",
                None,
                5,
                Some(25),
            ),
            (
                "payment",
                "ACC-PAY-2026-00001",
                "CUST-0001",
                "ACC-PAY-2026-00001",
                "KES",
                "300.00",
                Some("75.00"),
                1,
                None,
            ),
        ],
        _ => &[],
    }
}

/// The fake provider's open invoices and unapplied payments of `customers`.
pub fn open(provider: &str, customers: &[String]) -> Fetched {
    let today = Utc::now().date_naive();
    let records: Vec<_> = rows(provider)
        .iter()
        .filter(|r| customers.iter().any(|c| c == r.2))
        .map(|(kind, id, cust, name, cur, amount, unapplied, ago, due)| {
            let mut r = blank(kind, (*id).to_owned());
            r.parent_ext_id = Some((*cust).to_owned());
            r.currency_ref = Some((*cur).to_owned());
            r.amount = Decimal::from_str(amount).ok();
            r.qty = unapplied.and_then(|u| Decimal::from_str(u).ok());
            r.doc_date = Some(today - Duration::days(*ago));
            let due = due.map(|d| (today + Duration::days(d)).to_string());
            r.raw = json!({ "name": name, "due_date": due });
            r
        })
        .collect();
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
    fn wf20_fake_rows_filter_customer() {
        let o = open("odoo", &["7".into()]);
        assert_eq!(o.records.len(), 3);
        let p = o.records.iter().find(|r| r.kind == "payment").unwrap();
        assert_eq!(p.qty.unwrap().to_string(), "500.00");
        assert!(open("odoo", &["9".into()]).records.is_empty());
        assert!(open("zoho_inventory", &["7".into()]).records.is_empty());
    }
}
