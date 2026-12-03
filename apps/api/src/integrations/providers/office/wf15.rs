//! WF-15 with Sayla Office (contracts §15, §16.10): an item is a product whose `reference` is the
//! item code. Find and read go through the products port; the create runs in the execution's own
//! transaction (`wf15_item_onboard::execute`), so an Office create is never ambiguous.

use uuid::Uuid;

use super::{Client, provider_error};
use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    modules::products::port::{self as products, ItemView},
    workflows::wf15_item_onboard::erp::{Item, ambiguous_code},
};

fn item(v: ItemView, code: &str) -> Item {
    Item {
        id: v.id.to_string(),
        code: v.code.unwrap_or_else(|| code.to_owned()),
        uom: v.unit,
    }
}

impl Client {
    pub async fn wf15_find(&self, code: &str) -> Result<Option<Item>, ProviderError> {
        let mut conn = self
            .db
            .acquire()
            .await
            .map_err(|e| provider_error(e.into()))?;
        let rows = products::find_by_code(&mut conn, self.ws, code)
            .await
            .map_err(provider_error)?;
        match <[ItemView; 1]>::try_from(rows) {
            Ok([one]) => Ok(Some(item(one, code))),
            Err(rows) if rows.is_empty() => Ok(None),
            Err(_) => Err(ambiguous_code("Sayla Office", code)),
        }
    }

    pub async fn wf15_read(&self, id: &str) -> Result<Item, ProviderError> {
        let id: Uuid = id.parse().map_err(|_| ProviderError {
            class: ErrorClass::Validation,
            detail: "A Sayla Office product id is a UUID.".into(),
            code: None,
            http_status: None,
        })?;
        let mut conn = self
            .db
            .acquire()
            .await
            .map_err(|e| provider_error(e.into()))?;
        let v = products::get(&mut conn, self.ws, id)
            .await
            .map_err(provider_error)?;
        let code = v.code.clone().unwrap_or_default();
        Ok(item(v, &code))
    }
}
