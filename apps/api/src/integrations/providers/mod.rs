//! Provider dispatch (K20 style): one enum variant per adapter, chosen per connection row.
//! Live `odoo` rows get `SourceClient::Odoo` (C3a); live `netsuite` rows get `SinkClient::NetSuite`
//! (C3b); live `erpnext` rows get `SourceClient::ErpNext` (EW5) or `SinkClient::ErpNext` (EW6).
//! A provider without an adapter fails every capability check with a readable detail.

use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    crypto::CredentialKey,
    integrations::{
        capability::{
            CapabilityCheck, ConnectionProbe, CreateOutcome, Cursor, ErrorClass, NewPo, Page,
            ProviderError, PurchaseOrderSink, PurchaseRequest, PurchaseRequestSource,
            SourceControls, SourceRef, TargetPo,
        },
        connections::repo::ConnectionRow,
    },
    modules::permissions::port::Actor,
    outbound::Outbound,
};

pub mod erpnext;
pub mod fake;
pub mod netsuite;
pub mod odoo;
pub mod office;
pub mod zoho;

/// `INTEGRATIONS_PROVIDERS`: unset = live adapters; `fake` only in debug builds.
#[derive(Clone, Debug)]
pub enum Mode {
    Live,
    Fake(fake::Fake),
}

/// Mode from `INTEGRATIONS_PROVIDERS`; refuses `fake` in a release build and unknown names.
pub fn select(name: Option<&str>, release: bool) -> Result<Mode, String> {
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        None => Ok(Mode::Live),
        Some("fake") if release => {
            Err("INTEGRATIONS_PROVIDERS=fake is refused in a release build".into())
        }
        Some("fake") => Ok(Mode::Fake(fake::Fake::default())),
        Some(other) => Err(format!("INTEGRATIONS_PROVIDERS {other} is not known")),
    }
}

/// What a provider client needs to reach its system.
pub struct ConnCtx {
    pub outbound: Outbound,
    pub credentials: Option<Arc<CredentialKey>>,
    pub db: PgPool,
    pub mode: Mode,
}

/// Source-side clients (Odoo, Sayla Office, ERPNext).
pub enum SourceClient {
    Fake(fake::Client),
    Odoo(odoo::Client),
    Office(office::Client),
    ErpNext(erpnext::Client),
}

/// Target-side clients (NetSuite, Sayla Office, ERPNext).
pub enum SinkClient {
    Fake(fake::Client),
    NetSuite(netsuite::Client),
    Office(office::wf01::Sink),
    ErpNext(erpnext::Client),
    /// WF-01 target (ZW7, contracts §12.11).
    Zoho(zoho::Client),
}

fn not_built() -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: "This provider is not connected yet.".into(),
        code: None,
        http_status: None,
    }
}

fn fake_client(ctx: &ConnCtx, row: &ConnectionRow) -> Option<fake::Client> {
    match &ctx.mode {
        Mode::Fake(f) => Some(fake::Client {
            fake: f.clone(),
            connection_id: row.id.to_string(),
            provider: row.provider.clone(),
        }),
        Mode::Live => None,
    }
}

impl SourceClient {
    /// Client for a source connection row.
    pub fn for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        // In-process in every mode: the workspace's own tables.
        if row.provider == "office" {
            return Ok(Self::Office(office::Client::new(
                ctx.db.clone(),
                row.workspace_id,
            )));
        }
        if let Some(f) = fake_client(ctx, row) {
            return Ok(Self::Fake(f));
        }
        match row.provider.as_str() {
            "odoo" => odoo::Client::for_connection(ctx, row).map(Self::Odoo),
            "erpnext" => erpnext::Client::for_connection(ctx, row).map(Self::ErpNext),
            _ => Err(not_built()),
        }
    }
}

impl SinkClient {
    /// Client for a target connection row.
    pub fn for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        if row.provider == "office" {
            return Ok(Self::Office(office::wf01::Sink {
                client: office::Client::new(ctx.db.clone(), row.workspace_id),
                actor: None,
            }));
        }
        if let Some(c) = fake_client(ctx, row) {
            return Ok(Self::Fake(c));
        }
        if row.provider == "erpnext" {
            return erpnext::Client::for_connection(ctx, row).map(Self::ErpNext);
        }
        if row.provider == "zoho_inventory" {
            return zoho::Client::for_connection(ctx, row).map(Self::Zoho);
        }
        if row.provider != "netsuite" {
            return Err(not_built());
        }
        let key = ctx.credentials.clone().ok_or_else(|| ProviderError {
            class: ErrorClass::Unknown,
            detail: "CREDENTIALS_KEY is not set, so the private key can't be opened.".into(),
            code: None,
            http_status: None,
        })?;
        netsuite::Client::for_connection(
            ctx.outbound.clone(),
            &row.config,
            netsuite::KeySource::Sealed {
                db: ctx.db.clone(),
                key,
                ws: row.workspace_id,
                connection_id: row.id,
            },
        )
        .map(Self::NetSuite)
    }
}

impl SinkClient {
    /// Office writes run as the approver (contracts §15.5); other targets ignore the actor.
    pub fn acting_as(mut self, user: Option<uuid::Uuid>, execution: uuid::Uuid) -> Self {
        if let Self::Office(s) = &mut self {
            s.actor = user.map(|user_id| Actor {
                user_id,
                execution_id: Some(execution),
            });
        }
        self
    }
}

fn fake_has_no_orders() -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: "The fake provider has no purchase orders.".into(),
        code: None,
        http_status: None,
    }
}

