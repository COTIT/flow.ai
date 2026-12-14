//! `PurchaseOrderSink` for ERPNext (EW6, contracts §13.8): find by the customer's unique Custom
//! Field `verzo_correlation_id`, create = insert a draft carrying it, then `run_method=submit`
//! (skipped while a Purchase Order Workflow is active: ERPNext approves it, D-E6). Live facts:
//! a duplicate value is 417 `UniqueValidationError` (E-L6); submit and cancel by `run_method`
//! answer 200 (E-L7). Only a submitted PO (or a draft under an active workflow) counts as made.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::{Value, json};

use super::{Client, errors, num, resource_path};
use crate::{
    integrations::capability::{
        CreateOutcome, ErrorClass, NewPo, NewPoLine, ProviderError, PurchaseOrderSink, TargetPo,
    },
    outbound::Failure,
    workflows::wf05_report::read::dec,
};

const DOCTYPE: &str = "Purchase Order";
/// External schema contract (§13.8). Renaming this field breaks retry reconciliation.
pub const FIELD: &str = "verzo_correlation_id";

fn err(class: ErrorClass, detail: impl Into<String>) -> ProviderError {
    errors::err(class, detail, None, None)
}

/// Exact JSON number (serde_json `arbitrary_precision` keeps the digits).
fn number(d: Decimal) -> Result<Value, ProviderError> {
    serde_json::Number::from_str(&d.to_string())
        .map(Value::Number)
        .map_err(|_| err(ErrorClass::Validation, format!("{d} is not a JSON number")))
}

/// Insert body: supplier, company, currency, warehouse, correlation field, lines with dates.
pub fn payload(po: &NewPo) -> Result<Value, ProviderError> {
    let mut items = Vec::with_capacity(po.lines.len());
    for l in &po.lines {
        let date = l.date.as_deref().ok_or_else(|| {
            err(
                ErrorClass::Validation,
                "ERPNext needs a required-by date on every line.",
            )
        })?;
        let mut line = json!({
            "item_code": l.item_id,
            "qty": number(l.quantity)?,
            "rate": number(l.rate)?,
            "schedule_date": date,
        });
        if let Some(u) = &l.unit_id {
            line["uom"] = json!(u);
        }
        if let Some(w) = &po.location_id {
            line["warehouse"] = json!(w);
        }
        items.push(line);
    }
    let first = po
        .lines
        .iter()
        .filter_map(|l| l.date.as_deref())
        .min()
        .ok_or_else(|| err(ErrorClass::Validation, "The purchase order has no lines."))?;
    let mut body = json!({
        "supplier": po.vendor_id,
        "company": po.subsidiary_id,
        "currency": po.currency_id,
        "schedule_date": first,
        FIELD: po.external_id,
        "items": items,
    });
    if let Some(w) = &po.location_id {
        body["set_warehouse"] = json!(w);
    }
    Ok(body)
}

/// Read-back normalised for WF-01 verify.
pub fn target(doc: &Value) -> Result<TargetPo, ProviderError> {
    let bad = |f: &str| errors::unreadable(f);
    let text = |f: &str| doc[f].as_str().map(str::to_owned).ok_or_else(|| bad(f));
    let mut lines = Vec::new();
    for l in doc["items"].as_array().ok_or_else(|| bad("items"))? {
        lines.push(NewPoLine {
            item_id: l["item_code"]
                .as_str()
                .ok_or_else(|| bad("item_code"))?
                .to_owned(),
            unit_id: l["uom"].as_str().map(str::to_owned),
            quantity: dec(&l["qty"]).ok_or_else(|| bad("qty"))?,
            rate: dec(&l["rate"]).ok_or_else(|| bad("rate"))?,
            date: l["schedule_date"].as_str().map(str::to_owned),
        });
    }
    Ok(TargetPo {
        id: num::name(&doc["name"]).ok_or_else(|| bad("name"))?,
        external_id: doc[FIELD].as_str().map(str::to_owned),
        vendor_id: text("supplier")?,
        subsidiary_id: text("company")?,
        currency_id: text("currency")?,
        lines,
        untaxed: dec(&doc["net_total"]),
        tax: dec(&doc["total_taxes_and_charges"]),
    })
}

