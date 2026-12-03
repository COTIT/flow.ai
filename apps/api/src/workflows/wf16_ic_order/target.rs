//! WF-16 seller ERPs that may hold the draft sales order (contracts §16.10): NetSuite, ERPNext,
//! Zoho Inventory, Odoo. Sayla Office (orders port not built) is hand-off only. Provider calls live
//! in `providers/<p>/wf16.rs`; every shape is doc-copied and UNVERIFIED until W2-L11. The
//! correlation id is the idempotency handle on every target.

use crate::integrations::{
    capability::{CreateOutcome, ProviderError},
    providers::{erpnext, netsuite, odoo, zoho},
};

/// A target client.
pub enum Target {
    NetSuite(netsuite::Client),
    ErpNext(erpnext::Client),
    Zoho(zoho::Client),
    Odoo(odoo::Client),
}

/// One sales order line, ids already mapped to the seller; numbers as exact decimal text. The
/// price is the buyer's PO price (D-W15).
#[derive(Debug, Clone)]
pub struct OrderLine {
    pub item: String,
    pub uom: Option<String>,
    pub qty: String,
    pub price_unit: String,
}

/// The draft sales order to create.
#[derive(Debug, Clone)]
pub struct NewOrder {
    pub correlation_id: String,
    /// Entity scope in the seller (subsidiary id / company name / company id / organization id).
    pub scope: String,
    /// The buyer entity as a customer in the seller's books (counterparty `partner_ext_id`).
    pub customer: String,
    pub currency: String,
    /// Buyer PO number, kept as the customer's reference.
    pub source_label: String,
    pub lines: Vec<OrderLine>,
}

/// A sales order as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: String,
    /// Still a draft a person can change and confirm (D-W12).
    pub draft: bool,
    /// Untaxed total as read (exact text); SQL compares it with the proposal amount.
    pub untaxed: Option<String>,
}

impl Target {
    /// Record type in `target_ref`, links and expectations.
    pub fn record(&self) -> &'static str {
        match self {
            Self::NetSuite(_) => "salesOrder",
            Self::ErpNext(_) => "Sales Order",
            Self::Zoho(_) => "salesorder",
            Self::Odoo(_) => "sale.order",
        }
    }

    /// Provider key in `target_ref`.
    pub fn provider(&self) -> &'static str {
        match self {
            Self::NetSuite(_) => "netsuite",
            Self::ErpNext(_) => "erpnext",
            Self::Zoho(_) => "zoho_inventory",
            Self::Odoo(_) => "odoo",
        }
    }

    /// The order carrying `correlation_id`; None is never proof of absence.
    pub async fn find(&self, correlation_id: &str) -> Result<Option<Order>, ProviderError> {
        match self {
            Self::NetSuite(c) => c.wf16_find(correlation_id).await,
            Self::ErpNext(c) => c.wf16_find(correlation_id).await,
            Self::Zoho(c) => c.wf16_find(correlation_id).await,
            Self::Odoo(c) => c.wf16_find(correlation_id).await,
        }
    }

    /// One create, never retried here.
    pub async fn create(&self, order: &NewOrder) -> CreateOutcome {
        match self {
            Self::NetSuite(c) => c.wf16_create(order).await,
            Self::ErpNext(c) => c.wf16_create(order).await,
            Self::Zoho(c) => c.wf16_create(order).await,
            Self::Odoo(c) => c.wf16_create(order).await,
        }
    }

    /// Read order `id` back.
    pub async fn read(&self, id: &str) -> Result<Order, ProviderError> {
        match self {
            Self::NetSuite(c) => c.wf16_read(id).await,
            Self::ErpNext(c) => c.wf16_read(id).await,
            Self::Zoho(c) => c.wf16_read(id).await,
            Self::Odoo(c) => c.wf16_read(id).await,
        }
    }
}
