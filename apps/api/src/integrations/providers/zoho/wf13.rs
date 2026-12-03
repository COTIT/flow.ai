//! WF-13 bill (contracts §16.10, facts §8 bill operations): `POST /bills` with `reference_number` =
//! correlation id and status draft (D-W12); find by `GET /bills?reference_number=`; read back
//! `status` and `sub_total`. UNVERIFIED until W2-L8 (draft support on bills, reference filter).

use serde_json::{Value, json};

use super::{Client, errors, num};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    outbound::Failure,
    workflows::wf13_ic_bill::target::{Bill, NewBill, number},
};

/// Create body.
pub fn payload(b: &NewBill) -> Value {
    let lines: Vec<Value> = b
        .lines
        .iter()
        .map(|l| {
            let mut v = json!({"item_id": l.item, "quantity": number(&l.qty),
                               "rate": number(&l.price_unit)});
            if let Some(a) = &l.account {
                v["account_id"] = json!(a);
            }
            if let Some(u) = &l.uom {
                v["unit"] = json!(u);
            }
            v
        })
        .collect();
    json!({"vendor_id": b.vendor, "bill_number": b.source_label,
           "reference_number": b.correlation_id, "status": "draft", "line_items": lines})
}

/// Bill node → bill.
pub fn bill(v: &Value) -> Option<Bill> {
    Some(Bill {
        id: num::id(&v["bill_id"])?,
        draft: v["status"].as_str() == Some("draft"),
        untaxed: match &v["sub_total"] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.clone()),
            _ => None,
        },
    })
}

impl Client {
    /// The bill with `reference_number = eid` (UNVERIFIED filter; a miss is no proof).
    pub async fn wf13_find(&self, eid: &str) -> Result<Option<Bill>, ProviderError> {
        let v = self.get_json("bills", &[("reference_number", eid)]).await?;
        let hits: Vec<&Value> = v["bills"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["reference_number"].as_str() == Some(eid))
            .collect();
        match hits.as_slice() {
            [] => Ok(None),
            [one] => match num::id(&one["bill_id"]) {
                Some(id) => self.wf13_read(&id).await.map(Some),
                None => Err(errors::unreadable("bill id")),
            },
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} bills share reference {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here (a 401 before Zoho handled it is resent once).
    pub async fn wf13_create(&self, b: &NewBill) -> CreateOutcome {
        let url = self.url("bills", &[]);
        let body = payload(b).to_string();
        let mut retried = false;
        loop {
            let token = match self.token().await {
                Ok(t) => t,
                Err(e) => return CreateOutcome::Rejected(e),
            };
            let req = self
                .outbound
                .request(reqwest::Method::POST, &url)
                .timeout(self.timeout)
                .header(
                    "Authorization",
                    format!("Zoho-oauthtoken {}", token.expose()),
                )
                .header("Content-Type", "application/json")
                .body(body.clone());
            let res = match self.outbound.execute(req).await {
                Ok(r) => r,
                Err(Failure::Http(e)) if e.is_connect() => {
                    return CreateOutcome::Rejected(errors::transport(Failure::Http(e)));
                }
                Err(Failure::Refused(e)) => {
                    return CreateOutcome::Rejected(errors::transport(Failure::Refused(e)));
                }
                Err(f) => {
                    let mut e = errors::transport(f);
                    e.class = ErrorClass::Ambiguous;
                    return CreateOutcome::Ambiguous(e);
                }
            };
            let status = res.status().as_u16();
            let reply: Value = match res.bytes().await {
                Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
                Err(_) => Value::Null,
            };
            if status == 401 && !retried {
                self.forget_token();
                retried = true;
                continue;
            }
            return match status {
                200 | 201 if reply["code"].as_i64() == Some(0) => {
                    match num::id(&reply["bill"]["bill_id"]) {
                        Some(id) => CreateOutcome::Created { id, location: None },
                        None => CreateOutcome::Ambiguous(errors::err(
                            ErrorClass::Ambiguous,
                            "Zoho answered without a readable bill id.",
                            None,
                            Some(status),
                        )),
                    }
                }
                400..=499 => CreateOutcome::Rejected(errors::from_reply(status, &reply)),
                s => {
                    let mut e = errors::from_reply(s, &reply);
                    e.class = ErrorClass::Ambiguous;
                    CreateOutcome::Ambiguous(e)
                }
            };
        }
    }

    /// GET the bill.
    pub async fn wf13_read(&self, id: &str) -> Result<Bill, ProviderError> {
        let v = self.get_json(&format!("bills/{id}"), &[]).await?;
        bill(&v["bill"]).ok_or_else(|| errors::unreadable("bill"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_bill_with_reference_and_read_back() {
        let b = NewBill {
            correlation_id: "vz-99".into(),
            scope: "org".into(),
            vendor: "4600".into(),
            currency: "KES".into(),
            source_label: "INV-1".into(),
            lines: vec![],
        };
        let v = payload(&b);
        assert_eq!(v["reference_number"], "vz-99");
        assert_eq!(v["status"], "draft");
        let r = bill(&json!({"bill_id": "77", "status": "draft", "sub_total": 300.5})).unwrap();
        assert!(r.draft);
        assert_eq!(r.untaxed.as_deref(), Some("300.5"));
    }
}
