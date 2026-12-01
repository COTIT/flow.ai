//! Shared provider-neutral types and traits (contracts §4.2, §4.3). Traits are static dispatch
//! only: callers hold `providers::SourceClient` / `SinkClient`, never a trait object.

// Neutral shapes for C3/C4; unused until those land.
#![allow(dead_code)]

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Failure class of any provider call (PLAN §3, §6d).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    Transient,
    Ambiguous,
    Auth,
    Permission,
    NotFound,
    Validation,
    Conflict,
    Unknown,
}

/// Provider error: class + readable, secret-free detail + provider code (per R1).
#[derive(Debug, Clone, thiserror::Error)]
#[error("{class:?}: {detail}")]
pub struct ProviderError {
    pub class: ErrorClass,
    pub detail: String,
    pub code: Option<String>,
    pub http_status: Option<u16>,
}

/// Static capability keys. No dynamic registry.
pub type CapabilityKey = &'static str;
pub const PURCHASE_REQUEST_LIST: CapabilityKey = "purchase_request.list";
pub const PURCHASE_REQUEST_READ: CapabilityKey = "purchase_request.read";
/// R3-§2 / O5.
pub const SOURCE_CONTROLS_READ: CapabilityKey = "source_controls.read";
pub const PURCHASE_ORDER_FIND: CapabilityKey = "purchase_order.find_by_external_id";
pub const PURCHASE_ORDER_CREATE: CapabilityKey = "purchase_order.create";
pub const PURCHASE_ORDER_READ: CapabilityKey = "purchase_order.read";
/// WF-05 (§11.4): NetSuite invoice collection, Odoo deliveries, NetSuite SO by externalId. Not
/// probed yet: a failed key would degrade WF-01-only connections; a report run says what failed.
pub const INVOICE_LIST: CapabilityKey = "invoice.list";
pub const DELIVERY_LIST: CapabilityKey = "delivery.list";
pub const SALES_ORDER_FIND: CapabilityKey = "sales_order.find_by_external_id";
/// WF-02 (§11.4): Odoo PO, receipt and bill reads. Not probed, same reason as WF-05's keys.
pub const PURCHASE_MATCH_READ: CapabilityKey = "purchase_match.read";
/// WF-04 (§11.4): on-hand stock (Odoo quants, NetSuite item locations) and Odoo done move lines.
/// Not probed, same reason as WF-05's keys.
pub const STOCK_ON_HAND_READ: CapabilityKey = "stock_on_hand.read";
pub const STOCK_MOVEMENT_READ: CapabilityKey = "stock_movement.read";
/// WF-06 (§11.4): Odoo orderpoints, vendor prices, `action_replenish` write. Not probed, same
/// reason as WF-05's keys; the write bot needs `stock.group_stock_manager` (L12 observed).
pub const ORDERPOINT_LIST: CapabilityKey = "orderpoint.list";
pub const SUPPLIER_PRICE_READ: CapabilityKey = "supplier_price.read";
pub const REPLENISH_REQUEST: CapabilityKey = "replenish.request";
/// WF-07 (§11.4): SO trigger (Odoo `sale.order`, NetSuite `salesOrder`), fulfilment read, NetSuite
/// SO → invoice transform. Not probed, same reason as WF-05's keys.
pub const SALES_ORDER_LIST_CHANGED: CapabilityKey = "sales_order.list_changed";
pub const FULFILLMENT_READ: CapabilityKey = "fulfillment.read";
pub const INVOICE_FROM_SALES_ORDER: CapabilityKey = "invoice.create_from_sales_order";
/// NetSuite M2M token; Zoho refresh grant.
pub const AUTH_TOKEN: CapabilityKey = "auth.token";
/// Zoho org listed for the token, with currency and price precision (contracts §12.3).
pub const ORGANIZATION_READ: CapabilityKey = "organization.read";
/// ERPNext logged user, Company and System Settings readable (contracts §13.3).
pub const SITE_READ: CapabilityKey = "site.read";
pub const ODOO_CAPABILITIES: &[CapabilityKey] = &[
    PURCHASE_REQUEST_LIST,
    PURCHASE_REQUEST_READ,
    SOURCE_CONTROLS_READ,
];
pub const NETSUITE_CAPABILITIES: &[CapabilityKey] = &[
    AUTH_TOKEN,
    PURCHASE_ORDER_FIND,
    PURCHASE_ORDER_CREATE,
    PURCHASE_ORDER_READ,
];
pub const ZOHO_CAPABILITIES: &[CapabilityKey] = &[
    AUTH_TOKEN,
    ORGANIZATION_READ,
    PURCHASE_MATCH_READ,
    STOCK_ON_HAND_READ,
];
pub const ERPNEXT_CAPABILITIES: &[CapabilityKey] = &[
    SITE_READ,
    PURCHASE_MATCH_READ,
    PURCHASE_REQUEST_LIST,
    PURCHASE_REQUEST_READ,
    SOURCE_CONTROLS_READ,
];
/// Sayla Office, in-process (contracts §15.3).
pub const OFFICE_CAPABILITIES: &[CapabilityKey] = &[
    PURCHASE_REQUEST_LIST,
    PURCHASE_ORDER_FIND,
    PURCHASE_ORDER_CREATE,
];

/// One probed capability.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CapabilityCheck {
    pub key: String,
    pub ok: bool,
    #[schema(required = true)]
    pub error_class: Option<ErrorClass>,
    #[schema(required = true)]
    pub detail: Option<String>,
}

/// Exact money: integer minor units of `currency_ref`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    pub minor: i64,
    pub currency_ref: String,
}

