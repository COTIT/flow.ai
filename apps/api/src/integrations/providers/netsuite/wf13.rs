//! WF-13 standalone vendor bill (contracts §16.10, R2-N2, N2/N3): `POST /vendorBill` with
//! `externalId` = correlation id and approval status "Pending Approval" (D-W12: a person approves
//! and posts it in NetSuite); find by `q=externalId IS`; read back `approvalStatus` and the item
//! amounts. UNVERIFIED until W2-L6 (whether approval routing is on decides what "draft" means).

use serde_json::{Value, json};

use super::{Client, RECORD_PATH, errors};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::wf13_ic_bill::target::{Bill, NewBill, number},
};

/// `approvalStatus` id of "Pending Approval".
const PENDING_APPROVAL: &str = "1";

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn invalid(what: &str) -> ProviderError {
    errors::err(
        ErrorClass::Validation,
        format!("{what} must be a NetSuite internal id."),
        None,
        None,
    )
}

/// Create body.
pub fn payload(b: &NewBill) -> Result<Value, ProviderError> {
    if !digits(&b.vendor) || !digits(&b.scope) {
        return Err(invalid("Vendor and subsidiary"));
    }
    let mut items = vec![];
    for l in &b.lines {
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
        json!({"externalId": b.correlation_id, "entity": {"id": b.vendor},
              "subsidiary": {"id": b.scope}, "currency": {"refName": b.currency},
              "tranId": b.source_label, "approvalStatus": {"id": PENDING_APPROVAL},
              "item": {"items": items}}),
    )
}

/// Read-back body → bill; untaxed = `subtotal` as read.
pub fn bill(id: &str, v: &Value) -> Bill {
    Bill {
        id: id.to_owned(),
        draft: v["approvalStatus"]["id"].as_str() == Some(PENDING_APPROVAL),
        untaxed: match &v["subtotal"] {
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
    }
}

impl Client {
    /// The vendor bill with `externalId = eid` (PARTIAL N2: a miss is no proof of absence).
    pub async fn wf13_find(&self, eid: &str) -> Result<Option<Bill>, ProviderError> {
        if !eid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(invalid("External id"));
        }
        let path = format!("{RECORD_PATH}/vendorBill?q=externalId%20IS%20%22{eid}%22");
        let found = match self.get_json(&path).await {
            Ok(v) => v,
            Err(e) if e.class == ErrorClass::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let ids: Vec<&str> = found["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["id"].as_str())
            .collect();
        match ids.as_slice() {
            [] => Ok(None),
            [one] => self.wf13_read(one).await.map(Some),
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} vendor bills share external id {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One POST, never retried here.
    pub async fn wf13_create(&self, b: &NewBill) -> CreateOutcome {
        let body = match payload(b) {
            Ok(v) => v.to_string(),
            Err(e) => return CreateOutcome::Rejected(e),
        };
        let token = match self.token().await {
            Ok(t) => t,
            Err(e) => return CreateOutcome::Rejected(errors::for_read(e)),
        };
        let req = self
            .rest(
                reqwest::Method::POST,
                &format!("{RECORD_PATH}/vendorBill"),
                &token,
            )
            .header("Content-Type", "application/json")
            .header("X-NetSuite-PropertyNameValidation", "error")
            .body(body);
        let reply = match self.send(req).await {
            Ok(r) => r,
            Err(e) if e.class == ErrorClass::Ambiguous => return CreateOutcome::Ambiguous(e),
            Err(e) => return CreateOutcome::Rejected(e),
        };
        match reply.status {
            204 => {
                let location = reply
                    .headers
                    .get("location")
                    .and_then(|h| h.to_str().ok())
                    .map(str::to_owned);
                match location.as_deref().and_then(created_id_of) {
                    Some(id) => CreateOutcome::Created { id, location },
                    None => CreateOutcome::Ambiguous(errors::err(
                        ErrorClass::Ambiguous,
                        "NetSuite answered 204 without a readable vendor bill Location.",
                        None,
                        Some(204),
                    )),
                }
            }
            409 => CreateOutcome::Conflict(errors::from_status(409, &reply.body)),
            401 => {
                self.forget_token();
                CreateOutcome::Rejected(errors::from_status(401, &reply.body))
            }
            400..=499 => CreateOutcome::Rejected(errors::from_status(reply.status, &reply.body)),
            s => {
                let mut e = errors::from_status(s, &reply.body);
                e.class = ErrorClass::Ambiguous;
                CreateOutcome::Ambiguous(e)
            }
        }
    }

    /// GET the vendor bill.
    pub async fn wf13_read(&self, id: &str) -> Result<Bill, ProviderError> {
        if !digits(id) {
            return Err(invalid("A vendor bill id"));
        }
        let v = self
            .get_json(&format!("{RECORD_PATH}/vendorBill/{id}"))
            .await?;
        Ok(bill(id, &v))
    }
}

/// Id from a `…/vendorBill/<id>` Location.
fn created_id_of(location: &str) -> Option<String> {
    let (head, id) = location.rsplit_once('/')?;
    (head.ends_with("/vendorBill") && digits(id)).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::wf13_ic_bill::target::BillLine;

    fn new() -> NewBill {
        NewBill {
            correlation_id: "vz-ab12".into(),
            scope: "2".into(),
            vendor: "31".into(),
            currency: "KES".into(),
            source_label: "INV-41".into(),
            lines: vec![BillLine {
                item: "8".into(),
                uom: None,
                account: None,
                qty: "2".into(),
                price_unit: "80.25".into(),
            }],
        }
    }

    #[test]
    fn body_is_pending_approval_with_external_id() {
        let v = payload(&new()).unwrap();
        assert_eq!(v["externalId"], "vz-ab12");
        assert_eq!(v["approvalStatus"]["id"], "1");
        assert_eq!(v["item"]["items"][0]["rate"].to_string(), "80.25");
    }

    #[test]
    fn location_and_draft_read_back() {
        assert_eq!(
            created_id_of("https://x/services/rest/record/v1/vendorBill/88").as_deref(),
            Some("88")
        );
        assert_eq!(created_id_of("https://x/record/v1/purchaseOrder/88"), None);
        let b = bill(
            "88",
            &json!({"approvalStatus": {"id": "1"}, "subtotal": 160.5}),
        );
        assert!(b.draft);
        assert_eq!(b.untaxed.as_deref(), Some("160.5"));
    }
}
