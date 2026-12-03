//! WF-16 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed:
//! Odoo vendor partner 9 has confirmed purchase order P00041 (two lines: product 3 "Maize 50kg"
//! 10 × 100.00, product 4 "Beans 25kg" 2 × 80.25; untaxed 1160.50 KES). RFQs are never returned.

use serde_json::json;

use super::read::{header, line};
use crate::workflows::{wf05_report::read::Tally, wf11_customer_view::fetch::Fetched};

fn dec(s: &str) -> Option<rust_decimal::Decimal> {
    s.parse().ok()
}

/// `(line id, item, uom, qty, price, subtotal)`.
type Line = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// Confirmed purchase orders to `vendor` on the fake `provider`.
pub fn orders(provider: &str, vendor: &str) -> Fetched {
    let rows: &[(&str, &str, &str, &[Line])] = match (provider, vendor) {
        ("odoo", "9") => &[(
            "41",
            "P00041",
            "1160.50",
            &[
                ("410", "3", "1", "10", "100.00", "1000.00"),
                ("411", "4", "1", "2", "80.25", "160.50"),
            ],
        )],
        _ => &[],
    };
    let mut records = vec![];
    for (id, name, total, lines) in rows {
        let mut h = header((*id).into(), Some(vendor.into()), Some("KES".into()));
        h.amount = dec(total);
        h.raw = json!({"name": name});
        records.push(h);
        for (lid, item, uom, qty, price, sub) in *lines {
            let mut l = line(
                id,
                (*lid).into(),
                json!({"price_unit": price, "label": item}),
            );
            l.item_ref = Some((*item).into());
            l.uom_ref = Some((*uom).into());
            l.qty = dec(qty);
            l.amount = dec(sub);
            records.push(l);
        }
    }
    Fetched {
        records,
        tally: Tally {
            pages: 1,
            rows: 0,
            partial: None,
        },
    }
    .done()
}
