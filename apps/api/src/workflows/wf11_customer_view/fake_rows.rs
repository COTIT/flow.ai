//! WF-11 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed
//! and deterministic: Odoo customer 7 "Duka Bora Ltd" and ERPNext "CUST-0001" "Duka Bora" share tax
//! id P051234567X (written two ways, normalised in SQL); in November 2026 Odoo has order S00003,
//! delivery WH/OUT/00004 and invoice INV/2026/0005, ERPNext invoice ACC-SINV-2026-00001.

use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;

use super::{fetch::Fetched, read};
use crate::{integrations::snapshot::NewRecord, workflows::wf05_report::read::Tally};

/// `(ext id, name, tax id, email)` per provider.
fn customers(
    provider: &str,
) -> &'static [(
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
)] {
    match provider {
        "odoo" => &[
            (
                "7",
                "Duka Bora Ltd",
                Some("P051-234.567X"),
                Some("ap@dukabora.co.ke"),
            ),
            ("8", "Solo Ltd", None, Some("solo@example.com")),
        ],
        "erpnext" => &[("CUST-0001", "Duka Bora", Some("p051 234 567x"), None)],
        _ => &[],
    }
}

/// `(kind, ext id, customer, name, date, currency, amount)` per provider.
#[allow(clippy::type_complexity)]
fn documents(
    provider: &str,
) -> &'static [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
)] {
    match provider {
        "odoo" => &[
            (
                "sales_order",
                "3",
                "7",
                "S00003",
                "2026-11-02",
                Some("KES"),
                Some("1000.00"),
            ),
            (
                "delivery",
                "4",
                "7",
                "WH/OUT/00004",
                "2026-11-04",
                None,
                None,
            ),
            (
                "invoice",
                "5",
                "7",
                "INV/2026/0005",
                "2026-11-03",
                Some("KES"),
                Some("1160.50"),
            ),
            (
                "invoice",
                "6",
                "8",
                "INV/2026/0006",
                "2026-11-03",
                Some("KES"),
                Some("90.00"),
            ),
        ],
        "erpnext" => &[(
            "invoice",
            "ACC-SINV-2026-00001",
            "CUST-0001",
            "ACC-SINV-2026-00001",
            "2026-11-05",
            Some("KES"),
            Some("500.00"),
        )],
        _ => &[],
    }
}

fn done(records: Vec<NewRecord>) -> Fetched {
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

/// The fake provider's customer masters.
pub fn partners(provider: &str) -> Fetched {
    done(
        customers(provider)
            .iter()
            .map(|(id, name, tax, email)| {
                let mut r = read::blank("partner", (*id).to_owned());
                r.raw =
                    json!({ "name": name, "tax_id": tax, "email": email, "roles": ["customer"] });
                r
            })
            .collect(),
    )
}

/// The fake provider's documents of `customers` dated `from..=to`.
pub fn docs(provider: &str, customers: &[String], (from, to): (NaiveDate, NaiveDate)) -> Fetched {
    done(
        documents(provider)
            .iter()
            .filter(|d| customers.iter().any(|c| c == d.2))
            .filter_map(|(kind, id, cust, name, date, cur, amount)| {
                let day = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
                if !(from..=to).contains(&day) {
                    return None;
                }
                let mut r = read::blank(kind, (*id).to_owned());
                r.parent_ext_id = Some((*cust).to_owned());
                r.doc_date = Some(day);
                r.currency_ref = cur.map(str::to_owned);
                r.amount = amount.and_then(|a| Decimal::from_str(a).ok());
                r.raw = json!({ "name": name });
                Some(r)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wf11_fake_rows_filter_customer_and_window() {
        let nov = (
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
        );
        assert_eq!(partners("odoo").records.len(), 2);
        assert_eq!(docs("odoo", &["7".into()], nov).records.len(), 3);
        assert_eq!(docs("erpnext", &["CUST-0001".into()], nov).records.len(), 1);
        let oct = (
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 10, 31).unwrap(),
        );
        assert!(docs("odoo", &["7".into()], oct).records.is_empty());
        assert!(partners("zoho_inventory").records.is_empty());
    }
}
