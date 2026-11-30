//! CONTROL connection probe (contracts §15.3): one-row reads of warehouses (token + workspace
//! membership), stock rows and orders. A failed token fails every key without more calls.
//! A probe never writes.

use super::{Client, errors};
use crate::integrations::capability::{
    AUTH_TOKEN, CONTROL_CAPABILITIES, CapabilityCheck, ConnectionProbe, ProviderError,
    SALES_ORDER_LIST, STOCK_ON_HAND_READ,
};

fn check(key: &str, result: &Result<(), ProviderError>) -> CapabilityCheck {
    CapabilityCheck {
        key: key.to_owned(),
        ok: result.is_ok(),
        error_class: result.as_ref().err().map(|e| e.class),
        detail: result.as_ref().err().map(|e| e.detail.clone()),
    }
}

impl Client {
    async fn read(&self, path: &str, query: &[(&str, &str)]) -> Result<(), ProviderError> {
        let body = self.get_json(path, query).await?;
        body["data"]
            .is_array()
            .then_some(())
            .ok_or_else(|| errors::unreadable("data"))
    }
}

impl ConnectionProbe for Client {
    async fn test(&self) -> Vec<CapabilityCheck> {
        let auth = self.read("warehouses", &[("page_size", "1")]).await;
        let (stock, orders) = match &auth {
            Ok(()) => (
                self.read("products/stocks", &[("page_size", "1")]).await,
                self.read("orders", &[("limit", "1")]).await,
            ),
            Err(e) => (Err(e.clone()), Err(e.clone())),
        };
        CONTROL_CAPABILITIES
            .iter()
            .map(|key| match *key {
                AUTH_TOKEN => check(key, &auth),
                STOCK_ON_HAND_READ => check(key, &stock),
                SALES_ORDER_LIST => check(key, &orders),
                _ => check(key, &Err(errors::unreadable("unknown capability"))),
            })
            .collect()
    }
}
