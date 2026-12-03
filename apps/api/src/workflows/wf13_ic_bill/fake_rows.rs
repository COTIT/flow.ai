//! WF-13 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed:
//! Odoo partner 9 has posted invoice INV/2026/0041 (two lines: product 3 "Maize 50kg" 10 × 100.00 on
//! account 700, product 4 "Beans 25kg" 2 × 80.25 on account 700; untaxed 1160.50 KES) and credit
//! note RINV/2026/0002 (100.00 KES). ERPNext customer "Retail Group" has ACC-SINV-2026-00041
//! (item MAIZE-50 5 × 120.00, 600.00 KES).

use serde_json::json;

use super::read::{header, line};
use crate::workflows::{wf05_report::read::Tally, wf11_customer_view::fetch::Fetched};

fn dec(s: &str) -> Option<rust_decimal::Decimal> {
    s.parse().ok()
}

/// `(invoice id, name, credit note, untaxed, lines: (id, item, uom, qty, price, subtotal, account))`.
type Inv = (
    &'static str,
    &'static str,
    bool,
    &'static str,
    &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
);

fn rows(provider: &str, partner: &str) -> &'static [Inv] {
    match (provider, partner) {
        ("odoo", "9") => &[
            (
                "41",
                "INV/2026/0041",
                false,
                "1160.50",
                &[
                    ("410", "3", "1", "10", "100.00", "1000.00", "700"),
                    ("411", "4", "1", "2", "80.25", "160.50", "700"),
                ],
            ),
            ("42", "RINV/2026/0002", true, "100.00", &[]),
        ],
        ("erpnext", "Retail Group") => &[(
            "ACC-SINV-2026-00041",
            "ACC-SINV-2026-00041",
            false,
            "600.00",
            &[(
                "sinv41row1",
                "MAIZE-50",
                "Nos",
                "5",
                "120.00",
                "600.00",
                "Sales - DG",
            )],
        )],
        _ => &[],
    }
}

/// Posted invoices of `partner` on the fake `provider`.
pub fn invoices(provider: &str, partner: &str) -> Fetched {
    let mut records = vec![];
    for (id, name, credit, total, lines) in rows(provider, partner) {
        let mut h = header((*id).into(), Some(partner.into()), Some("KES".into()));
        h.amount = dec(total);
        h.raw = json!({"name": name, "credit_note": credit});
        records.push(h);
        for (lid, item, uom, qty, price, sub, account) in *lines {
            let mut l = line(
                id,
                (*lid).into(),
                json!({"account": account, "price_unit": price, "label": item}),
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
