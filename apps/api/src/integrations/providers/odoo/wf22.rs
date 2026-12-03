//! WF-22 return documents (contracts §16.10, facts R5 G11). Credit note: `account.move` `create`
//! with `move_type` `out_refund`, draft, `ref` = correlation id, found by that field. Return
//! receipt: the `stock.return.picking` wizard on the one done delivery to this partner holding
//! the items (two or none: refused, never guessed), `action_create_returns`, then the new
//! picking's `origin` gets the correlation id (the handle reconcile searches). The picking is
//! received when its `state` is `done`. UNVERIFIED until W2-L13 (JSON-2 wizard call sequence).

use serde_json::{Value, json};

use super::Client;
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf06_replenish::read::odoo_rejected,
        wf13_ic_bill::target::number,
        wf22_return::erp::{Doc, NewDoc},
    },
};

const PICKING: &str = "stock.picking";
const WIZARD: &str = "stock.return.picking";
const MOVE: &str = "account.move";

fn error(class: ErrorClass, detail: &str) -> ProviderError {
    ProviderError {
        class,
        detail: detail.into(),
        code: None,
        http_status: None,
    }
}

fn unreadable() -> ProviderError {
    error(
        ErrorClass::Unknown,
        "Odoo sent a return document that could not be read.",
    )
}

fn int(s: &str, what: &str) -> Result<i64, ProviderError> {
    s.parse().map_err(|_| {
        error(
            ErrorClass::Validation,
            &format!("{what} must be an Odoo id."),
        )
    })
}

/// `vals_list` of the draft credit note. Quantities and prices go as exact JSON numbers.
pub fn credit_payload(d: &NewDoc) -> Result<Value, ProviderError> {
    let mut lines = vec![];
    for l in &d.lines {
        lines.push(json!([0, 0, {"product_id": int(&l.item, "Each item")?,
                                 "quantity": number(&l.qty),
                                 "price_unit": number(&l.price_unit)}]));
    }
    Ok(json!({"vals_list": [{
        "move_type": "out_refund",
        "partner_id": int(&d.partner, "The customer")?,
        "company_id": int(&d.scope, "The company")?,
        "ref": d.correlation_id,
        "invoice_origin": d.invoice_label,
        "invoice_line_ids": lines,
    }]}))
}

/// Wizard lines: each returned item on its delivery move.
pub fn wizard_lines(d: &NewDoc, moves: &[Value]) -> Result<Vec<Value>, ProviderError> {
    let mut out = vec![];
    for l in &d.lines {
        let item = int(&l.item, "Each item")?;
        let Some(m) = moves
            .iter()
            .find(|m| m["product_id"][0].as_i64() == Some(item))
        else {
            return Err(error(
                ErrorClass::Validation,
                "The Odoo delivery does not hold every returned item. Make the return in Odoo.",
            ));
        };
        out.push(
            json!([0, 0, {"product_id": item, "quantity": number(&l.qty),
                               "move_id": m["id"]}]),
        );
    }
    Ok(out)
}

fn one(rows: &Value) -> Result<Option<&Value>, ProviderError> {
    match rows.as_array().map(Vec::as_slice) {
        Some([]) => Ok(None),
        Some([one]) => Ok(Some(one)),
        Some(_) => Err(error(
            ErrorClass::Conflict,
            "Odoo has more than one return document with this reference.",
        )),
        None => Err(unreadable()),
    }
}

impl Client {
    /// The credit note whose `ref` is `eid`, or the return picking whose `origin` holds it.
    pub async fn wf22_find(&self, credit: bool, eid: &str) -> Result<Option<Doc>, ProviderError> {
        let (model, args) = if credit {
            (
                MOVE,
                json!({"domain": [["ref", "=", eid], ["move_type", "=", "out_refund"]],
                       "fields": ["id", "state", "amount_untaxed"], "limit": 2}),
            )
        } else {
            (
                PICKING,
                json!({"domain": [["origin", "ilike", eid]], "fields": ["id", "state"], "limit": 2}),
            )
        };
        let rows = self.call(model, "search_read", args).await?;
        let Some(v) = one(&rows)? else {
            return Ok(None);
        };
        Ok(Some(Doc {
            id: v["id"].as_i64().ok_or_else(unreadable)?.to_string(),
            received: !credit && v["state"].as_str() == Some("done"),
            // shortcut: move quantities not read back, add a `stock.move` read after W2-L13.
            qtys: vec![],
            untaxed: match &v["amount_untaxed"] {
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            },
        }))
    }

