//! WF-15 ERPNext item calls (facts R5 G7, VERIFIED; find-existing W2-L10): `Item` is named by
//! `item_code`, so `GET /api/resource/Item/{code}` finds it and a second insert of the same code
//! is a duplicate (409 `DuplicateEntryError`), never a second item. Insert with `item_code`,
//! `item_name`, `item_group`, `stock_uom` (the three required fields). No price (D-W14).

use serde_json::{Value, json};

use super::{Client, errors, resource_path};
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    outbound::Failure,
    workflows::wf15_item_onboard::erp::{Item, NewItem},
};

const DOCTYPE: &str = "Item";

fn item(v: &Value) -> Result<Item, ProviderError> {
    let code = v["item_code"]
        .as_str()
        .or(v["name"].as_str())
        .ok_or_else(|| errors::unreadable("item_code"))?;
    Ok(Item {
        id: v["name"].as_str().unwrap_or(code).to_owned(),
        code: code.to_owned(),
        uom: v["stock_uom"].as_str().map(str::to_owned),
    })
}

/// Insert body.
pub fn payload(i: &NewItem) -> Value {
    let mut body = json!({"item_code": i.code, "item_name": i.name, "is_stock_item": 1});
    if let Some(g) = &i.category {
        body["item_group"] = json!(g);
    }
    if let Some(u) = &i.uom {
        body["stock_uom"] = json!(u);
    }
    body
}

impl Client {
    pub async fn wf15_find(&self, code: &str) -> Result<Option<Item>, ProviderError> {
        match self.get_doc(DOCTYPE, code).await {
            Ok(doc) => item(&doc).map(Some),
            Err(e) if e.class == ErrorClass::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// One insert. A transport failure after connecting may have committed (ambiguous).
    pub async fn wf15_create(&self, i: &NewItem) -> CreateOutcome {
        let body = Some(("application/json", payload(i).to_string()));
        let path = resource_path(DOCTYPE, None);
        let (status, bytes) = match self.raw(reqwest::Method::POST, &path, &[], body).await {
            Err(e) => return CreateOutcome::Rejected(e),
            Ok(Err(Failure::Http(e))) if e.is_connect() => {
                return CreateOutcome::Rejected(errors::transport(Failure::Http(e)));
            }
            Ok(Err(f @ Failure::Refused(_))) => {
                return CreateOutcome::Rejected(errors::transport(f));
            }
            Ok(Err(f)) => {
                let mut e = errors::transport(f);
                e.class = ErrorClass::Ambiguous;
                return CreateOutcome::Ambiguous(e);
            }
            Ok(Ok(r)) => r,
        };
        if (200..300).contains(&status) {
            let v: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            return match v["data"]["name"].as_str() {
                Some(name) => CreateOutcome::Created {
                    id: name.to_owned(),
                    location: None,
                },
                None => CreateOutcome::Ambiguous(errors::err(
                    ErrorClass::Ambiguous,
                    "ERPNext answered without a readable item name.",
                    None,
                    Some(status),
                )),
            };
        }
        let e = errors::from_reply(status, &bytes);
        match (status, e.class) {
            (_, ErrorClass::Conflict) => CreateOutcome::Conflict(e),
            (400..=499, _) => CreateOutcome::Rejected(e),
            _ => {
                let mut e = e;
                e.class = ErrorClass::Ambiguous;
                CreateOutcome::Ambiguous(e)
            }
        }
    }

    pub async fn wf15_read(&self, id: &str) -> Result<Item, ProviderError> {
        item(&self.get_doc(DOCTYPE, id).await?)
    }
}
