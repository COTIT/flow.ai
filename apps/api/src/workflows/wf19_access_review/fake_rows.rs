//! WF-19 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack). Fixed
//! and deterministic, shaped as the documented reads (A-Q9):
//! - Odoo: Jane Achieng (group 12 "Purchase / Administrator"), Peter Otieno (archived, group 12),
//!   Mary Wanjiru (groups 12 and 14 "Invoicing", Odoo only).
//! - ERPNext: jane@group.co.ke and peter@group.co.ke ("Accounts Manager"), tom@group.co.ke
//!   ("Stock User", ERPNext only).
//! - NetSuite (engine tests only): employee 88 Jane Achieng, role 3 "Administrator".
//!
//! Jane and Peter share e-mail domain and name across Odoo and ERPNext (person link suggested).

use super::read::grant;
use crate::workflows::{wf05_report::read::Tally, wf11_customer_view::fetch::Fetched};

/// `(user, name, email, active, [(group, group name)])`.
type User = (
    &'static str,
    &'static str,
    &'static str,
    bool,
    &'static [(&'static str, &'static str)],
);

fn users(provider: &str) -> &'static [User] {
    match provider {
        "odoo" => &[
            (
                "7",
                "Jane Achieng",
                "jane@group.co.ke",
                true,
                &[("12", "Purchase / Administrator")],
            ),
            (
                "8",
                "Peter Otieno",
                "peter@group.co.ke",
                false,
                &[("12", "Purchase / Administrator")],
            ),
            (
                "9",
                "Mary Wanjiru",
                "mary@group.co.ke",
                true,
                &[("12", "Purchase / Administrator"), ("14", "Invoicing")],
            ),
        ],
        "erpnext" => &[
            (
                "jane@group.co.ke",
                "Jane Achieng",
                "jane@group.co.ke",
                true,
                &[("Accounts Manager", "Accounts Manager")],
            ),
            (
                "peter@group.co.ke",
                "Peter Otieno",
                "peter@group.co.ke",
                true,
                &[("Accounts Manager", "Accounts Manager")],
            ),
            (
                "tom@group.co.ke",
                "Tom Kamau",
                "tom@group.co.ke",
                true,
                &[("Stock User", "Stock User")],
            ),
        ],
        "netsuite" => &[(
            "88",
            "Jane Achieng",
            "jane@group.co.ke",
            true,
            &[("3", "Administrator")],
        )],
        _ => &[],
    }
}

/// The fake provider's users and groups.
pub fn read(provider: &str) -> Fetched {
    let mut f = Fetched::default();
    for (id, name, email, active, groups) in users(provider) {
        for (g, label) in *groups {
            f.records.push(grant(
                id,
                g,
                Some((*name).into()),
                Some((*email).into()),
                Some((*label).into()),
                *active,
            ));
        }
    }
    f.tally = Tally {
        pages: 1,
        rows: 0,
        partial: None,
    };
    f.done()
}
