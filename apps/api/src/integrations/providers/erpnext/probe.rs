//! ERPNext connection probe (contracts §13.3): logged user and Company with `default_currency`,
//! one-row reads of the PO, receipt and invoice lists for the company, then the WF-01 source
//! checks (one draft PO listed and read, PO workflow controls). System Settings is
//! not read: purchase/stock/accounts/sales roles may not (E-L1). A probe never writes.

use serde_json::json;

use super::{Client, errors};
use crate::integrations::capability::{
    CapabilityCheck, ConnectionProbe, ERPNEXT_CAPABILITIES, ErrorClass, PURCHASE_MATCH_READ,
    PURCHASE_REQUEST_LIST, PURCHASE_REQUEST_READ, ProviderError, PurchaseRequestSource, SITE_READ,
    SOURCE_CONTROLS_READ,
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

    /// One draft PO name (WF-01 request list), if any.
    async fn draft(&self) -> Result<Option<String>, ProviderError> {
        let rows = self
            .list(
                "Purchase Order",
                &json!(["name"]),
                &json!([["company", "=", self.company()], ["docstatus", "=", 0]]),
                "modified desc",
                0,
                1,
            )
            .await?;
        Ok(rows
            .first()
            .and_then(|r| r["name"].as_str())
            .map(str::to_owned))
    }
}

impl ConnectionProbe for Client {
    async fn test(&self) -> Vec<CapabilityCheck> {
        let site = self.site().await;
        // Refused key and secret: every check says so, without more calls.
        if let Err(e) = &site
            && e.class == ErrorClass::Auth
        {
            let e = Err(e.clone());
            return ERPNEXT_CAPABILITIES.iter().map(|k| check(k, &e)).collect();
        }
        let lists = self.purchase_lists().await;
        let draft = self.draft().await;
        let read = match &draft {
            Ok(Some(name)) => PurchaseRequestSource::read(self, std::slice::from_ref(name))
                .await
                .map(|_| None),
            Ok(None) => Ok(Some("No draft purchase order to read yet.".to_owned())),
            Err(e) => Err(e.clone()),
        };
        let controls = self
            .read_controls(&[self.company().to_owned()])
            .await
            .map(|c| {
                c.first()
                    .filter(|c| !(c.two_step && c.threshold_zero))
                    .map(|_| "No active Purchase Order workflow without conditions.".to_owned())
            });
        ERPNEXT_CAPABILITIES
            .iter()
            .map(|key| match *key {
                SITE_READ => check(key, &site),
                PURCHASE_MATCH_READ => check(key, &lists),
                PURCHASE_REQUEST_LIST => {
                    check(key, &draft.as_ref().map(|_| None).map_err(Clone::clone))
                }
                PURCHASE_REQUEST_READ => check(key, &read),
                SOURCE_CONTROLS_READ => check(key, &controls),
                _ => check(key, &Err(errors::unreadable("unknown capability"))),
            })
            .collect()
    }
}
