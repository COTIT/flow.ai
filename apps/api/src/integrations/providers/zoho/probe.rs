//! Zoho connection probe (contracts §12.3): refresh grant, `GET /organizations` (our org listed
//! with currency and price precision; plan name noted), then one-row reads of the PO, bill and
//! receive lists, then the item list (WF-04 stock, §12.10). A probe never writes.

use super::{Client, errors};
use crate::integrations::capability::{
    AUTH_TOKEN, CapabilityCheck, ConnectionProbe, ErrorClass, ORGANIZATION_READ,
    PURCHASE_MATCH_READ, ProviderError, STOCK_ON_HAND_READ, ZOHO_CAPABILITIES,
};

fn check(key: &str, result: &Result<Option<String>, ProviderError>) -> CapabilityCheck {
    CapabilityCheck {
        key: key.to_owned(),
        ok: result.is_ok(),
        error_class: result.as_ref().err().map(|e| e.class),
        detail: match result {
            Ok(note) => note.clone(),
            Err(e) => Some(e.detail.clone()),
        },
    }
}

impl Client {
    /// Our org in the list, with `currency_code` and `price_precision`; returns the plan note.
    async fn organization(&self) -> Result<Option<String>, ProviderError> {
        let body = self.get_json("/organizations", &[]).await?;
        let orgs = body["organizations"]
            .as_array()
            .ok_or_else(|| errors::unreadable("organizations"))?;
        let org = orgs
            .iter()
            .find(|o| {
                super::num::id(&o["organization_id"]).as_deref() == Some(&self.organization_id)
            })
            .ok_or_else(|| {
                errors::err(
                    ErrorClass::NotFound,
                    "This Zoho login has no organization with that ID.",
                    None,
                    None,
                )
            })?;
        if org["currency_code"].as_str().is_none() || !org["price_precision"].is_number() {
            return Err(errors::unreadable(
                "organization currency or price precision",
            ));
        }
        Ok(org["plan_name"].as_str().map(|p| format!("Zoho plan: {p}")))
    }

    async fn purchase_lists(&self) -> Result<Option<String>, ProviderError> {
        for path in ["/purchaseorders", "/bills", "/purchasereceives"] {
            self.get_json(path, &[("per_page", "1")]).await?;
        }
        Ok(None)
    }

    async fn items(&self) -> Result<Option<String>, ProviderError> {
        self.get_json("/items", &[("per_page", "1")]).await?;
        Ok(None)
    }
}

impl ConnectionProbe for Client {
    async fn test(&self) -> Vec<CapabilityCheck> {
        let token = self.token().await.map(|_| None);
        let (org, lists, items) = match &token {
            Ok(_) => (
                self.organization().await,
                self.purchase_lists().await,
                self.items().await,
            ),
            Err(e) => (Err(e.clone()), Err(e.clone()), Err(e.clone())),
        };
        ZOHO_CAPABILITIES
            .iter()
            .map(|key| match *key {
                AUTH_TOKEN => check(key, &token),
                ORGANIZATION_READ => check(key, &org),
                PURCHASE_MATCH_READ => check(key, &lists),
                STOCK_ON_HAND_READ => check(key, &items),
                _ => check(key, &Err(errors::unreadable("unknown capability"))),
            })
            .collect()
    }
}
