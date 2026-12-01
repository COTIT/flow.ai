//! `PurchaseRequestSource` for ERPNext (EW5, contracts §13.8): the WF-01 source record is a draft
//! Purchase Order (`docstatus = 0`). Poll by `modified`, full scan by offset, read with children
//! embedded, exact decimals. Controls = an active Purchase Order Workflow without transition
//! conditions (the analogue of Odoo two-step approval at amount 0; facts §10).
//! `mod.rs` wires it as `SourceClient::ErpNext`.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};

use super::{Client, errors, num};
use crate::{
    integrations::capability::{
        Cursor, Page, ProviderError, PurchaseRequest, PurchaseRequestSource, RequestLine,
        SourceControls, SourceRef, SourceState,
    },
    workflows::wf05_report::read::dec,
};

const DOCTYPE: &str = "Purchase Order";
/// Poll order: `modified`, then `name`.
const POLL_ORDER: &str = "modified asc, name asc";

/// `modified` text (facts §5) as a timestamp.
// shortcut: site-local time is used as UTC in the cursor (both sides stay consistent); a DST
// fall-back hour can delay a change until the full scan. Upgrade with SQL `AT TIME ZONE` (E-L4).
fn modified(row: &Value) -> Result<DateTime<Utc>, ProviderError> {
    let s = row["modified"]
        .as_str()
        .ok_or_else(|| errors::unreadable("modified"))?;
    ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .map(|n| n.and_utc())
        .ok_or_else(|| errors::unreadable("modified"))
}

