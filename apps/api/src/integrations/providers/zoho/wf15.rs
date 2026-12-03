//! WF-15 Zoho Inventory item calls (facts R5 G7, VERIFIED docs; duplicate-`sku` reply UNVERIFIED,
//! W2-L10): `GET /items?sku=` (exact filter), one `POST /items` with `name`, `sku` and optional
//! `unit` / `tax_id`, `GET /items/{id}` back. `sku` is unique per organization. No price (D-W14).

use serde_json::{Value, json};

use super::{Client, errors, num};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    outbound::Failure,
    workflows::wf15_item_onboard::erp::{Item, NewItem, ambiguous_code},
};

fn item(v: &Value) -> Result<Item, ProviderError> {
    Ok(Item {
        id: num::id(&v["item_id"]).ok_or_else(|| errors::unreadable("item_id"))?,
        code: v["sku"]
            .as_str()
            .ok_or_else(|| errors::unreadable("sku"))?
            .to_owned(),
        uom: v["unit"].as_str().map(str::to_owned),
    })
}

/// POST body.
pub fn payload(i: &NewItem) -> Value {
    let mut body = json!({"name": i.name, "sku": i.code});
    if let Some(u) = &i.uom {
        body["unit"] = json!(u);
    }
    if let Some(t) = &i.tax {
        body["tax_id"] = json!(t);
    }
    body
}

impl Client {
    pub async fn wf15_find(&self, code: &str) -> Result<Option<Item>, ProviderError> {
        let body = self.get_json("/items", &[("sku", code)]).await?;
        let rows: Vec<&Value> = body["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|r| r["sku"].as_str() == Some(code))
            .collect();
        match rows.as_slice() {
            [] => Ok(None),
            [one] => item(one).map(Some),
            _ => Err(ambiguous_code("Zoho Inventory", code)),
        }
    }

    /// One create; a 401 before Zoho handled it refreshes and resends once.
    pub async fn wf15_create(&self, i: &NewItem) -> CreateOutcome {
        let url = self.url("/items", &[]);
        let body = payload(i).to_string();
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
                // Never connected: nothing reached Zoho.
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
                    match num::id(&reply["item"]["item_id"]) {
                        Some(id) => CreateOutcome::Created { id, location: None },
                        None => CreateOutcome::Ambiguous(errors::err(
                            ErrorClass::Ambiguous,
                            "Zoho answered without a readable item id.",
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

    pub async fn wf15_read(&self, id: &str) -> Result<Item, ProviderError> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(errors::err(
                ErrorClass::Validation,
                "A Zoho item id is digits only.",
                None,
                None,
            ));
        }
        let v = self.get_json(&format!("/items/{id}"), &[]).await?;
        item(&v["item"])
    }
}
