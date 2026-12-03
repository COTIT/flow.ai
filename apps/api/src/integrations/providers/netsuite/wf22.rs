//! WF-22 return documents (contracts §16.10, facts R5 G11): `POST /returnAuthorization` (stock
//! side) and `POST /creditMemo` (selling side, `createdFrom` the invoice), each with `externalId` =
//! correlation id; find by `q=externalId IS`; read back with sub-resources. The return
//! authorization counts as received at `orderStatus` F (Pending Refund) or G (Refunded).
//! UNVERIFIED until W2-L13 (create bodies, the state a new return authorization starts in).

use serde_json::{Value, json};

use super::{
    Client, RECORD_PATH, errors,
    wf13::{digits, invalid},
};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf22_return::erp::{Doc, NewDoc},
    },
};

fn record(credit: bool) -> &'static str {
    if credit {
        "creditMemo"
    } else {
        "returnAuthorization"
    }
}

/// Create body.
pub fn payload(d: &NewDoc) -> Result<Value, ProviderError> {
    if !digits(&d.partner) || !digits(&d.scope) {
        return Err(invalid("Customer and subsidiary"));
    }
    let mut items = vec![];
    for l in &d.lines {
        if !digits(&l.item) {
            return Err(invalid("Each item"));
        }
        let mut v = json!({"item": {"id": l.item}, "quantity": number(&l.qty)});
        if d.credit {
            v["rate"] = number(&l.price_unit);
        }
        items.push(v);
    }
    let mut v = json!({"externalId": d.correlation_id, "entity": {"id": d.partner},
                       "subsidiary": {"id": d.scope}, "memo": d.invoice_label,
                       "item": {"items": items}});
    if d.credit {
        if !digits(&d.invoice) {
            return Err(invalid("The invoice"));
        }
        v["createdFrom"] = json!({"id": d.invoice});
    }
    Ok(v)
}

/// Read-back body → document.
pub fn doc(id: &str, v: &Value) -> Doc {
    Doc {
        id: id.to_owned(),
        received: matches!(v["orderStatus"]["id"].as_str(), Some("F" | "G")),
        qtys: v["item"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| match &l["quantity"] {
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        untaxed: match &v["subtotal"] {
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
    }
}

impl Client {
    /// The document with `externalId = eid` (PARTIAL N2: a miss is no proof of absence).
    pub async fn wf22_find(&self, credit: bool, eid: &str) -> Result<Option<Doc>, ProviderError> {
        let rec = record(credit);
        match self.ids_by_external_id(rec, eid).await?.as_slice() {
            [] => Ok(None),
            [one] => {
                let path = format!("{RECORD_PATH}/{rec}/{one}?expandSubResources=true");
                Ok(Some(doc(one, &self.get_json(&path).await?)))
            }
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} {rec} records share external id {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here.
    pub async fn wf22_create(&self, d: &NewDoc) -> CreateOutcome {
        match payload(d) {
            Ok(v) => self.post_record(record(d.credit), &v).await,
            Err(e) => CreateOutcome::Rejected(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf22_return::erp::DocLine;

    #[test]
    fn credit_memo_points_at_the_invoice_and_receipt_state_is_read() {
        let mut d = NewDoc {
            credit: true,
            correlation_id: "vz-ab".into(),
            scope: "2".into(),
            partner: "31".into(),
            currency: "KES".into(),
            invoice: "1042".into(),
            invoice_label: "INV1042".into(),
            lines: vec![DocLine {
                invoice_line: "1042:1".into(),
                item: "8".into(),
                uom: None,
                qty: "10".into(),
                price_unit: "33.33".into(),
            }],
        };
        let v = payload(&d).unwrap();
        assert_eq!(v["externalId"], "vz-ab");
        assert_eq!(v["createdFrom"]["id"], "1042");
        assert_eq!(v["item"]["items"][0]["rate"].to_string(), "33.33");
        d.credit = false;
        let v = payload(&d).unwrap();
        assert!(v["createdFrom"].is_null());
        assert!(v["item"]["items"][0]["rate"].is_null());
        let pending = doc("9", &json!({"orderStatus": {"id": "B"}}));
        assert!(!pending.received, "Pending Receipt is not received");
        let got = doc(
            "9",
            &json!({"orderStatus": {"id": "F"}, "item": {"items": [{"quantity": 10}]}}),
        );
        assert!(got.received);
        assert_eq!(got.qtys, vec!["10"]);
        d.partner = "x".into();
        assert!(payload(&d).is_err());
    }
}