impl PurchaseOrderSink for SinkClient {
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError> {
        match self {
            Self::Fake(_) => Err(fake_has_no_orders()),
            Self::NetSuite(c) => c.find_by_external_id(eid).await,
            Self::ErpNext(c) => c.find_by_external_id(eid).await,
            Self::Office(c) => c.find_by_external_id(eid).await,
            Self::Zoho(c) => c.find_by_external_id(eid).await,
        }
    }

    async fn create(&self, po: &NewPo) -> CreateOutcome {
        match self {
            Self::Fake(_) => CreateOutcome::Rejected(fake_has_no_orders()),
            Self::NetSuite(c) => c.create(po).await,
            Self::ErpNext(c) => c.create(po).await,
            Self::Office(c) => c.create(po).await,
            Self::Zoho(c) => c.create(po).await,
        }
    }

    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError> {
        match self {
            Self::Fake(_) => Err(fake_has_no_orders()),
            Self::NetSuite(c) => c.read(id).await,
            Self::ErpNext(c) => PurchaseOrderSink::read(c, id).await,
            Self::Office(c) => c.read(id).await,
            Self::Zoho(c) => c.read(id).await,
        }
    }
}

impl ConnectionProbe for SourceClient {
    async fn test(&self) -> Vec<CapabilityCheck> {
        match self {
            Self::Fake(c) => c.fake.test(&c.connection_id, &c.provider),
            Self::Odoo(c) => c.test().await,
            Self::ErpNext(c) => c.test().await,
            Self::Office(c) => c.test().await,
        }
    }
}

// The fake holds no purchase requests (nothing changed, every id gone); its companies meet the
// WF-01 controls (R3-§2), so pairs activate in fake mode.
impl PurchaseRequestSource for SourceClient {
    async fn list_changed(
        &self,
        company_ids: &[String],
        cursor: &Cursor,
        limit: u32,
    ) -> Result<Page<SourceRef>, ProviderError> {
        match self {
            Self::Fake(_) => Ok(Page {
                items: Vec::new(),
                next: None,
            }),
            Self::Odoo(c) => c.list_changed(company_ids, cursor, limit).await,
            Self::ErpNext(c) => c.list_changed(company_ids, cursor, limit).await,
            Self::Office(c) => c.list_changed(company_ids, cursor, limit).await,
        }
    }

    async fn list_eligible_ids(
        &self,
        company_id: &str,
        after_id: &str,
        limit: u32,
    ) -> Result<Vec<String>, ProviderError> {
        match self {
            Self::Fake(_) => Ok(Vec::new()),
            Self::Odoo(c) => c.list_eligible_ids(company_id, after_id, limit).await,
            Self::ErpNext(c) => c.list_eligible_ids(company_id, after_id, limit).await,
            Self::Office(c) => c.list_eligible_ids(company_id, after_id, limit).await,
        }
    }

    async fn read(
        &self,
        ids: &[String],
    ) -> Result<(Vec<PurchaseRequest>, Vec<String>), ProviderError> {
        match self {
            Self::Fake(_) => Ok((Vec::new(), ids.to_vec())),
            Self::Odoo(c) => c.read(ids).await,
            Self::ErpNext(c) => PurchaseRequestSource::read(c, ids).await,
            Self::Office(c) => c.read(ids).await,
        }
    }

    async fn read_controls(
        &self,
        company_ids: &[String],
    ) -> Result<Vec<SourceControls>, ProviderError> {
        match self {
            Self::Fake(_) => Ok(company_ids
                .iter()
                .map(|c| SourceControls {
                    company_id: c.clone(),
                    two_step: true,
                    threshold_zero: true,
                })
                .collect()),
            Self::Odoo(c) => c.read_controls(company_ids).await,
            Self::ErpNext(c) => c.read_controls(company_ids).await,
            Self::Office(c) => c.read_controls(company_ids).await,
        }
    }
}

impl ConnectionProbe for SinkClient {
    async fn test(&self) -> Vec<CapabilityCheck> {
        match self {
            Self::Fake(c) => c.fake.test(&c.connection_id, &c.provider),
            Self::NetSuite(c) => c.test().await,
            Self::ErpNext(c) => c.test().await,
            Self::Office(c) => c.client.test().await,
            Self::Zoho(c) => c.test().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_takes_fake_in_debug_only() {
        assert!(matches!(select(None, true), Ok(Mode::Live)));
        assert!(matches!(select(Some(" "), true), Ok(Mode::Live)));
        assert!(matches!(select(Some("fake"), false), Ok(Mode::Fake(_))));
        assert!(select(Some("fake"), true).unwrap_err().contains("release"));
        assert!(select(Some("odoo"), false).is_err());
    }

    #[tokio::test]
    async fn fake_source_has_no_requests() {
        let c = SourceClient::Fake(fake::Client {
            fake: fake::Fake::default(),
            connection_id: "c".into(),
            provider: "odoo".into(),
        });
        let cursor = Cursor {
            ts: chrono::Utc::now(),
            id: String::new(),
        };
        let page = c.list_changed(&["1".into()], &cursor, 10).await.unwrap();
        assert!(page.items.is_empty() && page.next.is_none());
        assert!(c.list_eligible_ids("1", "", 10).await.unwrap().is_empty());
        let (found, gone) = c.read(&["7".into()]).await.unwrap();
        assert!(found.is_empty());
        assert_eq!(gone, ["7"]);
        let controls = c.read_controls(&["1".into()]).await.unwrap();
        assert_eq!(controls.len(), 1);
        assert!(controls[0].two_step && controls[0].threshold_zero);
    }
}
