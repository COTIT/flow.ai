//! WF-22 return documents (contracts §16.10, facts R5 G11): a return Delivery Note (stock side)
//! and a return Sales Invoice = credit note (selling side), both `is_return = 1` with negative
//! quantities, inserted as drafts carrying `verzo_correlation_id` (as §13.8), never submitted: a
//! person books the goods in. Found by that field. UNVERIFIED until W2-L13 (quantity sign, whether
//! a stand-alone return Delivery Note is accepted without `return_against`).

use serde_json::{Value, json};

use super::{Client, errors, num, sink::FIELD};
use crate::{
    integrations::capability::{CreateOutcome, ProviderError},
    workflows::{
        wf13_ic_bill::target::number,
        wf22_return::erp::{Doc, NewDoc},
    },
};

fn doctype(credit: bool) -> &'static str {
    if credit {
        "Sales Invoice"
    } else {
        "Delivery Note"
    }
}

/// Insert body (draft). The credit note points at its invoice and never moves stock.
pub fn payload(d: &NewDoc) -> Value {
    let items: Vec<Value> = d
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_code": l.item, "qty": number(&format!("-{}", l.qty))});
            if d.credit {
                v["rate"] = number(&l.price_unit);
                if let Some(u) = &l.uom {
                    v["uom"] = json!(u);
                }
            }
            v
        })
        .collect();
    let mut v = json!({"customer": d.partner, "company": d.scope, "is_return": 1,
                       FIELD: d.correlation_id, "items": items});
    if d.credit {
        v["currency"] = json!(d.currency);
        v["return_against"] = json!(d.invoice);
        v["update_stock"] = json!(0);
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

/// Document → read-back: booked in once submitted (`docstatus` 1).
pub fn doc(v: &Value) -> Result<Doc, ProviderError> {
    Ok(Doc {
        id: num::name(&v["name"]).ok_or_else(|| errors::unreadable("name"))?,
        received: v["docstatus"].as_i64() == Some(1),
        qtys: v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| text(&l["qty"]))
            .collect(),
        untaxed: text(&v["net_total"]),
    })
}

impl Client {
    /// The return document carrying `eid` in the correlation field.
    pub async fn wf22_find(&self, credit: bool, eid: &str) -> Result<Option<Doc>, ProviderError> {
        match self.name_by_correlation(doctype(credit), eid).await? {
            Some(name) => doc(&self.get_doc(doctype(credit), &name).await?).map(Some),
            None => Ok(None),
        }
    }

    /// One insert, never submitted.
    pub async fn wf22_create(&self, d: &NewDoc) -> CreateOutcome {
        self.insert_draft(doctype(d.credit), &payload(d)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf22_return::erp::DocLine;

    #[test]
    fn return_documents_are_negative_drafts_with_the_field() {
        let mut d = NewDoc {
            credit: false,
            correlation_id: "vz-1".into(),
            scope: "Depot Ltd".into(),
            partner: "SHOP-CUST".into(),
            currency: "KES".into(),
            invoice: "ACC-SINV-1042".into(),
            invoice_label: "ACC-SINV-1042".into(),
            lines: vec![DocLine {
                invoice_line: "r1".into(),
                item: "MAIZE-50".into(),
                uom: Some("Nos".into()),
                qty: "10".into(),
                price_unit: "33.33".into(),
            }],
        };
        let v = payload(&d);
        assert_eq!(v["is_return"], 1);
        assert_eq!(v["items"][0]["qty"].to_string(), "-10");
        assert!(
            v["items"][0]["rate"].is_null(),
            "a receipt carries no price"
        );
        assert!(v["return_against"].is_null());
        d.credit = true;
        let v = payload(&d);
        assert_eq!(v["return_against"], "ACC-SINV-1042");
        assert_eq!(v["update_stock"], 0);
        assert_eq!(v["items"][0]["rate"].to_string(), "33.33");
        let r =
            doc(&json!({"name": "DN-RET-1", "docstatus": 0, "items": [{"qty": -10.0}]})).unwrap();
        assert!(!r.received);
        assert_eq!(r.qtys, vec!["-10.0"]);
    }
}
