//! WF-13 target ERPs that may hold the draft mirror bill (contracts §16.10): NetSuite, ERPNext,
//! Zoho Inventory. Odoo (W2-L5) and Sayla Office (payables port not built) are hand-off only.
//! Provider calls live in `providers/<p>/wf13.rs`; every shape is doc-copied and UNVERIFIED until
//! W2-L6..L8. The correlation id is the idempotency handle on every target.

use serde_json::Value;

use crate::integrations::{
    capability::{CreateOutcome, ProviderError},
    providers::{erpnext, netsuite, zoho},
};

/// A target client.
pub enum Target {
    NetSuite(netsuite::Client),
    ErpNext(erpnext::Client),
    Zoho(zoho::Client),
}

/// One bill line, ids already mapped to the target; numbers as exact decimal text.
#[derive(Debug, Clone)]
pub struct BillLine {
    pub item: String,
    pub uom: Option<String>,
    pub account: Option<String>,
    pub qty: String,
    pub price_unit: String,
}

/// The draft bill to create.
#[derive(Debug, Clone)]
pub struct NewBill {
    pub correlation_id: String,
    /// Entity scope in the target (subsidiary id / company name / organization id).
    pub scope: String,
    /// The source entity as a vendor in the target's books (counterparty `partner_ext_id`).
    pub vendor: String,
    pub currency: String,
    /// Source invoice number, kept as the vendor's bill number.
    pub source_label: String,
    pub lines: Vec<BillLine>,
}

/// A bill as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bill {
    pub id: String,
    /// Still a draft a person can change and post (D-W12).
    pub draft: bool,
    /// Untaxed total as read (exact text); SQL compares it with the proposal amount.
    pub untaxed: Option<String>,
}

/// Exact JSON number from decimal text (serde_json `arbitrary_precision`).
pub fn number(s: &str) -> Value {
    s.parse::<serde_json::Number>()
        .map_or_else(|_| Value::String(s.to_owned()), Value::Number)
}

impl Target {
    /// Record type in `target_ref` and expectations.
    pub fn record(&self) -> &'static str {
        match self {
            Self::NetSuite(_) => "vendorBill",
            Self::ErpNext(_) => "Purchase Invoice",
            Self::Zoho(_) => "bill",
        }
    }

    /// Provider key in `target_ref`.
    pub fn provider(&self) -> &'static str {
        match self {
            Self::NetSuite(_) => "netsuite",
            Self::ErpNext(_) => "erpnext",
            Self::Zoho(_) => "zoho_inventory",
        }
    }

    /// The bill carrying `correlation_id`; None is never proof of absence.
    pub async fn find(&self, correlation_id: &str) -> Result<Option<Bill>, ProviderError> {
        match self {
            Self::NetSuite(c) => c.wf13_find(correlation_id).await,
            Self::ErpNext(c) => c.wf13_find(correlation_id).await,
            Self::Zoho(c) => c.wf13_find(correlation_id).await,
        }
    }

    /// One create, never retried here.
    pub async fn create(&self, bill: &NewBill) -> CreateOutcome {
        match self {
            Self::NetSuite(c) => c.wf13_create(bill).await,
            Self::ErpNext(c) => c.wf13_create(bill).await,
            Self::Zoho(c) => c.wf13_create(bill).await,
        }
    }

    /// Read bill `id` back.
    pub async fn read(&self, id: &str) -> Result<Bill, ProviderError> {
        match self {
            Self::NetSuite(c) => c.wf13_read(id).await,
            Self::ErpNext(c) => c.wf13_read(id).await,
            Self::Zoho(c) => c.wf13_read(id).await,
        }
    }
}