/// A changed source record.
pub struct SourceRef {
    pub id: String,
    pub changed_at: chrono::DateTime<chrono::Utc>,
}

/// Poll position: change time, then id. The id is opaque text (D-N7): Odoo's decimal integers,
/// Office's uuids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub ts: chrono::DateTime<chrono::Utc>,
    pub id: String,
}

impl Cursor {
    /// Sort key: decimal ids order by (length, text) like numbers; uuidv7 text has one length.
    pub fn key(&self) -> (chrono::DateTime<chrono::Utc>, usize, &str) {
        (self.ts, self.id.len(), &self.id)
    }
}

/// One page of a cursor walk.
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<Cursor>,
}

/// Neutral purchase request (WF-01 source). Decimals are exact.
pub struct PurchaseRequest {
    pub id: String,
    pub state: SourceState,
    pub company_id: String,
    pub vendor_id: String,
    pub currency_id: String,
    pub currency_ref: String,
    pub currency_decimals: u8,
    pub buyer_id: Option<String>,
    pub location_id: Option<String>,
    pub date_order: Option<String>,
    pub lines: Vec<RequestLine>,
    pub amount_untaxed: Decimal,
    pub amount_tax: Decimal,
    pub amount_total: Decimal,
    /// `"vendor:<id>"` → display name, when the source gives one.
    pub labels: std::collections::BTreeMap<String, String>,
}

/// Source document state.
pub enum SourceState {
    Draft,
    Sent,
    ToApprove,
    Confirmed,
    Cancelled,
    Other(String),
}

/// One purchase request line.
pub struct RequestLine {
    pub id: String,
    pub product_id: String,
    pub uom_id: String,
    pub quantity: Decimal,
    pub price_unit: Decimal,
    pub subtotal: Decimal,
    pub tax_ids: Vec<String>,
    pub date_planned: Option<String>,
    /// Odoo `is_downpayment`: such a line may have no product or uom (then `""`); WF-01 blocks it.
    pub downpayment: bool,
}

/// Source approval settings per company (R3-§2).
pub struct SourceControls {
    pub company_id: String,
    pub two_step: bool,
    pub threshold_zero: bool,
}

/// What Flow sends (values from the snapshot, ids already mapped).
pub struct NewPo {
    pub external_id: String,
    pub vendor_id: String,
    pub subsidiary_id: String,
    pub currency_id: String,
    pub location_id: Option<String>,
    pub lines: Vec<NewPoLine>,
}

/// One order line to send.
pub struct NewPoLine {
    pub item_id: String,
    pub unit_id: Option<String>,
    pub quantity: Decimal,
    pub rate: Decimal,
    /// Required-by date `YYYY-MM-DD` (source `date_planned`); ERPNext needs it (EW6).
    pub date: Option<String>,
}

/// What the target reports (read-back for verify).
pub struct TargetPo {
    pub id: String,
    pub external_id: Option<String>,
    pub vendor_id: String,
    pub subsidiary_id: String,
    pub currency_id: String,
    pub lines: Vec<NewPoLine>,
    pub untaxed: Option<Decimal>,
    pub tax: Option<Decimal>,
}

/// Result of one create call.
pub enum CreateOutcome {
    Created {
        id: String,
        location: Option<String>,
    },
    Ambiguous(ProviderError),
    Rejected(ProviderError),
    Conflict(ProviderError),
}

// Static dispatch only (K20): no Send bound needed on the returned futures yet.
#[allow(async_fn_in_trait)]
/// Reads purchase requests from a source system.
pub trait PurchaseRequestSource {
    async fn list_changed(
        &self,
        company_ids: &[String],
        cursor: &Cursor,
        limit: u32,
    ) -> Result<Page<SourceRef>, ProviderError>;
    /// Full scan.
    async fn list_eligible_ids(
        &self,
        company_id: &str,
        after_id: &str,
        limit: u32,
    ) -> Result<Vec<String>, ProviderError>;
    /// Absent ids are returned in `.1` (gone).
    async fn read(
        &self,
        ids: &[String],
    ) -> Result<(Vec<PurchaseRequest>, Vec<String>), ProviderError>;
    async fn read_controls(
        &self,
        company_ids: &[String],
    ) -> Result<Vec<SourceControls>, ProviderError>;
}

#[allow(async_fn_in_trait)]
/// Writes purchase orders to a target system.
pub trait PurchaseOrderSink {
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError>;
    async fn create(&self, po: &NewPo) -> CreateOutcome;
    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError>;
}

#[allow(async_fn_in_trait)]
/// Checks every capability of one connection.
pub trait ConnectionProbe {
    async fn test(&self) -> Vec<CapabilityCheck>;
}

/// Capability keys a provider must pass.
pub fn keys_of(provider: &str) -> &'static [CapabilityKey] {
    match provider {
        "odoo" => ODOO_CAPABILITIES,
        "zoho_inventory" => ZOHO_CAPABILITIES,
        "erpnext" => ERPNEXT_CAPABILITIES,
        "office" => OFFICE_CAPABILITIES,
        _ => NETSUITE_CAPABILITIES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoho_keys_of_returns_zoho_keys_not_netsuite() {
        assert_eq!(
            keys_of("zoho_inventory"),
            [
                "auth.token",
                "organization.read",
                "purchase_match.read",
                "stock_on_hand.read"
            ]
        );
        assert_eq!(keys_of("netsuite"), NETSUITE_CAPABILITIES);
        assert_eq!(keys_of("odoo"), ODOO_CAPABILITIES);
    }

    #[test]
    fn erpnext_keys_of_returns_erpnext_keys_not_netsuite() {
        assert_eq!(keys_of("erpnext"), ERPNEXT_CAPABILITIES);
    }
}
