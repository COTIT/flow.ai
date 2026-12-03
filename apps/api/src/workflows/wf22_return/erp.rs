//! The two ERP documents of a WF-22 return: the return receipt (stock ERP) and the credit note
//! (selling ERP). Calls live in `providers/<p>/wf22.rs` (contracts §16.15); this file only picks
//! the client (WF-15's). Every shape is the documented contract (facts R5 G11), UNVERIFIED live
//! until gate W2-L13. The correlation id is the idempotency handle on every document.

use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::wf15_item_onboard::erp::Client,
};

/// `target_step` of the stock-side execution.
pub const RECEIPT: &str = "return_receipt";
/// `target_step` of the selling-side execution.
pub const CREDIT: &str = "credit_note";

/// One returned line; numbers are exact decimal text. `item` is the id in the ERP written to.
#[derive(Debug, Clone)]
pub struct DocLine {
    /// Line id on the original invoice (selling ERP).
    pub invoice_line: String,
    pub item: String,
    /// Unit as on the invoice (credit note only; the stock ERP uses its own stock unit).
    pub uom: Option<String>,
    pub qty: String,
    /// Invoiced unit price (credit note only).
    pub price_unit: String,
}

/// The document to create.
#[derive(Debug, Clone)]
pub struct NewDoc {
    /// Credit note (else the return receipt).
    pub credit: bool,
    pub correlation_id: String,
    /// Entity scope (subsidiary id / company name / company id).
    pub scope: String,
    /// Credit: the invoice's customer. Receipt: the selling entity as a partner in the stock ERP.
    pub partner: String,
    pub currency: String,
    /// Original invoice id in the selling ERP, and its number.
    pub invoice: String,
    pub invoice_label: String,
    pub lines: Vec<DocLine>,
}

/// A return or credit document as read back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Doc {
    pub id: String,
    /// Receipt: the goods are booked in (never true for a draft). Unused for a credit note.
    pub received: bool,
    /// Line quantities as read (sign as the ERP keeps it); empty when the ERP read gives none.
    pub qtys: Vec<String>,
    /// Untaxed total as read (credit note); SQL compares it with the proposal amount.
    pub untaxed: Option<String>,
}

/// Record type in `target_ref` and expectations.
pub fn record(provider: &str, credit: bool) -> &'static str {
    match (provider, credit) {
        ("netsuite", false) => "returnAuthorization",
        ("netsuite", true) => "creditMemo",
        ("erpnext", false) => "Delivery Note",
        ("erpnext", true) => "Sales Invoice",
        ("zoho_inventory", false) => "salesreturn",
        ("zoho_inventory", true) => "creditnote",
        ("odoo", false) => "stock.picking",
        ("odoo", true) => "account.move",
        _ => "return",
    }
}

/// Providers a return can be written to (Sayla Office has no returns port).
pub fn supported(provider: &str) -> bool {
    matches!(provider, "odoo" | "netsuite" | "erpnext" | "zoho_inventory")
}

fn unsupported() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "Returns cannot be written to Sayla Office yet.".into(),
        code: None,
        http_status: None,
    }
}

/// The document carrying `correlation_id`; None is never proof of absence.
pub async fn find(
    c: &Client,
    credit: bool,
    correlation_id: &str,
) -> Result<Option<Doc>, ProviderError> {
    match c {
        Client::Odoo(c) => c.wf22_find(credit, correlation_id).await,
        Client::NetSuite(c) => c.wf22_find(credit, correlation_id).await,
        Client::Zoho(c) => c.wf22_find(credit, correlation_id).await,
        Client::ErpNext(c) => c.wf22_find(credit, correlation_id).await,
        Client::Office(_) => Err(unsupported()),
    }
}

/// One create, never retried here (W1 belongs to the caller).
pub async fn create(c: &Client, doc: &NewDoc) -> CreateOutcome {
    match c {
        Client::Odoo(c) => c.wf22_create(doc).await,
        Client::NetSuite(c) => c.wf22_create(doc).await,
        Client::Zoho(c) => c.wf22_create(doc).await,
        Client::ErpNext(c) => c.wf22_create(doc).await,
        Client::Office(_) => CreateOutcome::Rejected(unsupported()),
    }
}
