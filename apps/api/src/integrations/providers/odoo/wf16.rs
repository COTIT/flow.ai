//! WF-16 draft quotation (contracts §16.10, R3-F2 fields): `sale.order` `create` in state draft
//! with `client_order_ref` = correlation id (G8) and `company_id`; `search_read` by that field;
//! `read` back `state` and `amount_untaxed`. Never confirmed (D-W12). UNVERIFIED until W2-L11.

use serde_json::{Value, json};

use super::Client;
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf06_replenish::read::odoo_rejected,
        wf13_ic_bill::target::number,
        wf16_ic_order::target::{NewOrder, Order},
    },
};

const MODEL: &str = "sale.order";
const FIELDS: [&str; 3] = ["id", "state", "amount_untaxed"];

fn unreadable() -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: "Odoo sent a sales order that could not be read.".into(),
        code: None,
        http_status: Some(200),
    }
}

fn int(s: &str, what: &str) -> Result<i64, ProviderError> {
    s.parse().map_err(|_| ProviderError {
        class: ErrorClass::Validation,
        detail: format!("{what} must be an Odoo id."),
        code: None,
        http_status: None,
    })
}

fn order(v: &Value) -> Result<Order, ProviderError> {
    Ok(Order {
        id: v["id"].as_i64().ok_or_else(unreadable)?.to_string(),
        draft: v["state"].as_str() == Some("draft"),
        untaxed: match &v["amount_untaxed"] {
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
    })
}

/// `vals_list` for one create. Quantities and prices go as exact JSON numbers.
pub fn payload(o: &NewOrder) -> Result<Value, ProviderError> {
    let mut lines = vec![];
    for l in &o.lines {
        let mut v = json!({"product_id": int(&l.item, "Each item")?,
                           "product_uom_qty": number(&l.qty),
                           "price_unit": number(&l.price_unit)});
        if let Some(u) = &l.uom {
            v["product_uom_id"] = json!(int(u, "Each unit")?);
        }
        lines.push(json!([0, 0, v]));
    }
    Ok(json!({"vals_list": [{
        "partner_id": int(&o.customer, "The customer")?,
        "company_id": int(&o.scope, "The company")?,
        "client_order_ref": o.correlation_id,
        "origin": o.source_label,
        "order_line": lines,
    }]}))
}

impl Client {
    /// The quotation whose `client_order_ref` is `eid` (G8: not unique in Odoo, two is a conflict).
    pub async fn wf16_find(&self, eid: &str) -> Result<Option<Order>, ProviderError> {
        let rows = self
            .call(
                MODEL,
                "search_read",
                json!({"domain": [["client_order_ref", "=", eid]], "fields": FIELDS, "limit": 2}),
            )
            .await?;
        match rows.as_array().map(Vec::as_slice) {
            Some([]) => Ok(None),
            Some([one]) => order(one).map(Some),
            Some(_) => Err(ProviderError {
                class: ErrorClass::Conflict,
                detail: format!("Odoo has more than one sales order with reference {eid}."),
                code: None,
                http_status: None,
            }),
            None => Err(unreadable()),
        }
    }

    /// One `create`. An Odoo exception body means nothing was committed (JSON-2 transaction).
    pub async fn wf16_create(&self, o: &NewOrder) -> CreateOutcome {
        let body = match payload(o) {
            Ok(b) => b,
            Err(e) => return CreateOutcome::Rejected(e),
        };
        match self.call(MODEL, "create", body).await {
            Ok(v) => match v.get(0).and_then(Value::as_i64) {
                Some(id) => CreateOutcome::Created {
                    id: id.to_string(),
                    location: None,
                },
                None => CreateOutcome::Ambiguous(unreadable()),
            },
            Err(e) if odoo_rejected(&e) => CreateOutcome::Rejected(e),
            Err(mut e) => {
                e.class = ErrorClass::Ambiguous;
                CreateOutcome::Ambiguous(e)
            }
        }
    }

    /// Read sales order `id` back.
    pub async fn wf16_read(&self, id: &str) -> Result<Order, ProviderError> {
        let id = int(id, "A sales order id")?;
        let rows = self
            .call(MODEL, "read", json!({"ids": [id], "fields": FIELDS}))
            .await?;
        rows.get(0).map_or_else(|| Err(unreadable()), order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf16_ic_order::target::OrderLine;

    #[test]
    fn quotation_carries_reference_company_and_po_price() {
        let o = NewOrder {
            correlation_id: "vz-ab".into(),
            scope: "1".into(),
            customer: "9".into(),
            currency: "KES".into(),
            source_label: "P00041".into(),
            lines: vec![OrderLine {
                item: "3".into(),
                uom: Some("1".into()),
                qty: "10".into(),
                price_unit: "100.05".into(),
            }],
        };
        let v = payload(&o).unwrap();
        let vals = &v["vals_list"][0];
        assert_eq!(vals["client_order_ref"], "vz-ab");
        assert_eq!(vals["company_id"], 1);
        assert_eq!(vals["order_line"][0][2]["price_unit"].to_string(), "100.05");
        assert!(vals.get("state").is_none(), "stays a quotation");
        let r = order(&json!({"id": 5, "state": "draft", "amount_untaxed": 1000.5})).unwrap();
        assert!(r.draft);
        assert_eq!(r.untaxed.as_deref(), Some("1000.5"));
    }
}
