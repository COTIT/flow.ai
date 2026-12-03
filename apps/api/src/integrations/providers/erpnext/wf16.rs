//! WF-16 draft Sales Order (contracts §16.10, facts §11.7): insert with the customer-made Custom
//! Field `verzo_correlation_id` (as §13.8), never submitted (D-W12: docstatus stays 0); find by
//! that field; read back `docstatus` and `net_total`. UNVERIFIED until W2-L11 (whether
//! `delivery_date` is mandatory on the seller's site).

use serde_json::{Value, json};

use super::{Client, errors, num, sink::FIELD};
use crate::{
    integrations::capability::{CreateOutcome, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf16_ic_order::target::{NewOrder, Order},
    },
};

const DOCTYPE: &str = "Sales Order";

/// Insert body (draft): customer, company, currency, PO number, correlation field, lines.
pub fn payload(o: &NewOrder) -> Value {
    let items: Vec<Value> = o
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_code": l.item, "qty": number(&l.qty),
                               "rate": number(&l.price_unit)});
            if let Some(u) = &l.uom {
                v["uom"] = json!(u);
            }
            v
        })
        .collect();
    json!({"customer": o.customer, "company": o.scope, "currency": o.currency,
           "po_no": o.source_label, FIELD: o.correlation_id, "items": items})
}

fn order(doc: &Value) -> Result<Order, ProviderError> {
    Ok(Order {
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
    /// The Sales Order carrying `eid` in the correlation field.
    pub async fn wf16_find(&self, eid: &str) -> Result<Option<Order>, ProviderError> {
        match self.name_by_correlation(DOCTYPE, eid).await? {
            Some(name) => self.wf16_read(&name).await.map(Some),
            None => Ok(None),
        }
    }

    /// One insert, never submitted.
    pub async fn wf16_create(&self, o: &NewOrder) -> CreateOutcome {
        self.insert_draft(DOCTYPE, &payload(o)).await
    }

    /// Read Sales Order `name` back.
    pub async fn wf16_read(&self, name: &str) -> Result<Order, ProviderError> {
        order(&self.get_doc(DOCTYPE, name).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf16_ic_order::target::OrderLine;

    #[test]
    fn draft_body_carries_field_po_number_and_exact_price() {
        let o = NewOrder {
            correlation_id: "vz-0123".into(),
            scope: "HQ Ltd".into(),
            customer: "MFG-CUST".into(),
            currency: "KES".into(),
            source_label: "PUR-ORD-1".into(),
            lines: vec![OrderLine {
                item: "ITEM-1".into(),
                uom: Some("Nos".into()),
                qty: "10.000".into(),
                price_unit: "116.05".into(),
            }],
        };
        let v = payload(&o);
        assert_eq!(v[FIELD], "vz-0123");
        assert_eq!(v["po_no"], "PUR-ORD-1");
        assert_eq!(v["items"][0]["rate"].to_string(), "116.05");
        assert!(v.get("docstatus").is_none(), "never submitted");
    }
}