impl Client {
    /// PO meta (readable by Purchase roles): whether the correlation field exists and whether a
    /// Purchase Order Workflow is active.
    async fn po_meta(&self) -> Result<(bool, bool), ProviderError> {
        let body = self
            .send(
                reqwest::Method::GET,
                "/api/method/frappe.desk.form.load.getdoctype",
                &[("doctype", DOCTYPE)],
                None,
            )
            .await?;
        let meta = &body["docs"][0];
        let field = meta["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|f| f["fieldname"] == FIELD);
        let flow = meta["__workflow_docs"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|d| d["doctype"] == "Workflow" && d["is_active"].as_i64() == Some(1));
        Ok((field, flow))
    }

    /// `docstatus` of a found PO decides whether it counts as made.
    async fn counted(&self, doc: &Value) -> Result<(), ProviderError> {
        let name = doc["name"].as_str().unwrap_or("?");
        match doc["docstatus"].as_i64() {
            Some(1) => Ok(()),
            Some(0) if self.po_meta().await?.1 => Ok(()),
            Some(0) => Err(err(
                ErrorClass::Conflict,
                format!("ERPNext holds draft {name} for this order, not submitted."),
            )),
            Some(2) => Err(err(
                ErrorClass::Conflict,
                format!("ERPNext purchase order {name} for this order is cancelled."),
            )),
            _ => Err(errors::unreadable("docstatus")),
        }
    }
}

impl PurchaseOrderSink for Client {
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError> {
        let rows = self
            .list(
                DOCTYPE,
                &json!(["name"]),
                &json!([[FIELD, "=", eid]]),
                "modified desc",
                0,
                2,
            )
            .await?;
        let Some(name) = rows.first().and_then(|r| num::name(&r["name"])) else {
            return Ok(None);
        };
        let doc = self.get_doc(DOCTYPE, &name).await?;
        self.counted(&doc).await?;
        target(&doc).map(Some)
    }

    async fn create(&self, po: &NewPo) -> CreateOutcome {
        let body = match payload(po) {
            Ok(b) => b,
            Err(e) => return CreateOutcome::Rejected(e),
        };
        // Without the unique field a retry could not find the PO again: refuse before any POST.
        let workflow = match self.po_meta().await {
            Ok((true, flow)) => flow,
            Ok((false, _)) => {
                return CreateOutcome::Rejected(err(
                    ErrorClass::Validation,
                    format!("Add the unique Custom Field {FIELD} to Purchase Order first."),
                ));
            }
            Err(e) => return CreateOutcome::Rejected(e),
        };
        let sent = self
            .raw(
                reqwest::Method::POST,
                &resource_path(DOCTYPE, None),
                &[],
                Some(("application/json", body.to_string())),
            )
            .await;
        let (status, bytes) = match sent {
            Err(e) => return CreateOutcome::Rejected(e),
            Ok(Err(Failure::Refused(r))) => {
                return CreateOutcome::Rejected(err(
                    ErrorClass::Validation,
                    format!("ERPNext host refused: {r}"),
                ));
            }
            // The request may have reached ERPNext; reconcile looks it up by the field.
            Ok(Err(Failure::Http(_))) => return CreateOutcome::Ambiguous(errors::unsent(None)),
            Ok(Ok(reply)) => reply,
        };
        if !(200..300).contains(&status) {
            let e = errors::from_reply(status, &bytes);
            return match e.class {
                ErrorClass::Conflict => CreateOutcome::Conflict(e),
                ErrorClass::Transient => CreateOutcome::Ambiguous(e),
                _ => CreateOutcome::Rejected(e),
            };
        }
        let Some(name) = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| num::name(&v["data"]["name"]))
        else {
            return CreateOutcome::Ambiguous(errors::unreadable("created name"));
        };
        if workflow {
            return CreateOutcome::Created {
                id: name,
                location: None,
            };
        }
        let one = resource_path(DOCTYPE, Some(&name));
        match self
            .send(
                reqwest::Method::POST,
                &one,
                &[],
                Some(&[("run_method", "submit")]),
            )
            .await
        {
            Ok(_) => CreateOutcome::Created {
                id: name,
                location: None,
            },
            Err(e) => CreateOutcome::Conflict(draft_left(&name, &e)),
        }
    }

    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError> {
        target(&self.get_doc(DOCTYPE, id).await?)
    }
}

/// Draft made, submit not done: a person decides (the draft blocks a second insert).
fn draft_left(name: &str, e: &ProviderError) -> ProviderError {
    errors::err(
        ErrorClass::Conflict,
        format!(
            "ERPNext created draft {name} but did not submit it: {}",
            e.detail
        ),
        e.code.clone(),
        e.http_status,
    )
}

#[cfg(test)]
#[path = "sink_tests.rs"]
mod sink_tests;
