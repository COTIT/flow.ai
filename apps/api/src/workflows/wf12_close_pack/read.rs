//! WF-12 reads into the snapshot (X1/X2): every posted ledger line of one entity dated on or before
//! the period end, as `gl_line` rows (`item_ref` = account ext id); the per-account sums happen in
//! SQL when the pack fills. Odoo `account.move.line` `balance` (G1, company currency), ERPNext
//! `GL Entry` company-currency debit/credit (G3, the GL-sum option), NetSuite SuiteQL accounting
//! lines (G2, UNVERIFIED columns), Office the accounting trial-balance port as `tb_line` rows.
//! ERP lines carry the entity's declared functional currency (each source's ledger currency).

use chrono::{Duration, NaiveDate};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::Source;
use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, Pages},
        providers::{erpnext, netsuite, odoo},
        snapshot::NewRecord,
    },
    modules::accounting::{dto::Range, reports},
    workflows::{
        wf05_report::read::{ReadError, Tally, dec, m2o, text},
        wf09_ic_recon::read::{gl, store},
    },
};

fn setup_error(what: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("The entity setup has an invalid {what}."),
        code: None,
        http_status: None,
    }
}

fn digits(s: &str, what: &str) -> Result<i64, ProviderError> {
    s.parse::<i64>().map_err(|_| setup_error(what))
}

fn tally(p: &Pages) -> Tally {
    Tally {
        pages: p.pages,
        rows: p.rows.len() as i32,
        partial: p.partial,
    }
}

/// One ledger line on `account` in the entity's currency; debit/credit as read (text).
fn line(
    s: &Source,
    id: String,
    account: Option<String>,
    debit: String,
    credit: String,
) -> NewRecord {
    let mut r = gl(id, None, account);
    r.currency_ref = Some(s.currency.clone());
    r.raw = json!({ "debit": debit, "credit": credit });
    r
}

/// Odoo: posted `account.move.line` of the company up to `until` (G1); `balance` is company currency.
pub async fn odoo(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    s: &Source,
    until: NaiveDate,
    ceiling: usize,
) -> Result<Tally, ReadError> {
    let domain = json!([
        ["company_id", "=", digits(&s.scope, "company")?],
        ["parent_state", "=", "posted"],
        ["date", "<=", until.to_string()],
    ]);
    let p = fetch::odoo_pages_capped(
        c,
        "account.move.line",
        domain,
        &["account_id", "balance"],
        "id asc",
        500,
        ceiling,
    )
    .await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let id = r["id"].as_i64().ok_or_else(|| setup_error("Odoo line"))?;
        let mut rec = gl(id.to_string(), None, m2o(&r["account_id"]));
        rec.currency_ref = Some(s.currency.clone());
        rec.amount = dec(&r["balance"]);
        out.push(rec);
    }
    store(db, ws, run, &out).await?;
    Ok(tally(&p))
}

/// ERPNext: `GET /api/resource/GL Entry` of the company up to `until`, not cancelled (G3).
pub async fn erpnext(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &erpnext::Client,
    s: &Source,
    until: NaiveDate,
    ceiling: usize,
) -> Result<Tally, ReadError> {
    let fields = json!(["name", "account", "debit", "credit"]);
    let filters = json!([
        ["company", "=", s.scope],
        ["posting_date", "<=", until.to_string()],
        ["is_cancelled", "=", 0]
    ]);
    let p = c
        .pages("GL Entry", &fields, &filters, "name asc", ceiling)
        .await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let name = text(&r["name"]).ok_or_else(|| setup_error("ERPNext GL Entry"))?;
        let amt = |v: &Value| dec(v).unwrap_or_default().to_string();
        out.push(line(
            s,
            name,
            text(&r["account"]),
            amt(&r["debit"]),
            amt(&r["credit"]),
        ));
    }
    store(db, ws, run, &out).await?;
    Ok(tally(&p))
}

