//! WF-14 reads (read-only; `search_read` / GET only): one entity's vendor masters (`partner`, raw
//! = name, tax id, roles), vendor bank records (`partner_bank`, raw allow-list: bank name,
//! currency, active; the number only as a `BankNumber` for Y7 hashing) and bills of the last
//! [`BILL_DAYS`] days (`bill`: `parent_ext_id` = vendor id, `amount` = total as read, raw `ref` =
//! the vendor's invoice number, G6). Cancelled bills are kept and ignored in SQL.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::{
    integrations::{
        capability::ProviderError,
        fetch,
        masking::BankNumber,
        providers::{erpnext, netsuite, odoo, zoho},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            Limits,
            read::{
                Tally, currency_names, dec, id_text, iso, m2o, ns_date, odoo_rows, text, unreadable,
            },
        },
        wf11_customer_view::{
            fetch::{Fetched, ns_bodies},
            read::blank,
        },
    },
};

/// Bills dated within this many days before today are read.
// shortcut: fixed window, no cursor; upgrade to a modified-since cursor when groups pass the row ceiling.
pub const BILL_DAYS: u64 = 366;

/// One vendor bank record's number, kept in memory only until hashed.
#[derive(Debug)]
pub struct Bank {
    pub partner_ext_id: String,
    pub bank_ext_id: String,
    pub number: BankNumber,
}

/// Records, bank numbers and the tally of one entity's read.
#[derive(Debug, Default)]
pub struct Got {
    pub f: Fetched,
    pub banks: Vec<Bank>,
}

/// `partner` record of a vendor; raw is the G5 allow-list only.
pub fn vendor(ext_id: String, name: Option<String>, tax: Option<String>) -> NewRecord {
    let mut r = blank("partner", ext_id);
    r.raw = json!({ "name": name, "tax_id": tax, "roles": ["vendor"] });
    r
}

/// `partner_bank` record plus its number; `None` when the record has no number.
pub fn bank(
    ext_id: String,
    partner: String,
    number: Option<&str>,
    bank_name: Option<String>,
    currency: Option<String>,
    active: bool,
) -> Option<(NewRecord, Bank)> {
    let number = BankNumber::new(number?)?;
    let mut r = blank("partner_bank", ext_id.clone());
    r.parent_ext_id = Some(partner.clone());
    r.raw = json!({ "bank_name": bank_name, "currency": currency, "active": active });
    Some((
        r,
        Bank {
            partner_ext_id: partner,
            bank_ext_id: ext_id,
            number,
        },
    ))
}

/// `bill` record.
#[allow(clippy::too_many_arguments)]
pub fn bill(
    ext_id: String,
    vendor: Option<String>,
    vendor_ref: Option<String>,
    label: Option<String>,
    currency: Option<String>,
    amount: &Value,
    date: Option<NaiveDate>,
    state: Option<String>,
) -> NewRecord {
    let mut r = blank("bill", ext_id);
    r.parent_ext_id = vendor;
    r.currency_ref = currency;
    r.amount = dec(amount);
    r.doc_date = date;
    r.state = state;
    r.raw = json!({ "ref": vendor_ref, "label": label });
    r
}

fn since() -> NaiveDate {
    chrono::Utc::now().date_naive() - chrono::Days::new(BILL_DAYS)
}

fn push(got: &mut Got, b: Option<(NewRecord, Bank)>) {
    if let Some((r, b)) = b {
        got.f.records.push(r);
        got.banks.push(b);
    }
}

// ---------- Odoo (G5 `res.partner`, A-Q2 `res.partner.bank`, G6 `account.move.ref`) ----------

/// Odoo vendors (`supplier_rank > 0`) and their bank records (WF-14, WF-18); rows not counted yet.
pub async fn odoo_banks(c: &odoo::Client, lim: &Limits) -> Result<Got, ProviderError> {
    let mut t = Tally::default();
    let partners = odoo_rows(
        c,
        "res.partner",
        json!([["supplier_rank", ">", 0]]),
        &["name", "vat"],
        lim,
        &mut t,
    )
    .await?;
    let ids: Vec<i64> = partners.iter().filter_map(|r| r["id"].as_i64()).collect();
    let banks = if ids.is_empty() {
        vec![]
    } else {
        odoo_rows(
            c,
            "res.partner.bank",
            json!([["partner_id", "in", ids]]),
            &[
                "partner_id",
                "acc_number",
                "bank_id",
                "currency_id",
                "active",
            ],
            lim,
            &mut t,
        )
        .await?
    };
    let mut got = Got::default();
    for r in &partners {
        let id = r["id"].as_i64().ok_or_else(|| unreadable("partner id"))?;
        let vat = text(&r["vat"]).filter(|v| v.trim() != "/");
        got.f
            .records
            .push(vendor(id.to_string(), text(&r["name"]), vat));
    }
    for r in &banks {
        let id = r["id"].as_i64().ok_or_else(|| unreadable("bank id"))?;
        let Some(partner) = m2o(&r["partner_id"]) else {
            continue;
        };
        let b = bank(
            id.to_string(),
            partner,
            r["acc_number"].as_str(),
            r["bank_id"].get(1).and_then(text),
            r["currency_id"].get(1).and_then(text),
            r["active"].as_bool().unwrap_or(true),
        );
        push(&mut got, b);
    }
    got.f.tally = t;
    Ok(got)
}

