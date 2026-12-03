//! WF-16 draft sales order (contracts §16.10, R2-N7 fields): `POST /salesOrder` with `externalId` =
//! correlation id and `orderStatus` "Pending Approval" (D-W12: a person approves it in NetSuite);
//! find by `q=externalId IS`; read back `orderStatus` and `subtotal`. UNVERIFIED until W2-L11.

use serde_json::{Value, json};

use super::{
    Client, RECORD_PATH, errors,
    wf13::{digits, invalid},
};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf16_ic_order::target::{NewOrder, Order},
    },
};

const RECORD: &str = "salesOrder";
/// `orderStatus` id of "Pending Approval".
const PENDING_APPROVAL: &str = "A";

/// Create body.
pub fn payload(o: &NewOrder) -> Result<Value, ProviderError> {
    if !digits(&o.customer) || !digits(&o.scope) {
        return Err(invalid("Customer and subsidiary"));
    }
    let mut items = vec![];
    for l in &o.lines {
        if !digits(&l.item) {
            return Err(invalid("Each item"));
        }
        let mut v = json!({"item": {"id": l.item}, "quantity": number(&l.qty),
                           "rate": number(&l.price_unit)});
        if let Some(u) = &l.uom {
            v["units"] = json!({"id": u});
        }
        items.push(v);
    }
    Ok(
        json!({"externalId": o.correlation_id, "entity": {"id": o.customer},
              "subsidiary": {"id": o.scope}, "currency": {"refName": o.currency},
              "otherRefNum": o.source_label, "orderStatus": {"id": PENDING_APPROVAL},
              "item": {"items": items}}),
    )
}

/// Read-back body → order; untaxed = `subtotal` as read.
pub fn order(id: &str, v: &Value) -> Order {
    Order {
        id: id.to_owned(),
        draft: v["orderStatus"]["id"].as_str() == Some(PENDING_APPROVAL),
        untaxed: match &v["subtotal"] {
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
    }
}

impl Client {
    /// The sales order with `externalId = eid` (PARTIAL N2: a miss is no proof of absence).
    pub async fn wf16_find(&self, eid: &str) -> Result<Option<Order>, ProviderError> {
        match self.ids_by_external_id(RECORD, eid).await?.as_slice() {
            [] => Ok(None),
            [one] => self.wf16_read(one).await.map(Some),
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} sales orders share external id {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here.
    pub async fn wf16_create(&self, o: &NewOrder) -> CreateOutcome {
        match payload(o) {
            Ok(v) => self.post_record(RECORD, &v).await,
            Err(e) => CreateOutcome::Rejected(e),
        }
    }

    /// GET the sales order.
    pub async fn wf16_read(&self, id: &str) -> Result<Order, ProviderError> {
        if !digits(id) {
            return Err(invalid("A sales order id"));
        }
        let v = self
            .get_json(&format!("{RECORD_PATH}/{RECORD}/{id}"))
            .await?;
        Ok(order(id, &v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf16_ic_order::target::OrderLine;

    #[test]
    fn body_is_pending_approval_with_external_id_and_po_price() {
        let o = NewOrder {
            correlation_id: "vz-ab12".into(),
            scope: "2".into(),
            customer: "31".into(),
            currency: "KES".into(),
            source_label: "PO-41".into(),
            lines: vec![OrderLine {
                item: "8".into(),
                uom: None,
                qty: "2".into(),
                price_unit: "80.25".into(),
            }],
        };
        let v = payload(&o).unwrap();
        assert_eq!(v["externalId"], "vz-ab12");
        assert_eq!(v["orderStatus"]["id"], "A");
        assert_eq!(v["item"]["items"][0]["rate"].to_string(), "80.25");
        let r = order(
            "88",
            &json!({"orderStatus": {"id": "A"}, "subtotal": 160.5}),
        );
        assert!(r.draft);
        assert_eq!(r.untaxed.as_deref(), Some("160.5"));
    }
}