/// NetSuite: SuiteQL posted accounting lines of the subsidiary (G2, UNVERIFIED until W2-L2).
pub async fn netsuite(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &netsuite::Client,
    s: &Source,
    until: NaiveDate,
    ceiling: usize,
) -> Result<Tally, ReadError> {
    digits(&s.scope, "subsidiary")?;
    let q = netsuite::wf12::tb_query(&s.scope, &until.to_string());
    let p = c.suiteql(&q, ceiling).await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let id = |v: &Value| match v {
            Value::String(x) if !x.is_empty() => Some(x.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        };
        let txn = id(&r["txn"]).ok_or_else(|| setup_error("NetSuite line"))?;
        let amt = |v: &Value| dec(v).unwrap_or_default().to_string();
        out.push(line(
            s,
            // One accounting line per (transaction line, account).
            format!(
                "{txn}:{}:{}",
                id(&r["line"]).unwrap_or_default(),
                id(&r["account"]).unwrap_or_default()
            ),
            id(&r["account"]),
            amt(&r["debit"]),
            amt(&r["credit"]),
        ));
    }
    store(db, ws, run, &out).await?;
    Ok(tally(&p))
}

/// Sayla Office: the accounting trial-balance port's closing columns as of `until` (functional
/// currency, computed in SQL), one `tb_line` per account code.
pub async fn office(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    until: NaiveDate,
) -> Result<Tally, ReadError> {
    let after = until + Duration::days(1);
    let mut conn = db.acquire().await?;
    // Opening before the day after `until`, no activity window: closing = balance at `until`.
    let tb = reports::trial_balance(
        &mut conn,
        ws,
        Range {
            start: after,
            end: after,
        },
    )
    .await
    .map_err(|_| ReadError::Provider(setup_error("Sayla book (accounting not set up)")))?;
    drop(conn);
    let out: Vec<NewRecord> = tb
        .rows
        .into_iter()
        .map(|r| {
            let mut rec = gl(r.account.code.clone(), None, Some(r.account.code));
            rec.kind = "tb_line";
            rec.currency_ref = Some(tb.functional_currency.code.clone());
            rec.raw = json!({
                "debit": r.columns.closing_debit,
                "credit": r.columns.closing_credit,
                "name": r.account.name,
            });
            rec
        })
        .collect();
    store(db, ws, run, &out).await?;
    Ok(Tally {
        pages: 1,
        rows: out.len() as i32,
        partial: None,
    })
}

/// `(account, date, debit, credit)` of the fake provider (debug builds, e2e stack): a small
/// balanced ledger per provider for a period ending 2026-10-31. Odoo holds WF-09's IC receivable
/// (121, 1650.00), ERPNext its IC payable (Creditors, 1250.00).
fn fake_rows(
    provider: &str,
) -> &'static [(&'static str, &'static str, &'static str, &'static str)] {
    match provider {
        "odoo" => &[
            ("101", "2026-10-02", "5000.00", "0"),
            ("121", "2026-10-10", "1650.00", "0"),
            ("400", "2026-10-10", "0", "6650.00"),
        ],
        "erpnext" => &[
            ("Capital Stock - MFG", "2026-10-01", "0", "1750.00"),
            ("Cash - MFG", "2026-10-05", "3000.00", "0"),
            ("Creditors - MFG", "2026-10-11", "0", "1250.00"),
        ],
        _ => &[],
    }
}

/// Store the fake provider's lines dated on or before `until`, as a read would.
pub async fn fake(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    provider: &str,
    s: &Source,
    until: NaiveDate,
) -> Result<Tally, ReadError> {
    let out: Vec<NewRecord> = fake_rows(provider)
        .iter()
        .enumerate()
        .filter(|(_, (_, d, _, _))| d.parse::<NaiveDate>().is_ok_and(|d| d <= until))
        .map(|(i, (acct, _, d, c))| {
            line(
                s,
                format!("tb-{provider}-{i}"),
                Some((*acct).into()),
                (*d).into(),
                (*c).into(),
            )
        })
        .collect();
    store(db, ws, run, &out).await?;
    Ok(Tally {
        pages: 1,
        rows: out.len() as i32,
        partial: None,
    })
}
