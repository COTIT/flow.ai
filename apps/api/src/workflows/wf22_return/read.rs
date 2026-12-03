//! WF-22 source read (read-only): one posted customer invoice of the selling entity with its
//! lines, found by ERP id or invoice number, as WF-13's `invoice` / `invoice_line` records
//! (contracts §16.3; the row mappers are WF-13's). Live-unverified until W2-L13.

use std::collections::BTreeSet;

use serde_json::json;

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            LIMITS,
            read::{Tally, currency_names, id_text, odoo_rows},
        },
        wf13_ic_bill::read::{
            erpnext_records, header, line, netsuite_records, odoo_records, zoho_records,
        },
        wf15_item_onboard::erp::Client,
    },
};

fn error(class: ErrorClass, detail: &str) -> ProviderError {
    ProviderError {
        class,
        detail: detail.into(),
        code: None,
        http_status: None,
    }
}

fn missing() -> ProviderError {
    error(ErrorClass::NotFound, "No posted invoice has this number.")
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// The posted invoice `reference` (ERP id or number) of entity `scope` with its item lines.
/// `NotFound` when there is none (or it is a draft, cancelled, or a credit note).
pub async fn invoice(
    c: &Client,
    scope: &str,
    reference: &str,
) -> Result<Vec<NewRecord>, ProviderError> {
    let records = match c {
        Client::Odoo(c) => {
            let company: i64 = scope
                .parse()
                .map_err(|_| error(ErrorClass::Validation, "The company must be an Odoo id."))?;
            let mut domain = json!([
                ["company_id", "=", company],
                ["move_type", "=", "out_invoice"],
                ["state", "=", "posted"]
            ]);
            let by = domain.as_array_mut().ok_or_else(missing)?;
            if let Ok(id) = reference.parse::<i64>() {
                by.push(json!("|"));
                by.push(json!(["id", "=", id]));
            }
            by.push(json!(["name", "=", reference]));
            let mut t = Tally::default();
            let moves = odoo_rows(
                c,
                "account.move",
                domain,
                &[
                    "name",
                    "partner_id",
                    "currency_id",
                    "amount_untaxed",
                    "invoice_date",
                    "move_type",
                ],
                &LIMITS,
                &mut t,
            )
            .await?;
            let Some(id) = moves.first().and_then(|m| m["id"].as_i64()) else {
                return Err(missing());
            };
            let lines = odoo_rows(
                c,
                "account.move.line",
                json!([["move_id", "=", id], ["display_type", "=", "product"]]),
                &[
                    "move_id",
                    "name",
                    "product_id",
                    "product_uom_id",
                    "quantity",
                    "price_unit",
                    "price_subtotal",
                    "account_id",
                ],
                &LIMITS,
                &mut t,
            )
            .await?;
            let cur: BTreeSet<i64> = moves[..1]
                .iter()
                .filter_map(|m| m["currency_id"][0].as_i64())
                .collect();
            let names = currency_names(c, cur, &LIMITS, &mut t).await?;
            odoo_records(&moves[..1], &lines, &names)
        }
        Client::NetSuite(c) => {
            // The reference goes into SuiteQL text: only plain document-number characters.
            let plain = reference.len() <= 60
                && reference
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_/".contains(&b));
            if !digits(scope) || !plain || reference.is_empty() {
                return Err(missing());
            }
            let by_id = if digits(reference) {
                format!(" OR t.id = {reference}")
            } else {
                String::new()
            };
            let heads = c
                .suiteql(
                    &format!(
                        "SELECT t.id, t.tranid, t.entity, BUILTIN.DF(t.currency) AS currency, \
                         t.trandate, t.type FROM transaction t JOIN transactionline m \
                         ON m.transaction = t.id AND m.mainline = 'T' WHERE t.type = 'CustInvc' \
                         AND t.posting = 'T' AND m.subsidiary = {scope} \
                         AND (t.tranid = '{reference}'{by_id}) ORDER BY t.id"
                    ),
                    2,
                )
                .await?;
            let Some(id) = heads.rows.first().and_then(|r| id_text(&r["id"])) else {
                return Err(missing());
            };
            if !digits(&id) {
                return Err(missing());
            }
            let lines = c
                .suiteql(
                    &format!(
                        "SELECT tl.transaction, tl.id, tl.item, tl.units, tl.quantity, tl.rate, \
                         tl.netamount, tl.memo, tal.account FROM transactionline tl \
                         LEFT JOIN transactionaccountingline tal ON tal.transaction = tl.transaction \
                         AND tal.transactionline = tl.id WHERE tl.transaction = {id} \
                         AND tl.mainline = 'F' AND tl.itemtype IS NOT NULL AND tl.taxline = 'F' \
                         ORDER BY tl.id"
                    ),
                    LIMITS.ceiling,
                )
                .await?;
            netsuite_records(&heads.rows[..1], &lines.rows)
        }
        Client::ErpNext(c) => {
            let d = c.get_doc("Sales Invoice", reference).await?;
            let own = d["company"].as_str().is_none_or(|co| co == scope);
            if d["docstatus"].as_i64() != Some(1) || d["is_return"] == json!(1) || !own {
                return Err(missing());
            }
            erpnext_records(&d)
        }
        Client::Zoho(c) => {
            let id = if digits(reference) {
                reference.to_owned()
            } else {
                let hits = c
                    .ids_where("invoices", "invoice_number", reference, "invoice_id")
                    .await?;
                match hits.as_slice() {
                    [one] => one.clone(),
                    _ => return Err(missing()),
                }
            };
            let v = c.get_json(&format!("invoices/{id}"), &[]).await?;
            if matches!(v["invoice"]["status"].as_str(), Some("draft" | "void")) {
                return Err(missing());
            }
            zoho_records(&v["invoice"])
        }
        Client::Office(_) => {
            return Err(error(
                ErrorClass::Validation,
                "Returns cannot be read from Sayla Office yet.",
            ));
        }
    };
    if records.iter().any(|r| r.kind == "invoice") {
        Ok(records)
    } else {
        Err(missing())
    }
}

/// Invoice of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack, tests).
/// Fixed: invoice 1042 "INV/2026/1042" to customer 77, KES: line 10421 item 3 "Maize 50kg"
/// 30 × 33.335 (untaxed 1000.05) and line 10422 item 4 "Beans 25kg" 4 × 80.25 (321.00).
pub fn fake_invoice(reference: &str) -> Result<Vec<NewRecord>, ProviderError> {
    if !matches!(reference, "1042" | "INV/2026/1042") {
        return Err(missing());
    }
    let dec = |s: &str| s.parse().ok();
    let mut h = header("1042".into(), Some("77".into()), Some("KES".into()));
    h.amount = dec("1321.05");
    h.raw = json!({"name": "INV/2026/1042", "credit_note": false});
    let mut out = vec![h];
    for (id, item, label, qty, price, sub) in [
        ("10421", "3", "Maize 50kg", "30", "33.335", "1000.05"),
        ("10422", "4", "Beans 25kg", "4", "80.25", "321.00"),
    ] {
        let mut l = line(
            "1042",
            id.into(),
            json!({"price_unit": price, "label": label}),
        );
        l.item_ref = Some(item.into());
        l.uom_ref = Some("1".into());
        l.qty = dec(qty);
        l.amount = dec(sub);
        out.push(l);
    }
    Ok(out)
}