/// Odoo vendors, their bank records, company `scope`'s vendor bills.
pub async fn odoo(c: &odoo::Client, scope: &str, lim: &Limits) -> Result<Got, ProviderError> {
    let co: i64 = scope.parse().map_err(|_| unreadable("company id"))?;
    let mut got = odoo_banks(c, lim).await?;
    let mut t = std::mem::take(&mut got.f.tally);
    let bills = odoo_rows(
        c,
        "account.move",
        json!([
            ["move_type", "=", "in_invoice"],
            ["company_id", "=", co],
            ["invoice_date", ">=", since().to_string()]
        ]),
        &[
            "name",
            "ref",
            "partner_id",
            "currency_id",
            "amount_total",
            "invoice_date",
            "state",
        ],
        lim,
        &mut t,
    )
    .await?;
    let cur: BTreeSet<i64> = bills
        .iter()
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, cur, lim, &mut t).await?;
    for r in &bills {
        let id = r["id"].as_i64().ok_or_else(|| unreadable("bill id"))?;
        got.f.records.push(bill(
            id.to_string(),
            m2o(&r["partner_id"]),
            text(&r["ref"]),
            text(&r["name"]),
            iso(&names, r),
            &r["amount_total"],
            r["invoice_date"].as_str().and_then(|d| d.parse().ok()),
            text(&r["state"]),
        ));
    }
    got.f.tally = t;
    got.f = std::mem::take(&mut got.f).done();
    Ok(got)
}

// ---------- ERPNext (G5 Supplier `tax_id`, A-Q2 Bank Account, G6 `bill_no`) ----------

/// ERPNext docstatus as a state word (2 = cancelled).
fn docstatus(v: &Value) -> Option<String> {
    Some(
        match v.as_i64()? {
            0 => "draft",
            1 => "submitted",
            _ => "cancelled",
        }
        .into(),
    )
}

/// ERPNext suppliers and supplier bank accounts (WF-14, WF-18); rows not counted yet.
pub async fn erpnext_banks(c: &erpnext::Client, lim: &Limits) -> Result<Got, ProviderError> {
    let mut got = Got::default();
    let sup = c
        .pages(
            "Supplier",
            &json!(["name", "supplier_name", "tax_id"]),
            &json!([["disabled", "=", 0]]),
            "modified asc",
            lim.ceiling,
        )
        .await?;
    got.f.take(&sup);
    for r in &sup.rows {
        let id = text(&r["name"]).ok_or_else(|| unreadable("supplier name"))?;
        got.f
            .records
            .push(vendor(id, text(&r["supplier_name"]), text(&r["tax_id"])));
    }
    let banks = c
        .pages(
            "Bank Account",
            &json!([
                "name",
                "party",
                "bank_account_no",
                "iban",
                "bank",
                "disabled"
            ]),
            &json!([["party_type", "=", "Supplier"]]),
            "modified asc",
            lim.ceiling,
        )
        .await?;
    got.f.take(&banks);
    for r in &banks.rows {
        let (Some(id), Some(party)) = (text(&r["name"]), text(&r["party"])) else {
            continue;
        };
        let number = r["iban"].as_str().filter(|s| !s.trim().is_empty());
        let b = bank(
            id,
            party,
            number.or_else(|| r["bank_account_no"].as_str()),
            text(&r["bank"]),
            None,
            r["disabled"].as_i64() != Some(1),
        );
        push(&mut got, b);
    }
    Ok(got)
}

