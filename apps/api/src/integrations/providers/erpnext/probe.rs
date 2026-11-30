//! ERPNext connection probe (contracts §13.3): logged user and Company with `default_currency`,
//! then one-row reads of the PO, receipt and invoice lists for the company. System Settings is
//! not read: purchase/stock/accounts/sales roles may not (E-L1). A probe never writes.

use serde_json::json;

use super::{Client, errors};
use crate::integrations::capability::{
    CapabilityCheck, ConnectionProbe, ERPNEXT_CAPABILITIES, PURCHASE_MATCH_READ, ProviderError,
    SITE_READ,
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
    /// Logged user and company currency; returns the site note.
    async fn site(&self) -> Result<Option<String>, ProviderError> {
        self.method("frappe.auth.get_logged_user", &[])
            .await?
            .as_str()
            .filter(|u| !u.is_empty() && *u != "Guest")
            .ok_or_else(|| errors::unreadable("logged user"))?;
        let company = self.get_doc("Company", self.company()).await?;
        let currency = company["default_currency"]
            .as_str()
            .ok_or_else(|| errors::unreadable("company default_currency"))?
            .to_owned();
        Ok(Some(format!("ERPNext company currency: {currency}")))
    }

    async fn purchase_lists(&self) -> Result<Option<String>, ProviderError> {
        let filters = json!([["company", "=", self.company()]]);
        for doctype in ["Purchase Order", "Purchase Receipt", "Purchase Invoice"] {
            self.list(doctype, &json!(["name"]), &filters, "modified desc", 0, 1)
                .await?;
        }
        Ok(None)
    }
}

impl ConnectionProbe for Client {
    async fn test(&self) -> Vec<CapabilityCheck> {
        let site = self.site().await;
        let lists = match &site {
            Err(e) if e.class == crate::integrations::capability::ErrorClass::Auth => {
                Err(e.clone())
            }
            _ => self.purchase_lists().await,
        };
        ERPNEXT_CAPABILITIES
            .iter()
            .map(|key| match *key {
                SITE_READ => check(key, &site),
                PURCHASE_MATCH_READ => check(key, &lists),
                _ => check(key, &Err(errors::unreadable("unknown capability"))),
            })
            .collect()
    }
}