    /// One create. An Odoo exception body means nothing was committed (JSON-2 transaction).
    pub async fn wf22_create(&self, d: &NewDoc) -> CreateOutcome {
        if !d.credit {
            return self.wf22_receipt(d).await;
        }
        let body = match credit_payload(d) {
            Ok(b) => b,
            Err(e) => return CreateOutcome::Rejected(e),
        };
        match self.call(MOVE, "create", body).await {
            Ok(v) => match v.get(0).and_then(Value::as_i64) {
                Some(id) => CreateOutcome::Created {
                    id: id.to_string(),
                    location: None,
                },
                None => CreateOutcome::Ambiguous(unreadable()),
            },
            Err(e) if odoo_rejected(&e) => CreateOutcome::Rejected(e),
            Err(e) => ambiguous(e),
        }
    }

    /// The transient wizard on the one matching delivery; nothing is in stock yet.
    async fn wf22_wizard(&self, d: &NewDoc) -> Result<i64, ProviderError> {
        let items: Vec<i64> = d
            .lines
            .iter()
            .map(|l| int(&l.item, "Each item"))
            .collect::<Result<_, _>>()?;
        let found = self
            .call(
                PICKING,
                "search_read",
                json!({"domain": [["company_id", "=", int(&d.scope, "The company")?],
                                  ["partner_id", "=", int(&d.partner, "The partner")?],
                                  ["picking_type_code", "=", "outgoing"], ["state", "=", "done"],
                                  ["move_ids.product_id", "in", items]],
                       "fields": ["id"], "limit": 2}),
            )
            .await?;
        let picking = match found.as_array().map(Vec::as_slice) {
            Some([one]) => one["id"].as_i64().ok_or_else(unreadable)?,
            _ => {
                return Err(error(
                    ErrorClass::Validation,
                    "Sayla could not tell which Odoo delivery these goods came from. Make the return in Odoo.",
                ));
            }
        };
        let moves = self
            .call(
                "stock.move",
                "search_read",
                json!({"domain": [["picking_id", "=", picking], ["product_id", "in", items]],
                       "fields": ["id", "product_id"]}),
            )
            .await?;
        let lines = wizard_lines(d, moves.as_array().map_or(&[][..], Vec::as_slice))?;
        let made = self
            .call(
                WIZARD,
                "create",
                json!({"vals_list": [{"picking_id": picking, "product_return_moves": lines}]}),
            )
            .await?;
        made.get(0).and_then(Value::as_i64).ok_or_else(unreadable)
    }

    async fn wf22_receipt(&self, d: &NewDoc) -> CreateOutcome {
        let wizard = match self.wf22_wizard(d).await {
            Ok(w) => w,
            Err(e) => return CreateOutcome::Rejected(e),
        };
        let made = match self
            .call(WIZARD, "action_create_returns", json!({"ids": [wizard]}))
            .await
        {
            Ok(v) => v["res_id"].as_i64(),
            Err(e) if odoo_rejected(&e) => return CreateOutcome::Rejected(e),
            Err(e) => return ambiguous(e),
        };
        let Some(id) = made else {
            return CreateOutcome::Ambiguous(unreadable());
        };
        // The handle: without it reconcile cannot find the picking, so a failed write is unclear.
        let origin = format!("Return {} ({})", d.invoice_label, d.correlation_id);
        let vals = json!({"ids": [id], "vals": {"origin": origin}});
        match self.call(PICKING, "write", vals).await {
            Ok(_) => CreateOutcome::Created {
                id: id.to_string(),
                location: None,
            },
            Err(e) => ambiguous(e),
        }
    }
}

fn ambiguous(mut e: ProviderError) -> CreateOutcome {
    e.class = ErrorClass::Ambiguous;
    CreateOutcome::Ambiguous(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf22_return::erp::DocLine;

    fn new() -> NewDoc {
        NewDoc {
            credit: true,
            correlation_id: "vz-7".into(),
            scope: "1".into(),
            partner: "9".into(),
            currency: "KES".into(),
            invoice: "1042".into(),
            invoice_label: "INV/2026/1042".into(),
            lines: vec![DocLine {
                invoice_line: "10421".into(),
                item: "3".into(),
                uom: None,
                qty: "10".into(),
                price_unit: "33.33".into(),
            }],
        }
    }

    #[test]
    fn credit_note_is_a_draft_refund_with_the_reference() {
        let v = credit_payload(&new()).unwrap();
        let m = &v["vals_list"][0];
        assert_eq!(m["move_type"], "out_refund");
        assert_eq!(m["ref"], "vz-7");
        assert_eq!(
            m["invoice_line_ids"][0][2]["price_unit"].to_string(),
            "33.33"
        );
        assert!(m["state"].is_null(), "never posted");
    }

    #[test]
    fn wizard_lines_need_every_item_on_the_delivery() {
        let moves = [json!({"id": 501, "product_id": [3, "Maize"]})];
        let l = wizard_lines(&new(), &moves).unwrap();
        assert_eq!(l[0][2]["move_id"], 501);
        assert_eq!(l[0][2]["quantity"].to_string(), "10");
        assert!(wizard_lines(&new(), &[]).is_err());
    }
}
