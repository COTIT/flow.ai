//! WF-21 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed,
//! dated the asked date, each in its ERP's own orientation (G10):
//! - Odoo (company currency KES, "1 KES = rate X"): USD 0.008, EUR 0.007, JPY 1.2.
//! - ERPNext ("1 from = rate to"): USD/KES 125, EUR/KES 140, KES/JPY 1.212, GBP/KES 160.
//!
//! So USD agrees once normalised (125 both), EUR differs by 2.0408…%, JPY by exactly 1%, and GBP
//! is missing in Odoo.

use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;

use super::read::rate;
use crate::workflows::{wf05_report::read::Tally, wf11_customer_view::fetch::Fetched};

fn rows(provider: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match provider {
        "odoo" => &[
            ("KES", "USD", "0.008"),
            ("KES", "EUR", "0.007"),
            ("KES", "JPY", "1.2"),
        ],
        "erpnext" => &[
            ("USD", "KES", "125"),
            ("EUR", "KES", "140"),
            ("KES", "JPY", "1.212"),
            ("GBP", "KES", "160"),
        ],
        _ => &[],
    }
}

/// The fake provider's rates on `date`.
pub fn read(provider: &str, date: NaiveDate) -> Fetched {
    let mut f = Fetched::default();
    for (i, (from, to, r)) in rows(provider).iter().enumerate() {
        let r = Decimal::from_str(r).unwrap_or_default();
        f.records.extend(rate(
            format!("{date}-{i}"),
            from,
            to,
            r,
            date,
            json!({ "orientation": "fake" }),
        ));
    }
    f.tally = Tally {
        pages: 1,
        rows: 0,
        partial: None,
    };
    f.done()
}
