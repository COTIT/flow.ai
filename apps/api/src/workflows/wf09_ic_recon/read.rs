//! WF-09 reads into the snapshot (X1/X2): one entity's IC ledger lines with its counterparty's
//! partner on the declared accounts, posted, dated on or before `until`. Odoo `account.move.line`
//! (G1), ERPNext `GL Entry` (G3), NetSuite SuiteQL (G2, UNVERIFIED columns), Zoho open invoices /
//! bills only (D-W01, "documents, not ledger"). Signed amounts from debit/credit are set in SQL.

use std::collections::BTreeSet;

use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, Pages, ROW_CEILING},
        providers::{erpnext, netsuite, odoo, zoho},
        snapshot::{self, NewRecord},
    },
    workflows::wf05_report::read::{ReadError, Tally, currency_names, dec, iso, m2o, text},
};

/// What to read for one entity.
pub struct Spec<'a> {
    pub scope: &'a str,
    pub partner: &'a str,
    pub accounts: &'a [String],
    pub until: NaiveDate,
}

fn setup_error(what: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("The intercompany setup has an invalid {what}."),
        code: None,
        http_status: None,
    }
}

fn digits(s: &str, what: &str) -> Result<i64, ProviderError> {
    s.parse::<i64>().map_err(|_| setup_error(what))
}

pub(crate) fn gl(ext_id: String, parent: Option<String>, account: Option<String>) -> NewRecord {
    NewRecord {
        kind: "gl_line",
        ext_id,
        parent_ext_id: parent,
        item_ref: account,
        uom_ref: None,
        location_ref: None,
        currency_ref: None,
        qty: None,
        amount: None,
        doc_date: None,
        event_at: None,
        state: Some("posted".into()),
        source_modified_at: None,
        raw: json!({}),
    }
}

fn tally(p: &Pages) -> Tally {
    Tally {
        pages: p.pages,
        rows: p.rows.len() as i32,
        partial: p.partial,
    }
}

pub(crate) async fn store(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    records: &[NewRecord],
) -> Result<(), sqlx::Error> {
    snapshot::insert_records(db, ws, run, Utc::now(), records).await?;
    // Money in SQL: rows read as debit/credit get amount = debit − credit (debit positive).
    sqlx::query!(
        "UPDATE ext_records SET amount = (raw->>'debit')::numeric - (raw->>'credit')::numeric
         WHERE workspace_id = $1 AND read_run_id = $2 AND amount IS NULL
           AND raw ? 'debit' AND raw ? 'credit'",
        ws,
        run,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Odoo: `account.move.line` `search_read` (G1); amount = `amount_currency` in the line currency.
pub async fn odoo(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &odoo::Client,
    s: &Spec<'_>,
) -> Result<Tally, ReadError> {
    let accounts = s
        .accounts
        .iter()
        .map(|a| digits(a, "account"))
        .collect::<Result<Vec<_>, _>>()?;
    let domain = json!([
        ["company_id", "=", digits(s.scope, "company")?],
        ["partner_id", "=", digits(s.partner, "partner")?],
        ["account_id", "in", accounts],
        ["parent_state", "=", "posted"],
        ["date", "<=", s.until.to_string()],
    ]);
    let fields = [
        "account_id",
        "partner_id",
        "balance",
        "amount_currency",
        "currency_id",
        "date",
        "move_id",
        "ref",
    ];
    let p = fetch::odoo_pages(c, "account.move.line", domain, &fields, "id asc", 500).await?;
    let mut t = tally(&p);
    let ids: BTreeSet<i64> = p
        .rows
        .iter()
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, ids, &crate::workflows::wf05_report::LIMITS, &mut t).await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let id = r["id"].as_i64().ok_or_else(|| setup_error("Odoo line"))?;
        let mv = r["move_id"]
            .get(1)
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut rec = gl(id.to_string(), m2o(&r["move_id"]), m2o(&r["account_id"]));
        rec.currency_ref = iso(&names, r);
        rec.amount = dec(&r["amount_currency"]);
        rec.doc_date = r["date"].as_str().and_then(|d| d.parse().ok());
        rec.raw = json!({
            "ref": text(&r["ref"]).or_else(|| mv.clone()),
            "label": mv,
            "balance": r["balance"],
            "partner_id": m2o(&r["partner_id"]),
        });
        out.push(rec);
    }
    store(db, ws, run, &out).await?;
    Ok(t)
}

