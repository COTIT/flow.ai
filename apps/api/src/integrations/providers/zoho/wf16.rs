//! WF-16 draft sales order (contracts §16.10, facts §11): `POST
//! /salesorders?ignore_auto_number_generation=true` with `salesorder_number` = correlation id (ZW7
//! style) and status draft (D-W12); find by `GET /salesorders?salesorder_number=`; read back
//! `status` and `sub_total`. UNVERIFIED until W2-L11.

use serde_json::{Value, json};

use super::{Client, errors, num};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf16_ic_order::target::{NewOrder, Order},
    },
};

const MODULE: &str = "salesorders";

/// Create body.
pub fn payload(o: &NewOrder) -> Value {
    let lines: Vec<Value> = o
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_id": l.item, "quantity": number(&l.qty),
                               "rate": number(&l.price_unit)});
            if let Some(u) = &l.uom {
                v["unit"] = json!(u);
            }
            v
        })
        .collect();
    json!({"customer_id": o.customer, "salesorder_number": o.correlation_id,
           "reference_number": o.source_label, "status": "draft", "line_items": lines})
}

/// Sales order node → order.
pub fn order(v: &Value) -> Option<Order> {
    Some(Order {
        id: num::id(&v["salesorder_id"])?,
        draft: v["status"].as_str() == Some("draft"),
        untaxed: match &v["sub_total"] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.clone()),
            _ => None,
        },
    })
}

impl Client {
    /// The sales order numbered `eid` (UNVERIFIED filter; a miss is no proof).
    pub async fn wf16_find(&self, eid: &str) -> Result<Option<Order>, ProviderError> {
        let hits = self
            .ids_where(MODULE, "salesorder_number", eid, "salesorder_id")
            .await?;
        match hits.as_slice() {
            [] => Ok(None),
            [one] => self.wf16_read(one).await.map(Some),
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} sales orders share number {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here.
    pub async fn wf16_create(&self, o: &NewOrder) -> CreateOutcome {
        let q = [("ignore_auto_number_generation", "true")];
        self.post_once(MODULE, &q, &payload(o), "salesorder", "salesorder_id")
            .await
    }

    /// GET the sales order.
    pub async fn wf16_read(&self, id: &str) -> Result<Order, ProviderError> {
        let v = self.get_json(&format!("{MODULE}/{id}"), &[]).await?;
        order(&v["salesorder"]).ok_or_else(|| errors::unreadable("sales order"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_order_numbered_by_correlation_and_read_back() {
        let o = NewOrder {
            correlation_id: "vz-99".into(),
            scope: "org".into(),
            customer: "4600".into(),
            currency: "KES".into(),
            source_label: "PO-1".into(),
            lines: vec![],
        };
        let v = payload(&o);
        assert_eq!(v["salesorder_number"], "vz-99");
        assert_eq!(v["status"], "draft");
        let r =
            order(&json!({"salesorder_id": "77", "status": "draft", "sub_total": 300.5})).unwrap();
        assert!(r.draft);
        assert_eq!(r.untaxed.as_deref(), Some("300.5"));
    }
}
