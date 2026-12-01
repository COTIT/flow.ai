//! WF-09 ledger rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e
//! stack). Fixed and deterministic for a period ending 2026-10-31: in an Odoo entity's books three
//! receivable lines, in an ERPNext entity's books two payable lines. Together they give one matched
//! pair (INV/2026/0001), one timing pair (250.00 across the period end) and one unmatched line
//! (INV/2026/0003, 400.00). Amounts are copied as text; signs come from SQL like a real read.

use chrono::NaiveDate;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::read::{Spec, gl, store};
use crate::workflows::wf05_report::read::{ReadError, Tally};

/// `(ext id, date, debit, credit, ref)` per provider, all USD.
fn rows(
    provider: &str,
) -> &'static [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
)] {
    match provider {
        "odoo" => &[
            ("901", "2026-10-10", "1000.00", "0", "INV/2026/0001"),
            ("902", "2026-10-30", "250.00", "0", "INV/2026/0002"),
            ("903", "2026-10-20", "400.00", "0", "INV/2026/0003"),
        ],
        "erpnext" => &[
            (
                "ACC-GLE-2026-00901",
                "2026-10-11",
                "0",
                "1000.00",
                "INV/2026/0001",
            ),
            (
                "ACC-GLE-2026-00902",
                "2026-11-02",
                "0",
                "250.00",
                "PINV-2026-0099",
            ),
        ],
        _ => &[],
    }
}

/// Store the provider's fixed rows dated on or before `until`, as a read would.
pub async fn read(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    provider: &str,
    s: &Spec<'_>,
) -> Result<Tally, ReadError> {
    let account = s.accounts.first().cloned();
    let out: Vec<_> = rows(provider)
        .iter()
        .filter_map(|(id, date, debit, credit, r)| {
            let day: NaiveDate = date.parse().ok()?;
            (day <= s.until).then(|| {
                let mut rec = gl((*id).to_string(), Some(format!("MV-{id}")), account.clone());
                rec.currency_ref = Some("USD".into());
                rec.doc_date = Some(day);
                rec.raw = json!({"debit": debit, "credit": credit, "ref": r, "label": r});
                rec
            })
        })
        .collect();
    store(db, ws, run, &out).await?;
    Ok(Tally {
        pages: 1,
        rows: out.len() as i32,
        partial: None,
    })
}