/// ERPNext suppliers, supplier bank accounts, company `scope`'s purchase invoices.
pub async fn erpnext(c: &erpnext::Client, scope: &str, lim: &Limits) -> Result<Got, ProviderError> {
    let mut got = erpnext_banks(c, lim).await?;
    let pis = c
        .pages(
            "Purchase Invoice",
            &json!([
                "name",
                "supplier",
                "bill_no",
                "currency",
                "grand_total",
                "posting_date",
                "docstatus"
            ]),
            &json!([
                ["company", "=", scope],
                ["posting_date", ">=", since().to_string()]
            ]),
            "posting_date asc, name asc",
            lim.ceiling,
        )
        .await?;
    got.f.take(&pis);
    for r in &pis.rows {
        let id = text(&r["name"]).ok_or_else(|| unreadable("purchase invoice name"))?;
        got.f.records.push(bill(
            id.clone(),
            text(&r["supplier"]),
            text(&r["bill_no"]),
            Some(id),
            text(&r["currency"]),
            &r["grand_total"],
            r["posting_date"].as_str().and_then(|d| d.parse().ok()),
            docstatus(&r["docstatus"]),
        ));
    }
    got.f = std::mem::take(&mut got.f).done();
    Ok(got)
}

// ---------- NetSuite (G5 `vendor`, G6 `vendorBill.tranId`; bank records gated W2-L9) ----------

/// NetSuite `vendor` body: tax id from `taxIdNum`, else `vatRegNumber` (G5 meaning UNVERIFIED).
pub fn netsuite_vendor(b: &Value) -> Result<NewRecord, ProviderError> {
    let id = id_text(&b["id"]).ok_or_else(|| unreadable("vendor id"))?;
    let name = text(&b["companyName"])
        .or_else(|| text(&b["legalName"]))
        .or_else(|| text(&b["entityId"]));
    let tax = text(&b["taxIdNum"]).or_else(|| text(&b["vatRegNumber"]));
    Ok(vendor(id, name, tax))
}

/// NetSuite `vendorBill` body.
pub fn netsuite_bill(b: &Value) -> Result<NewRecord, ProviderError> {
    let id = id_text(&b["id"]).ok_or_else(|| unreadable("vendor bill id"))?;
    let label = text(&b["transactionNumber"]).or_else(|| text(&b["tranId"]));
    Ok(bill(
        id,
        b["entity"].get("id").and_then(id_text),
        text(&b["tranId"]),
        label,
        b["currency"]
            .get("refName")
            .and_then(text)
            .or_else(|| b["currency"].get("id").and_then(id_text)),
        &b["total"],
        ns_date(&b["tranDate"]),
        b["status"]
            .get("refName")
            .and_then(text)
            .map(|s| s.to_lowercase()),
    ))
}

/// NetSuite active vendors and subsidiary `scope`'s vendor bills (each read by id). No bank read:
/// vendor bank details sit in a SuiteApp record, gated by W2-L9.
pub async fn netsuite(
    c: &netsuite::Client,
    scope: &str,
    lim: &Limits,
) -> Result<Got, ProviderError> {
    let mut got = Got::default();
    let list =
        fetch::netsuite_pages_capped(c, "vendor", "isInactive IS false", lim.page, lim.ceiling)
            .await?;
    for b in ns_bodies(c, "vendor", &list, &mut got.f).await? {
        got.f.records.push(netsuite_vendor(&b)?);
    }
    let q = format!("tranDate ON_OR_AFTER \"{}\"", since());
    let list = fetch::netsuite_pages_capped(c, "vendorBill", &q, lim.page, lim.ceiling).await?;
    for b in ns_bodies(c, "vendorBill", &list, &mut got.f).await? {
        let sub = b["subsidiary"].get("id").and_then(id_text);
        if sub.as_deref().is_none_or(|s| s == scope) {
            got.f.records.push(netsuite_bill(&b)?);
        }
    }
    got.f = std::mem::take(&mut got.f).done();
    Ok(got)
}

// ---------- Zoho Inventory (G5 contacts, G6 bills; no bank details, A-Q2) ----------

/// Zoho `GET /contacts` row of a vendor; customers give `None` (no `contact_type` filter).
pub fn zoho_vendor(row: &Value) -> Result<Option<NewRecord>, ProviderError> {
    if text(&row["contact_type"]).as_deref() != Some("vendor") {
        return Ok(None);
    }
    let id = id_text(&row["contact_id"]).ok_or_else(|| unreadable("contact_id"))?;
    let tax = ["vat_reg_no", "gst_no", "tax_reg_no"]
        .iter()
        .find_map(|f| text(&row[*f]));
    let name = text(&row["company_name"]).or_else(|| text(&row["contact_name"]));
    Ok(Some(vendor(id, name, tax)))
}

