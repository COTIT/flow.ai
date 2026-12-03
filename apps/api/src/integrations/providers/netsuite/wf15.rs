//! WF-15 NetSuite item calls (facts R5 G7 PARTIAL, N2; UNVERIFIED until W2-L10): find
//! `inventoryItem` by `externalId` (= correlation id) then by `itemId` (the item code), one
//! `POST /inventoryItem` with `externalId`, `itemId`, `displayName`, the entity's subsidiary and
//! optional `unitsType` / `taxSchedule`, GET back. No price (D-W14).

use serde_json::{Value, json};

use super::{Client, RECORD_PATH, errors};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::wf15_item_onboard::erp::{Item, NewItem, ambiguous_code},
};

const PATH: &str = "/inventoryItem";

/// Internal id from `Location: …/record/v1/inventoryItem/<digits>`.
fn created_id(location: &str) -> Option<String> {
    let id = location.split_once("/record/v1/inventoryItem/")?.1;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_owned())
}

fn bad(what: &str) -> ProviderError {
    errors::err(
        ErrorClass::Validation,
        format!("{what} may only hold letters, digits, spaces, _ . / and -."),
        None,
        None,
    )
}

/// Values put inside a `q=… IS "…"` filter: no quote, no backslash, no control character.
fn safe(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 250
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || " _-./".contains(c))
}

fn item(id: &str, v: &Value) -> Result<Item, ProviderError> {
    Ok(Item {
        id: id.to_owned(),
        code: v["itemId"]
            .as_str()
            .ok_or_else(|| {
                errors::err(
                    ErrorClass::Unknown,
                    "NetSuite item has no itemId.",
                    None,
                    Some(200),
                )
            })?
            .to_owned(),
        uom: v["unitsType"]["id"].as_str().map(str::to_owned),
    })
}

/// POST body.
pub fn payload(i: &NewItem) -> Value {
    let mut body = json!({
        "externalId": i.correlation_id,
        "itemId": i.code,
        "displayName": i.name,
        "subsidiary": {"items": [{"id": i.scope}]},
    });
    if let Some(u) = &i.uom {
        body["unitsType"] = json!({"id": u});
    }
    if let Some(t) = &i.tax {
        body["taxSchedule"] = json!({"id": t});
    }
    body
}

impl Client {
    async fn wf15_query(&self, field: &str, value: &str) -> Result<Vec<String>, ProviderError> {
        // `safe` values hold no quote or `%`; only spaces need escaping.
        let q = format!("{field} IS \"{value}\"")
            .replace(' ', "%20")
            .replace('"', "%22");
        let path = format!("{RECORD_PATH}{PATH}?q={q}");
        let found = match self.get_json(&path).await {
            Ok(v) => v,
            Err(e) if e.class == ErrorClass::NotFound => return Ok(vec![]),
            Err(e) => return Err(e),
        };
        Ok(found["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|r| match &r["id"] {
                Value::String(s) if !s.is_empty() => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect())
    }

    /// By `externalId` first (our own create, N2), then by item code.
    pub async fn wf15_find(
        &self,
        code: &str,
        correlation: Option<&str>,
    ) -> Result<Option<Item>, ProviderError> {
        if !safe(code) {
            return Err(bad("The item code"));
        }
        let mut hits = match correlation {
            Some(eid) if safe(eid) => self.wf15_query("externalId", eid).await?,
            _ => vec![],
        };
        if hits.is_empty() {
            hits = self.wf15_query("itemId", code).await?;
        }
        match hits.as_slice() {
            [] => Ok(None),
            [one] => self.wf15_read(one).await.map(Some),
            _ => Err(ambiguous_code("NetSuite", code)),
        }
    }

    /// One POST, never retried here. 204 + Location = created; 4xx = not created; else may be.
    pub async fn wf15_create(&self, i: &NewItem) -> CreateOutcome {
        if !safe(&i.code) {
            return CreateOutcome::Rejected(bad("The item code"));
        }
        let token = match self.token().await {
            Ok(t) => t,
            Err(e) => return CreateOutcome::Rejected(errors::for_read(e)),
        };
        let req = self
            .rest(
                reqwest::Method::POST,
                &format!("{RECORD_PATH}{PATH}"),
                &token,
            )
            .header("Content-Type", "application/json")
            .header("X-NetSuite-PropertyNameValidation", "error")
            .body(payload(i).to_string());
        let reply = match self.send(req).await {
            Ok(r) => r,
            Err(e) if e.class == ErrorClass::Ambiguous => return CreateOutcome::Ambiguous(e),
            Err(e) => return CreateOutcome::Rejected(e),
        };
        match reply.status {
            204 => match reply
                .headers
                .get("location")
                .and_then(|h| h.to_str().ok())
                .and_then(created_id)
            {
                Some(id) => CreateOutcome::Created { id, location: None },
                None => CreateOutcome::Ambiguous(errors::err(
                    ErrorClass::Ambiguous,
                    "NetSuite answered 204 without a readable item Location.",
                    None,
                    Some(204),
                )),
            },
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

    /// GET one item by internal id.
    pub async fn wf15_read(&self, id: &str) -> Result<Item, ProviderError> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(errors::err(
                ErrorClass::Validation,
                "A NetSuite internal id is digits only.",
                None,
                None,
            ));
        }
        let v = self.get_json(&format!("{RECORD_PATH}{PATH}/{id}")).await?;
        item(id, &v)
    }
}
