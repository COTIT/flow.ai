//! WF-22 return documents (contracts §16.10, facts §18 G11): `POST /salesreturns` with
//! `salesreturn_number` = correlation id (stock side; received at `receive_status` "received") and
//! `POST /creditnotes?ignore_auto_number_generation=true&invoice_id=` with `creditnote_number` =
//! correlation id, status draft (selling side). Found by that number. UNVERIFIED until W2-L13
//! (a sales return without `salesorder_id`, the status sets, the number filters).

use serde_json::{Value, json};

use super::{Client, errors, num};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf22_return::erp::{Doc, NewDoc},
    },
};

/// `(module, number field, node, id field)` of a step.
fn module(credit: bool) -> (&'static str, &'static str, &'static str, &'static str) {
    if credit {
        (
            "creditnotes",
            "creditnote_number",
            "creditnote",
            "creditnote_id",
        )
    } else {
        (
            "salesreturns",
            "salesreturn_number",
            "salesreturn",
            "salesreturn_id",
        )
    }
}

/// Create body.
pub fn payload(d: &NewDoc) -> Value {
    let (_, field, ..) = module(d.credit);
    let lines: Vec<Value> = d
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_id": l.item, "quantity": number(&l.qty)});
            if d.credit {
                v["rate"] = number(&l.price_unit);
                v["invoice_id"] = json!(d.invoice);
                v["invoice_item_id"] = json!(l.invoice_line);
            }
            v
        })
        .collect();
    let mut v = json!({"customer_id": d.partner, field: d.correlation_id,
                       "reference_number": d.invoice_label, "line_items": lines});
    if d.credit {
        v["status"] = json!("draft");
    }
    v
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Node → document.
pub fn doc(v: &Value, id_field: &str) -> Option<Doc> {
    Some(Doc {
        id: num::id(&v[id_field])?,
        received: v["receive_status"].as_str() == Some("received"),
        qtys: v["line_items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| text(&l["quantity"]))
            .collect(),
        untaxed: text(&v["sub_total"]),
    })
}

impl Client {
    /// The document numbered `eid` (UNVERIFIED filter; a miss is no proof).
    pub async fn wf22_find(&self, credit: bool, eid: &str) -> Result<Option<Doc>, ProviderError> {
        let (module, field, node, id_field) = module(credit);
        match self
            .ids_where(module, field, eid, id_field)
            .await?
            .as_slice()
        {
            [] => Ok(None),
            [one] => {
                let v = self.get_json(&format!("{module}/{one}"), &[]).await?;
                doc(&v[node], id_field)
                    .map(Some)
                    .ok_or_else(|| errors::unreadable(node))
            }
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} {module} share number {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here.
    pub async fn wf22_create(&self, d: &NewDoc) -> CreateOutcome {
        let (module, _, node, id_field) = module(d.credit);
        let credit = [
            ("ignore_auto_number_generation", "true"),
            ("invoice_id", d.invoice.as_str()),
        ];
        let query: &[(&str, &str)] = if d.credit { &credit } else { &[] };
        self.post_once(module, query, &payload(d), node, id_field)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf22_return::erp::DocLine;

    #[test]
    fn documents_are_numbered_by_correlation_and_receive_status_is_read() {
        let mut d = NewDoc {
            credit: true,
            correlation_id: "vz-9".into(),
            scope: "org".into(),
            partner: "4600".into(),
            currency: "KES".into(),
            invoice: "460000000001".into(),
            invoice_label: "INV-1042".into(),
            lines: vec![DocLine {
                invoice_line: "77".into(),
                item: "5".into(),
                uom: None,
                qty: "10".into(),
                price_unit: "33.33".into(),
            }],
        };
        let v = payload(&d);
        assert_eq!(v["creditnote_number"], "vz-9");
        assert_eq!(v["status"], "draft");
        assert_eq!(v["line_items"][0]["invoice_item_id"], "77");
        d.credit = false;
        let v = payload(&d);
        assert_eq!(v["salesreturn_number"], "vz-9");
        assert!(v["line_items"][0]["rate"].is_null());
        let r = doc(
            &json!({"salesreturn_id": "88", "receive_status": "received",
                    "line_items": [{"quantity": 10}]}),
            "salesreturn_id",
        )
        .unwrap();
        assert!(r.received);
        assert_eq!(r.qtys, vec!["10"]);
    }
}