/// ERPNext: `GET /api/resource/GL Entry` (G3), transaction-currency debit/credit, not cancelled.
pub async fn erpnext(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &erpnext::Client,
    s: &Spec<'_>,
) -> Result<Tally, ReadError> {
    let fields = json!([
        "name",
        "posting_date",
        "account",
        "party",
        "voucher_type",
        "voucher_no",
        "debit_in_transaction_currency",
        "credit_in_transaction_currency",
        "transaction_currency",
        "account_currency",
        "debit_in_account_currency",
        "credit_in_account_currency",
        "debit",
        "credit"
    ]);
    let filters = json!([
        ["company", "=", s.scope],
        ["account", "in", s.accounts],
        ["party", "=", s.partner],
        ["posting_date", "<=", s.until.to_string()],
        ["is_cancelled", "=", 0]
    ]);
    let p = c
        .pages(
            "GL Entry",
            &fields,
            &filters,
            "posting_date asc, name asc",
            ROW_CEILING,
        )
        .await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let name = text(&r["name"]).ok_or_else(|| setup_error("ERPNext GL Entry"))?;
        // Transaction currency when ERPNext filled it (v15+), else the account currency.
        let tx = text(&r["transaction_currency"]);
        let (d, c, cur) = match tx {
            Some(cur) => (
                &r["debit_in_transaction_currency"],
                &r["credit_in_transaction_currency"],
                Some(cur),
            ),
            None => (
                &r["debit_in_account_currency"],
                &r["credit_in_account_currency"],
                text(&r["account_currency"]),
            ),
        };
        let mut rec = gl(name, text(&r["voucher_no"]), text(&r["account"]));
        rec.currency_ref = cur;
        rec.doc_date = r["posting_date"].as_str().and_then(|d| d.parse().ok());
        rec.raw = json!({
            "debit": dec(d).map(|x| x.to_string()),
            "credit": dec(c).map(|x| x.to_string()),
            "ref": text(&r["voucher_no"]),
            "label": text(&r["voucher_no"]),
            "voucher_type": text(&r["voucher_type"]),
            "company_debit": r["debit"],
            "company_credit": r["credit"],
        });
        out.push(rec);
    }
    store(db, ws, run, &out).await?;
    Ok(tally(&p))
}

/// NetSuite: SuiteQL accounting lines (G2, UNVERIFIED until W2-L2); amounts in the subsidiary's
/// base currency, so the entity's functional currency is the line currency.
pub async fn netsuite(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &netsuite::Client,
    s: &Spec<'_>,
    currency: &str,
    ceiling: usize,
) -> Result<Tally, ReadError> {
    digits(s.scope, "subsidiary")?;
    digits(s.partner, "partner")?;
    for a in s.accounts {
        digits(a, "account")?;
    }
    let q = netsuite::wf09::gl_query(s.scope, s.partner, s.accounts, &s.until.to_string());
    let p = c.suiteql(&q, ceiling).await?;
    let mut out = Vec::with_capacity(p.rows.len());
    for r in &p.rows {
        let txn = fetch_id(&r["txn"]).ok_or_else(|| setup_error("NetSuite line"))?;
        let line = fetch_id(&r["line"]).unwrap_or_default();
        let mut rec = gl(format!("{txn}:{line}"), Some(txn), fetch_id(&r["account"]));
        rec.currency_ref = Some(currency.to_owned());
        rec.doc_date = ns_date(&r["trandate"]);
        rec.raw = json!({
            "debit": dec(&r["debit"]).unwrap_or_default().to_string(),
            "credit": dec(&r["credit"]).unwrap_or_default().to_string(),
            "ref": text(&r["tranid"]),
            "label": text(&r["tranid"]),
        });
        out.push(rec);
    }
    store(db, ws, run, &out).await?;
    Ok(tally(&p))
}

fn fetch_id(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// SuiteQL dates come as the account's date format; ISO and `M/D/YYYY` are read.
fn ns_date(v: &Value) -> Option<NaiveDate> {
    let s = v.as_str()?;
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(s, "%m/%d/%Y"))
        .ok()
}

/// Zoho Inventory has no ledger (D-W01): open invoices to and bills from the IC contact, as
/// `invoice` / `bill` records; the run labels the entity "documents, not ledger".
pub async fn zoho(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zoho::Client,
    s: &Spec<'_>,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let mut out = Vec::new();
    for (kind, path, node, who, number, debit) in [
        (
            "invoice",
            "/invoices",
            "invoices",
            "customer_id",
            "invoice_number",
            true,
        ),
        ("bill", "/bills", "bills", "vendor_id", "bill_number", false),
    ] {
        let p = c
            .pages(path, node, &[(who, s.partner)], 200, zoho::RUN_CALL_CAP)
            .await?;
        t.pages += p.pages;
        t.rows += p.rows.len() as i32;
        t.partial = t.partial.or(p.partial);
        for r in &p.rows {
            let status = r["status"].as_str().unwrap_or_default();
            let date: Option<NaiveDate> = r["date"].as_str().and_then(|d| d.parse().ok());
            if matches!(status, "draft" | "void" | "paid") || date.is_none_or(|d| d > s.until) {
                continue;
            }
            let id_key = if debit { "invoice_id" } else { "bill_id" };
            let Some(id) = fetch_id(&r[id_key]) else {
                continue;
            };
            let bal = dec(&r["balance"]).unwrap_or_default().to_string();
            let zero = "0".to_string();
            let (d, c) = if debit { (bal, zero) } else { (zero, bal) };
            out.push(NewRecord {
                kind,
                ext_id: id,
                parent_ext_id: None,
                item_ref: None,
                uom_ref: None,
                location_ref: None,
                currency_ref: text(&r["currency_code"]),
                qty: None,
                amount: None,
                doc_date: date,
                event_at: None,
                state: text(&r["status"]),
                source_modified_at: None,
                raw: json!({
                    "debit": d, "credit": c,
                    "ref": text(&r[number]),
                    "label": text(&r[number]),
                    "reference_number": text(&r["reference_number"]),
                }),
            });
        }
    }
    store(db, ws, run, &out).await?;
    Ok(t)
}
