//! Record transform (ops pack §0 "Transforms", R2-N7): `POST /<type>/<id>/!transform/<target>`,
//! 204 with the new record's Location, body sets fields of the new record. One POST, never
//! retried here. UNVERIFIED until L14: that `externalId` in the body is stored on the new record.

use serde_json::Value;

use super::{Client, RECORD_PATH, errors};
use crate::integrations::capability::{CreateOutcome, ErrorClass};

/// Internal id from `Location: …/record/v1/<target>/<digits>`.
pub fn created_id(location: &str, target: &str) -> Option<String> {
    let id = location.split_once(&format!("/record/v1/{target}/"))?.1;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_owned())
}

fn digits(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

impl Client {
    /// Transform record `from/id` into `target` with `body`. `Rejected` = not created;
    /// `Ambiguous` = may have been (5xx, 202 async, cut reply, 204 without a Location).
    pub async fn transform(
        &self,
        from: &str,
        id: &str,
        target: &str,
        body: &Value,
    ) -> CreateOutcome {
        if !digits(id) {
            return CreateOutcome::Rejected(errors::err(
                ErrorClass::Validation,
                "A NetSuite internal id is digits only.",
                None,
                None,
            ));
        }
        let token = match self.token().await {
            Ok(t) => t,
            Err(e) => return CreateOutcome::Rejected(errors::for_read(e)),
        };
        let req = self
            .rest(
                reqwest::Method::POST,
                &format!("{RECORD_PATH}/{from}/{id}/!transform/{target}"),
                &token,
            )
            .header("Content-Type", "application/json")
            .header("X-NetSuite-PropertyNameValidation", "error")
            .body(body.to_string());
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
                match location.as_deref().and_then(|l| created_id(l, target)) {
                    Some(id) => CreateOutcome::Created { id, location },
                    None => CreateOutcome::Ambiguous(errors::err(
                        ErrorClass::Ambiguous,
                        "NetSuite answered 204 without a readable Location.",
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

    /// GET a record by path (after `/record/v1`); for WF-07 reads.
    pub async fn record(
        &self,
        path: &str,
    ) -> Result<Value, crate::integrations::capability::ProviderError> {
        self.get_json(&format!("{RECORD_PATH}/{path}")).await
    }
}

#[cfg(test)]
mod tests {
    use super::created_id;

    #[test]
    fn location_id() {
        let l = "https://a.suitetalk.api.netsuite.com/services/rest/record/v1/invoice/812";
        assert_eq!(created_id(l, "invoice").as_deref(), Some("812"));
        assert_eq!(created_id(l, "salesOrder"), None);
        assert_eq!(created_id(".../record/v1/invoice/8x", "invoice"), None);
    }
}
