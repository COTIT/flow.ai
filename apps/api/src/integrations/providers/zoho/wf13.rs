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
        let hits = self
            .ids_where("bills", "reference_number", eid, "bill_id")
            .await?;
        match hits.as_slice() {
            [] => Ok(None),
            [one] => self.wf13_read(one).await.map(Some),
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} bills share reference {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// Ids (`id_field`) of `module` rows whose `field` equals `eid`, filtered by Zoho and checked
    /// again here (WF-13, WF-16).
    pub(crate) async fn ids_where(
        &self,
        module: &str,
        field: &str,
        eid: &str,
        id_field: &str,
    ) -> Result<Vec<String>, ProviderError> {
        let v = self.get_json(module, &[(field, eid)]).await?;
        v[module]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b[field].as_str() == Some(eid))
            .map(|b| num::id(&b[id_field]).ok_or_else(|| errors::unreadable(id_field)))
            .collect()
    }

    /// One POST, never retried here.
    pub async fn wf13_create(&self, b: &NewBill) -> CreateOutcome {
        self.post_once("bills", &[], &payload(b), "bill", "bill_id")
            .await
    }

    /// One POST of `body` to `module` (WF-13, WF-16), never retried here (a 401 before Zoho
    /// handled it is resent once). The new id is `reply[node][id_field]`.
    pub(crate) async fn post_once(
        &self,
        module: &str,
        query: &[(&str, &str)],
        body: &Value,
        node: &str,
        id_field: &str,
    ) -> CreateOutcome {
        let url = self.url(module, query);
        let body = body.to_string();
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
                    match num::id(&reply[node][id_field]) {
                        Some(id) => CreateOutcome::Created { id, location: None },
                        None => CreateOutcome::Ambiguous(errors::err(
                            ErrorClass::Ambiguous,
                            format!("Zoho answered without a readable {node} id."),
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
