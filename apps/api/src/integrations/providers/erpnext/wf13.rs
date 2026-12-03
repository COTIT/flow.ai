//! WF-13 draft Purchase Invoice (contracts §16.10, facts §6, §11.4): insert with the customer-made
//! Custom Field `verzo_correlation_id` (as §13.8), never submitted (D-W12: docstatus stays 0);
//! find by that field; read back `docstatus` and `net_total`. UNVERIFIED until W2-L7.

use serde_json::{Value, json};

use super::{Client, errors, num, resource_path, sink::FIELD};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    outbound::Failure,
    workflows::wf13_ic_bill::target::{Bill, NewBill, number},
};

const DOCTYPE: &str = "Purchase Invoice";

/// Insert body (draft): supplier, company, currency, bill number, correlation field, lines.
pub fn payload(b: &NewBill) -> Value {
    let items: Vec<Value> = b
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_code": l.item, "qty": number(&l.qty),
                               "rate": number(&l.price_unit)});
            if let Some(u) = &l.uom {
                v["uom"] = json!(u);
            }
            if let Some(a) = &l.account {
                v["expense_account"] = json!(a);
            }
            v
        })
        .collect();
    json!({"supplier": b.vendor, "company": b.scope, "currency": b.currency,
           "bill_no": b.source_label, FIELD: b.correlation_id, "items": items})
}

fn bill(doc: &Value) -> Result<Bill, ProviderError> {
    Ok(Bill {
        id: num::name(&doc["name"]).ok_or_else(|| errors::unreadable("name"))?,
        draft: doc["docstatus"].as_i64() == Some(0),
        untaxed: match &doc["net_total"] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.clone()),
            _ => None,
        },
    })
}

impl Client {
    /// The Purchase Invoice carrying `eid` in the correlation field.
    pub async fn wf13_find(&self, eid: &str) -> Result<Option<Bill>, ProviderError> {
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
        self.wf13_read(&name).await.map(Some)
    }

    /// One insert, never submitted. A unique hit on the field is `Conflict` (reconcile finds it).
    pub async fn wf13_create(&self, b: &NewBill) -> CreateOutcome {
        let sent = self
            .raw(
                reqwest::Method::POST,
                &resource_path(DOCTYPE, None),
                &[],
                Some(("application/json", payload(b).to_string())),
            )
            .await;
        let (status, bytes) = match sent {
            Err(e) => return CreateOutcome::Rejected(e),
            Ok(Err(Failure::Refused(r))) => {
                return CreateOutcome::Rejected(errors::err(
                    ErrorClass::Validation,
                    format!("ERPNext host refused: {r}"),
                    None,
                    None,
                ));
            }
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
        match serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| num::name(&v["data"]["name"]))
        {
            Some(id) => CreateOutcome::Created { id, location: None },
            None => CreateOutcome::Ambiguous(errors::unreadable("created name")),
        }
    }

    /// Read Purchase Invoice `name` back.
    pub async fn wf13_read(&self, name: &str) -> Result<Bill, ProviderError> {
        bill(&self.get_doc(DOCTYPE, name).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf13_ic_bill::target::BillLine;

    #[test]
    fn draft_body_carries_field_and_exact_numbers() {
        let b = NewBill {
            correlation_id: "vz-0123".into(),
            scope: "Mfg Ltd".into(),
            vendor: "HQ Ltd".into(),
            currency: "KES".into(),
            source_label: "INV/2026/0041".into(),
            lines: vec![BillLine {
                item: "MAIZE-50".into(),
                uom: Some("Nos".into()),
                account: Some("Purchases - ML".into()),
                qty: "10.000".into(),
                price_unit: "116.05".into(),
            }],
        };
        let v = payload(&b);
        assert_eq!(v[FIELD], "vz-0123");
        assert_eq!(v["items"][0]["rate"].to_string(), "116.05");
        assert!(v.get("docstatus").is_none(), "never submitted");
    }
}
