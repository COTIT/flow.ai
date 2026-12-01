//! WF-14 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed
//! and deterministic, shaped as the documented reads (facts R5 G5/G6, A-Q2):
//! - Odoo vendor 41 "Mavuno Supplies Ltd" and ERPNext "SUP-0001" "Mavuno Supplies" share tax id
//!   P052111222Y (written two ways); Odoo vendor 43 "Kilimo Tools" and ERPNext "SUP-0002" "Kilimo
//!   Tools Ltd" have no tax id but the same IBAN GB29 NWBK 6016 1331 9268 19 (bank-hash arm).
//! - Bills: Odoo BILL/2026/0061 and ERPNext ACC-PINV-2026-00001 both carry vendor invoice INV-778,
//!   1500.00 KES (the duplicate); INV-779 is cancelled in Odoo; INV-780 is USD in Odoo, KES in
//!   ERPNext (not a duplicate); Odoo has INV-781 twice (same entity: left to the ERP).

use serde_json::json;

use super::read::{Got, bank, bill, vendor};
use crate::workflows::wf05_report::read::Tally;

type Bill = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// `(id, name, tax id)`, `(id, vendor, iban)`, `(id, vendor, ref, label, currency, total, state)`.
#[allow(clippy::type_complexity)]
fn rows(
    provider: &str,
) -> (
    &'static [(&'static str, &'static str, Option<&'static str>)],
    &'static [(&'static str, &'static str, &'static str)],
    &'static [Bill],
) {
    match provider {
        "odoo" => (
            &[
                ("41", "Mavuno Supplies Ltd", Some("P052-111.222Y")),
                ("43", "Kilimo Tools", None),
            ],
            &[
                ("51", "41", "KE12 3456 7890 1234"),
                ("53", "43", "GB29 NWBK 6016 1331 9268 19"),
            ],
            &[
                (
                    "61",
                    "41",
                    "INV-778",
                    "BILL/2026/0061",
                    "KES",
                    "1500.00",
                    "posted",
                ),
                (
                    "62",
                    "41",
                    "INV-779",
                    "BILL/2026/0062",
                    "KES",
                    "900.00",
                    "cancel",
                ),
                (
                    "63",
                    "41",
                    "INV-780",
                    "BILL/2026/0063",
                    "USD",
                    "200.00",
                    "posted",
                ),
                (
                    "64",
                    "43",
                    "INV-781",
                    "BILL/2026/0064",
                    "KES",
                    "75.00",
                    "posted",
                ),
                (
                    "65",
                    "43",
                    "INV-781",
                    "BILL/2026/0065",
                    "KES",
                    "75.00",
                    "posted",
                ),
            ],
        ),
        "erpnext" => (
            &[
                ("SUP-0001", "Mavuno Supplies", Some("p052 111 222y")),
                ("SUP-0002", "Kilimo Tools Ltd", None),
            ],
            &[
                ("MAVUNO-KCB", "SUP-0001", "ke12-3456-7890-1234"),
                ("KILIMO-BARC", "SUP-0002", "gb29nwbk60161331926819"),
            ],
            &[
                (
                    "ACC-PINV-2026-00001",
                    "SUP-0001",
                    "inv 778",
                    "ACC-PINV-2026-00001",
                    "KES",
                    "1500.00",
                    "submitted",
                ),
                (
                    "ACC-PINV-2026-00002",
                    "SUP-0001",
                    "INV-779",
                    "ACC-PINV-2026-00002",
                    "KES",
                    "900.00",
                    "submitted",
                ),
                (
                    "ACC-PINV-2026-00003",
                    "SUP-0001",
                    "INV-780",
                    "ACC-PINV-2026-00003",
                    "KES",
                    "200.00",
                    "submitted",
                ),
            ],
        ),
        _ => (&[], &[], &[]),
    }
}

/// The fake provider's vendors, bank records and bills (all dated 2026-11-03).
pub fn read(provider: &str) -> Got {
    let (vendors, banks, bills) = rows(provider);
    let mut got = Got::default();
    for (id, name, tax) in vendors {
        got.f.records.push(vendor(
            (*id).into(),
            Some((*name).into()),
            tax.map(Into::into),
        ));
    }
    for (id, partner, iban) in banks {
        if let Some((r, b)) = bank(
            (*id).into(),
            (*partner).into(),
            Some(*iban),
            None,
            None,
            true,
        ) {
            got.f.records.push(r);
            got.banks.push(b);
        }
    }
    for (id, v, r, label, cur, total, state) in bills {
        got.f.records.push(bill(
            (*id).into(),
            Some((*v).into()),
            Some((*r).into()),
            Some((*label).into()),
            Some((*cur).into()),
            &json!(total),
            "2026-11-03".parse().ok(),
            Some((*state).into()),
        ));
    }
    got.f.tally = Tally {
        pages: 1,
        rows: i32::try_from(got.f.records.len()).unwrap_or(i32::MAX),
        partial: None,
    };
    got
}
