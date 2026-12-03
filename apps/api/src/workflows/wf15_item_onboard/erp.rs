//! The ERP of one WF-15 target: find an item by its code, create it once, read it back. Calls live
//! in `providers/<p>/wf15.rs` (contracts §16.15); this file only picks the client. Every create
//! shape is the documented contract (facts R5 G7), UNVERIFIED live until gate W2-L10.

use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{CreateOutcome, ErrorClass, ProviderError},
        connections::{self, repo::ConnectionRow},
        providers::{
            ConnCtx, Mode, SinkClient, SourceClient, erpnext, netsuite, odoo, office, zoho,
        },
    },
};

/// One item to create, resolved for its entity.
#[derive(Debug, Clone)]
pub struct NewItem {
    pub name: String,
    pub code: String,
    pub uom: Option<String>,
    pub category: Option<String>,
    pub tax: Option<String>,
    /// The entity's `scope_ref` (NetSuite subsidiary, ERPNext company, Odoo company id).
    pub scope: String,
    /// The execution's correlation id (NetSuite `externalId`, N2).
    pub correlation_id: String,
}

/// An item as read back from the ERP. `id` is the record a pair `product` mapping uses (Odoo:
/// the `product.product` variant, so WF-01 lines resolve).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub code: String,
    pub uom: Option<String>,
}

/// More than one record holds the code: never guess which one.
pub fn ambiguous_code(erp: &str, code: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Conflict,
        detail: format!("{erp} has more than one item with code {code}."),
        code: None,
        http_status: None,
    }
}

/// A connection the fake provider stands in for (e2e stack): nothing is read or written.
pub fn not_live(erp: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("Item onboarding needs a live {erp} connection."),
        code: None,
        http_status: None,
    }
}

/// A target's client, owned.
pub enum Client {
    Odoo(odoo::Client),
    NetSuite(netsuite::Client),
    Zoho(zoho::Client),
    ErpNext(erpnext::Client),
    Office(office::Client),
}

/// Readable ERP name of a provider key.
pub fn erp_name(provider: &str) -> &'static str {
    match provider {
        "odoo" => "Odoo",
        "netsuite" => "NetSuite",
        "zoho_inventory" => "Zoho Inventory",
        "erpnext" => "ERPNext",
        _ => "Sayla Office",
    }
}

impl Client {
    /// Client of a connection row; `Err` (readable) when it cannot be built or is the fake.
    pub fn for_connection(cc: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        let name = erp_name(&row.provider);
        if row.provider == "office" {
            return Ok(Self::Office(office::Client::new(
                cc.db.clone(),
                row.workspace_id,
            )));
        }
        if matches!(cc.mode, Mode::Fake(_)) {
            return Err(not_live(name));
        }
        Ok(match row.provider.as_str() {
            "odoo" => match SourceClient::for_connection(cc, row)? {
                SourceClient::Odoo(c) => Self::Odoo(c),
                _ => return Err(not_live(name)),
            },
            "netsuite" => match SinkClient::for_connection(cc, row)? {
                SinkClient::NetSuite(c) => Self::NetSuite(c),
                _ => return Err(not_live(name)),
            },
            "zoho_inventory" => Self::Zoho(zoho::Client::for_connection(cc, row)?),
            "erpnext" => Self::ErpNext(erpnext::Client::for_connection(cc, row)?),
            _ => return Err(not_live(name)),
        })
    }

    /// Client of connection `id` in `ws`.
    pub async fn load(
        cc: &ConnCtx,
        ws: Uuid,
        id: Uuid,
    ) -> Result<Result<Self, ProviderError>, AppError> {
        let row = connections::load(&cc.db, ws, id).await?;
        Ok(Self::for_connection(cc, &row))
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Odoo(_) => "Odoo",
            Self::NetSuite(_) => "NetSuite",
            Self::Zoho(_) => "Zoho Inventory",
            Self::ErpNext(_) => "ERPNext",
            Self::Office(_) => "Sayla Office",
        }
    }

    /// The item holding `code` (NetSuite also by `externalId` = `correlation`, N2). A miss is
    /// never proof of absence after a create was sent (reconcile re-checks with backoff).
    pub async fn find(
        &self,
        code: &str,
        correlation: Option<&str>,
    ) -> Result<Option<Item>, ProviderError> {
        match self {
            Self::Odoo(c) => c.wf15_find(code).await,
            Self::NetSuite(c) => c.wf15_find(code, correlation).await,
            Self::Zoho(c) => c.wf15_find(code).await,
            Self::ErpNext(c) => c.wf15_find(code).await,
            Self::Office(c) => c.wf15_find(code).await,
        }
    }

    /// One create call, never retried here (W1 belongs to the caller). Office creates in its own
    /// path (same transaction as the execution's success).
    pub async fn create(&self, item: &NewItem) -> CreateOutcome {
        match self {
            Self::Odoo(c) => c.wf15_create(item).await,
            Self::NetSuite(c) => c.wf15_create(item).await,
            Self::Zoho(c) => c.wf15_create(item).await,
            Self::ErpNext(c) => c.wf15_create(item).await,
            Self::Office(_) => CreateOutcome::Rejected(not_live("ERP")),
        }
    }

    /// Read back the record a create answered with.
    pub async fn read(&self, id: &str) -> Result<Item, ProviderError> {
        match self {
            Self::Odoo(c) => c.wf15_read(id).await,
            Self::NetSuite(c) => c.wf15_read(id).await,
            Self::Zoho(c) => c.wf15_read(id).await,
            Self::ErpNext(c) => c.wf15_read(id).await,
            Self::Office(c) => c.wf15_read(id).await,
        }
    }
}
