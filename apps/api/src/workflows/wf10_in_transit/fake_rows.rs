//! WF-10 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed,
//! dated back from the run's cut-off (`to`), shaped as the documented reads. Odoo ships to partner
//! "9"; ERPNext receives from supplier "SUP-RETAIL", `supplier_delivery_note` = the Odoo picking:
//! - WH/OUT/00021 (12 days): 10 × product 17; MAT-PRE-2026-00001 books 6 × ITEM-001 → partly, late.
//! - WH/OUT/00022 (3 days): 5 × product 17, no receipt → open.
//! - WH/OUT/00023 (10 days): 4 × product 18; MAT-PRE-2026-00002 books 5 × ITEM-002 → over.
//! - WH/OUT/00024 (8 days): 2 × product 17; MAT-PRE-2026-00003 and -00004 both name it → ambiguous.
//! - WH/OUT/00025 (6 days): 3 × product 19 (no group item); MAT-PRE-2026-00005 books ITEM-009.
//! - WH/OUT/00026 (9 days): 2 × product 18; MAT-PRE-2026-00006 books 2 × ITEM-002 → received.
//!
//! With items 17 ↔ ITEM-001 and 18 ↔ ITEM-002 linked: open 2, partly 1, received 1, over 1,
//! ambiguous 1; cases: 00021 late, 00023 over-received.

use chrono::Days;
use serde_json::json;

use super::read::{Want, head, line};
use crate::workflows::{wf05_report::read::Tally, wf11_customer_view::fetch::Fetched};

/// `(id, name, days back, ref, [(line id, item, label, qty)])`.
type Doc = (
    &'static str,
    &'static str,
    u64,
    Option<&'static str>,
    &'static [(&'static str, &'static str, &'static str, &'static str)],
);

const SHIPMENTS: &[Doc] = &[
    (
        "21",
        "WH/OUT/00021",
        12,
        None,
        &[("2101", "17", "Maize flour 2kg", "10")],
    ),
    (
        "22",
        "WH/OUT/00022",
        3,
        None,
        &[("2201", "17", "Maize flour 2kg", "5")],
    ),
    (
        "23",
        "WH/OUT/00023",
        10,
        None,
        &[("2301", "18", "Cooking oil 1L", "4")],
    ),
    (
        "24",
        "WH/OUT/00024",
        8,
        None,
        &[("2401", "17", "Maize flour 2kg", "2")],
    ),
    (
        "25",
        "WH/OUT/00025",
        6,
        None,
        &[("2501", "19", "Sugar 1kg", "3")],
    ),
    (
        "26",
        "WH/OUT/00026",
        9,
        None,
        &[("2601", "18", "Cooking oil 1L", "2")],
    ),
];

const RECEIPTS: &[Doc] = &[
    (
        "MAT-PRE-2026-00001",
        "MAT-PRE-2026-00001",
        5,
        Some("WH/OUT/00021"),
        &[("pr1a", "ITEM-001", "Maize flour 2kg", "6")],
    ),
    (
        "MAT-PRE-2026-00002",
        "MAT-PRE-2026-00002",
        4,
        Some("WH/OUT/00023"),
        &[("pr2a", "ITEM-002", "Cooking oil 1L", "5")],
    ),
    (
        "MAT-PRE-2026-00003",
        "MAT-PRE-2026-00003",
        2,
        Some("WH/OUT/00024"),
        &[("pr3a", "ITEM-001", "Maize flour 2kg", "1")],
    ),
    (
        "MAT-PRE-2026-00004",
        "MAT-PRE-2026-00004",
        1,
        Some("WH/OUT/00024"),
        &[("pr4a", "ITEM-001", "Maize flour 2kg", "1")],
    ),
    (
        "MAT-PRE-2026-00005",
        "MAT-PRE-2026-00005",
        2,
        Some("WH/OUT/00025"),
        &[("pr5a", "ITEM-009", "Sugar 1kg (Dist)", "3")],
    ),
    (
        "MAT-PRE-2026-00006",
        "MAT-PRE-2026-00006",
        6,
        Some("WH/OUT/00026"),
        &[("pr6a", "ITEM-002", "Cooking oil 1L", "2")],
    ),
];

/// The fake read of `provider` for `want`: Odoo's shipments to "9", ERPNext's receipts from
/// "SUP-RETAIL"; nothing else.
pub fn read(provider: &str, want: &Want) -> Fetched {
    let (out, partner, docs) = match provider {
        "odoo" => (true, "9", SHIPMENTS),
        "erpnext" => (false, "SUP-RETAIL", RECEIPTS),
        _ => (true, "", &[][..]),
    };
    let wanted = if out { &want.out } else { &want.inn };
    let mut records = Vec::new();
    if wanted.iter().any(|p| p == partner) {
        for (id, name, back, r#ref, lines) in docs {
            records.push(head(
                out,
                (*id).into(),
                partner,
                Some((*name).into()),
                want.to.checked_sub_days(Days::new(*back)),
                r#ref.map(str::to_owned),
                None,
                // no WF-16 link in the fake stack: a `sayla_link` rule lists these as unlinked
                None,
            ));
            for (lid, item, label, qty) in *lines {
                records.push(line(
                    out,
                    (*lid).into(),
                    id,
                    Some((*item).into()),
                    Some((*label).into()),
                    &json!(qty),
                ));
            }
        }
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
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn wf10_fake_rows_follow_partners_and_cutoff() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let w = Want::new(vec!["9".into()], vec!["SUP-RETAIL".into()], d);
        let o = read("odoo", &w);
        assert_eq!(o.records.len(), 12);
        assert_eq!(o.records[0].doc_date, NaiveDate::from_ymd_opt(2026, 11, 18));
        assert_eq!(read("erpnext", &w).records.len(), 12);
        let none = Want::new(vec!["8".into()], vec![], d);
        assert!(read("odoo", &none).records.is_empty());
        assert!(read("erpnext", &none).records.is_empty());
    }
}