/// Zoho `GET /bills` row; the vendor's invoice number is `reference_number` (plan §4.6; G6 doc
/// conflict, W2-L8 decides).
pub fn zoho_bill(row: &Value) -> Result<NewRecord, ProviderError> {
    let id = id_text(&row["bill_id"]).ok_or_else(|| unreadable("bill_id"))?;
    Ok(bill(
        id,
        id_text(&row["vendor_id"]),
        text(&row["reference_number"]),
        text(&row["bill_number"]),
        text(&row["currency_code"]),
        &row["total"],
        row["date"].as_str().and_then(|d| d.parse().ok()),
        text(&row["status"]).map(|s| s.to_lowercase()),
    ))
}

/// Zoho vendors and bills (list scans; the daily budget still applies).
pub async fn zoho(c: &zoho::Client, max_calls: usize) -> Result<Got, ProviderError> {
    let mut got = Got::default();
    let list = c
        .pages(
            "/contacts",
            "contacts",
            &[("filter_by", "Status.Active")],
            zoho::PER_PAGE,
            max_calls,
        )
        .await?;
    got.f.take(&list);
    for r in &list.rows {
        if let Some(v) = zoho_vendor(r)? {
            got.f.records.push(v);
        }
    }
    let left = max_calls.saturating_sub(usize::try_from(got.f.tally.pages).unwrap_or(usize::MAX));
    let bills = c
        .pages("/bills", "bills", &[], zoho::PER_PAGE, left.max(1))
        .await?;
    got.f.take(&bills);
    let from = since();
    for r in &bills.rows {
        let b = zoho_bill(r)?;
        if b.doc_date.is_some_and(|d| d >= from) {
            got.f.records.push(b);
        }
    }
    got.f = std::mem::take(&mut got.f).done();
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netsuite_vendor_and_bill_map_g5_g6_fields() {
        let v =
            netsuite_vendor(&json!({"id": "88", "companyName": "Mavuno", "taxIdNum": "P052-111"}))
                .unwrap();
        assert_eq!(v.raw["tax_id"], "P052-111");
        assert_eq!(v.raw["roles"], json!(["vendor"]));
        let b = netsuite_bill(
            &json!({"id": "901", "tranId": "INV-778", "transactionNumber": "VB-12",
            "entity": {"id": "88"}, "currency": {"refName": "KES"}, "total": 1500.0,
            "tranDate": "2026-11-03", "status": {"refName": "Cancelled"}}),
        )
        .unwrap();
        assert_eq!(b.parent_ext_id.as_deref(), Some("88"));
        assert_eq!(b.raw["ref"], "INV-778");
        assert_eq!(b.raw["label"], "VB-12");
        assert_eq!(b.state.as_deref(), Some("cancelled"));
        assert_eq!(b.amount.unwrap().to_string(), "1500.0");
    }

    #[test]
    fn zoho_contacts_keep_vendors_only_and_bill_ref_is_reference_number() {
        let c = json!({"contact_id": "5", "contact_type": "customer", "contact_name": "C"});
        assert!(zoho_vendor(&c).unwrap().is_none());
        let v = json!({"contact_id": "6", "contact_type": "vendor", "contact_name": "V", "vat_reg_no": "GB1"});
        assert_eq!(zoho_vendor(&v).unwrap().unwrap().raw["tax_id"], "GB1");
        let b = zoho_bill(
            &json!({"bill_id": "7", "vendor_id": "6", "bill_number": "BL-1",
            "reference_number": "INV-9", "currency_code": "USD", "total": "10.50",
            "date": "2026-11-02", "status": "Void"}),
        )
        .unwrap();
        assert_eq!(b.raw["ref"], "INV-9");
        assert_eq!(b.state.as_deref(), Some("void"));
    }

    #[test]
    fn bank_raw_never_holds_the_number() {
        let (r, b) = bank(
            "51".into(),
            "41".into(),
            Some("KE12 3456 7890 1234"),
            Some("KCB".into()),
            Some("KES".into()),
            true,
        )
        .unwrap();
        let raw = r.raw.to_string();
        assert!(!raw.contains("1234") && !raw.contains("KE12"), "{raw}");
        assert_eq!(format!("{b:?}").matches("****1234").count(), 1);
        assert!(!format!("{b:?}").contains("KE12"));
        assert!(bank("52".into(), "41".into(), None, None, None, true).is_none());
    }
}