/// Cursor time as Frappe datetime text.
fn stamp(ts: &DateTime<Utc>) -> String {
    ts.naive_utc().format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

fn name(row: &Value, what: &str) -> Result<String, ProviderError> {
    num::name(&row["name"]).ok_or_else(|| errors::unreadable(what))
}

fn text(row: &Value, field: &str) -> Option<String> {
    row[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn req_text(row: &Value, field: &str) -> Result<String, ProviderError> {
    text(row, field).ok_or_else(|| errors::unreadable(field))
}

fn amount(row: &Value, field: &str) -> Result<Decimal, ProviderError> {
    dec(&row[field]).ok_or_else(|| errors::unreadable(field))
}

fn state(row: &Value) -> Result<SourceState, ProviderError> {
    Ok(match row["docstatus"].as_i64() {
        Some(0) => SourceState::Draft,
        Some(1) => SourceState::Confirmed,
        Some(2) => SourceState::Cancelled,
        _ => return Err(errors::unreadable("docstatus")),
    })
}

/// Fraction digits of a currency's `smallest_currency_fraction_value` (`0.01` → 2).
pub fn fraction_digits(v: &Value) -> Option<u8> {
    let d = dec(v).filter(|d| *d > Decimal::ZERO && *d <= Decimal::ONE)?;
    let digits = d.normalize().scale();
    (d.normalize().mantissa() == 1)
        .then_some(digits)
        .and_then(|s| u8::try_from(s).ok())
}

fn line(row: &Value) -> Result<RequestLine, ProviderError> {
    Ok(RequestLine {
        id: name(row, "item row name")?,
        product_id: req_text(row, "item_code")?,
        uom_id: req_text(row, "uom")?,
        quantity: amount(row, "qty")?,
        price_unit: amount(row, "rate")?,
        // `amount` = qty × rate before header taxes (Odoo `price_subtotal` analogue).
        subtotal: amount(row, "amount")?,
        tax_ids: text(row, "item_tax_template").into_iter().collect(),
        date_planned: text(row, "schedule_date"),
        downpayment: false,
    })
}

impl Client {
    /// Decimals of `currency` from its Currency record.
    async fn currency_digits(&self, currency: &str) -> Result<u8, ProviderError> {
        let doc = self.get_doc("Currency", currency).await?;
        fraction_digits(&doc["smallest_currency_fraction_value"])
            .ok_or_else(|| errors::unreadable("currency smallest_currency_fraction_value"))
    }

    fn request(&self, doc: &Value, digits: u8) -> Result<PurchaseRequest, ProviderError> {
        let mut labels = BTreeMap::new();
        let vendor = req_text(doc, "supplier")?;
        if let Some(n) = text(doc, "supplier_name") {
            labels.insert(format!("vendor:{vendor}"), n);
        }
        let lines = doc["items"]
            .as_array()
            .ok_or_else(|| errors::unreadable("items"))?
            .iter()
            .map(line)
            .collect::<Result<Vec<_>, _>>()?;
        let currency = req_text(doc, "currency")?;
        Ok(PurchaseRequest {
            id: name(doc, "name")?,
            state: state(doc)?,
            company_id: req_text(doc, "company")?,
            vendor_id: vendor,
            currency_id: currency.clone(),
            currency_ref: currency,
            currency_decimals: digits,
            buyer_id: None,
            location_id: text(doc, "set_warehouse"),
            date_order: text(doc, "transaction_date"),
            lines,
            amount_untaxed: amount(doc, "net_total")?,
            amount_tax: amount(doc, "total_taxes_and_charges")?,
            amount_total: amount(doc, "grand_total")?,
            labels,
        })
    }
}

impl PurchaseRequestSource for Client {
    async fn list_changed(
        &self,
        company_ids: &[String],
        cursor: &Cursor,
        limit: u32,
    ) -> Result<Page<SourceRef>, ProviderError> {
        // Frappe filters cannot say "later stamp, or same stamp and later name": the cursor id stays
        // empty and the poll re-reads equal stamps (D-E4).
        let rows = self
            .list(
                DOCTYPE,
                &json!(["name", "modified"]),
                &json!([
                    ["company", "in", company_ids],
                    ["docstatus", "=", 0],
                    ["modified", ">=", stamp(&cursor.ts)]
                ]),
                POLL_ORDER,
                0,
                limit as usize,
            )
            .await?;
        let mut items = Vec::with_capacity(rows.len());
        for r in &rows {
            items.push(SourceRef {
                id: name(r, "name")?,
                changed_at: modified(r)?,
            });
        }
        let next = items
            .last()
            .filter(|_| items.len() >= limit as usize)
            .map(|l| Cursor {
                ts: l.changed_at,
                id: String::new(),
            });
        Ok(Page { items, next })
    }

    /// Full scan by name: `after_id` is the last name seen (`""` = start).
    async fn list_eligible_ids(
        &self,
        company_id: &str,
        after_id: &str,
        limit: u32,
    ) -> Result<Vec<String>, ProviderError> {
        let mut filters = vec![
            json!(["company", "=", company_id]),
            json!(["docstatus", "=", 0]),
        ];
        if !after_id.is_empty() {
            filters.push(json!(["name", ">", after_id]));
        }
        let rows = self
            .list(
                DOCTYPE,
                &json!(["name"]),
                &Value::Array(filters),
                "name asc",
                0,
                limit as usize,
            )
            .await?;
        rows.iter().map(|r| name(r, "name")).collect()
    }

    async fn read(
        &self,
        ids: &[String],
    ) -> Result<(Vec<PurchaseRequest>, Vec<String>), ProviderError> {
        let mut found = Vec::new();
        let mut gone = Vec::new();
        let mut digits: BTreeMap<String, u8> = BTreeMap::new();
        for id in ids {
            let doc = match self.get_doc(DOCTYPE, id).await {
                Ok(d) => d,
                Err(e) if e.class == crate::integrations::capability::ErrorClass::NotFound => {
                    gone.push(id.clone());
                    continue;
                }
                Err(e) => return Err(e),
            };
            let cur = req_text(&doc, "currency")?;
            let d = match digits.get(&cur) {
                Some(d) => *d,
                None => {
                    let d = self.currency_digits(&cur).await?;
                    digits.insert(cur, d);
                    d
                }
            };
            found.push(self.request(&doc, d)?);
        }
        Ok((found, gone))
    }

    /// The active PO Workflow comes from the DocType meta bundle (`__workflow_docs`): Purchase
    /// roles may read it there, while listing `Workflow` needs System Manager (E-L1).
    async fn read_controls(
        &self,
        company_ids: &[String],
    ) -> Result<Vec<SourceControls>, ProviderError> {
        let body = self
            .send(
                reqwest::Method::GET,
                "/api/method/frappe.desk.form.load.getdoctype",
                &[("doctype", DOCTYPE)],
                None,
            )
            .await?;
        let meta = body["docs"]
            .as_array()
            .and_then(|d| d.first())
            .ok_or_else(|| errors::unreadable("doctype meta"))?;
        let flow = meta["__workflow_docs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["doctype"] == "Workflow" && d["is_active"].as_i64() == Some(1));
        let (two_step, threshold_zero) = match flow {
            None => (false, false),
            Some(w) => (
                true,
                w["transitions"]
                    .as_array()
                    .is_some_and(|t| t.iter().all(|x| text(x, "condition").is_none())),
            ),
        };
        Ok(company_ids
            .iter()
            .map(|c| SourceControls {
                company_id: c.clone(),
                two_step,
                threshold_zero,
            })
            .collect())
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erpnext_currency_digits_from_smallest_fraction() {
        for (v, want) in [
            (json!(0.01), Some(2)),
            (json!(1), Some(0)),
            (json!(0.001), Some(3)),
            (json!("0.05"), None),
            (json!(0), None),
            (json!(null), None),
        ] {
            assert_eq!(fraction_digits(&v), want, "{v}");
        }
    }

    #[test]
    fn erpnext_modified_text_parses_with_and_without_micros() {
        for s in ["2026-11-30 10:00:00.000001", "2026-11-30 10:00:00"] {
            assert!(modified(&json!({"modified": s})).is_ok(), "{s}");
        }
        assert!(modified(&json!({"modified": "2026-11-30T10:00:00Z"})).is_err());
        let ts = modified(&json!({"modified": "2026-11-30 10:00:00.000001"})).unwrap();
        assert_eq!(stamp(&ts), "2026-11-30 10:00:00.000001");
    }

    #[test]
    fn erpnext_unknown_docstatus_is_unreadable() {
        assert!(state(&json!({"docstatus": 5})).is_err());
        assert!(matches!(
            state(&json!({"docstatus": 0})).unwrap(),
            SourceState::Draft
        ));
    }
}
