//! Zoho Inventory adapter: data-centre hosts, Self Client refresh-token auth, `/inventory/v1`
//! GET with `organization_id`, paging, probe; one write, the WF-01 PO create (`sink`). Facts: `docs/integrations/facts/
//! zoho-inventory.md`; names frozen in contracts §12.

use std::{sync::Arc, time::Duration};

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    crypto::CredentialKey,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections::repo::ConnectionRow,
        fetch::{Pages, Partial, encode},
        providers::ConnCtx,
    },
    modules::auth::token::PlainSecret,
    outbound::Outbound,
};

pub mod auth;
pub mod budget;
pub mod dc;
pub mod errors;
#[cfg(test)]
pub mod fake;
pub mod num;
pub mod probe;
pub mod sink;
#[cfg(test)]
mod tests;
pub mod wf13;
pub mod wf15;
pub mod wf16;
pub mod wf22;

/// Whole-call limit; reads only, so a slow call is retried later.
const TIMEOUT: Duration = Duration::from_secs(30);
/// API path prefix (facts §0; `v3` is Z-L16).
const API_PATH: &str = "/inventory/v1";
/// Zoho's default and Verzo's page size (facts §4; the maximum is Z-L10).
pub const PER_PAGE: usize = 200;
/// Calls one read run may make (PLAN-ZOHO §4).
pub const RUN_CALL_CAP: usize = 100;

/// Where the `oauth_refresh` blob comes from.
pub enum SecretSource {
    /// Blob in memory (tests).
    Plain(PlainSecret),
    /// Sealed secret of a connection, opened only when a token is refreshed.
    Sealed {
        db: PgPool,
        key: Option<Arc<CredentialKey>>,
        ws: Uuid,
        connection_id: Uuid,
    },
}

/// A Zoho client bound to one organization.
pub struct Client {
    outbound: Outbound,
    endpoints: dc::Endpoints,
    organization_id: String,
    client_id: String,
    secret: SecretSource,
    /// Separates token caches of connections sharing a client id.
    source_id: String,
    timeout: Duration,
}

fn config_err(detail: &str) -> ProviderError {
    errors::err(ErrorClass::Validation, detail, None, None)
}

impl Client {
    /// Client on `endpoints` (tests point both at a fake).
    pub fn new(
        outbound: Outbound,
        endpoints: dc::Endpoints,
        organization_id: &str,
        client_id: &str,
        secret: SecretSource,
    ) -> Self {
        let source_id = match &secret {
            SecretSource::Plain(_) => "plain".to_owned(),
            SecretSource::Sealed { connection_id, .. } => connection_id.to_string(),
        };
        Self {
            outbound,
            endpoints,
            organization_id: organization_id.to_owned(),
            client_id: client_id.to_owned(),
            secret,
            source_id,
            timeout: TIMEOUT,
        }
    }

    /// Client for a `zoho_inventory` row (contracts §12.1); the secret stays sealed until a
    /// token is refreshed.
    pub fn for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        let text = |k: &str| row.config.get(k).and_then(Value::as_str);
        let endpoints = text("data_centre")
            .and_then(dc::endpoints)
            .ok_or_else(|| config_err("Zoho config has no supported data_centre."))?;
        let org = text("organization_id")
            .ok_or_else(|| config_err("Zoho config has no organization_id."))?;
        let client_id =
            text("client_id").ok_or_else(|| config_err("Zoho config has no client_id."))?;
        Ok(Self::new(
            ctx.outbound.clone(),
            endpoints,
            org,
            client_id,
            SecretSource::Sealed {
                db: ctx.db.clone(),
                key: ctx.credentials.clone(),
                ws: row.workspace_id,
                connection_id: row.id,
            },
        ))
    }

    /// The organization this client works in (`organization_id` query value).
    pub fn organization_id(&self) -> &str {
        &self.organization_id
    }

    /// Same client with another per-request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> String {
        let mut url = format!(
            "{}{API_PATH}{path}?organization_id={}",
            self.endpoints.api,
            encode(&self.organization_id)
        );
        for (k, v) in query {
            url.push_str(&format!("&{}={}", encode(k), encode(v)));
        }
        url
    }

    /// GET `path` (after `/inventory/v1`) as a JSON object with `code` 0. A 401 drops the token,
    /// refreshes and retries once (reads are safe to repeat).
    pub async fn get_json(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, ProviderError> {
        let url = self.url(path, query);
        let mut retried = false;
        loop {
            let token = self.token().await?;
            let req = self
                .outbound
                .request(reqwest::Method::GET, &url)
                .timeout(self.timeout)
                .header(
                    "Authorization",
                    format!("Zoho-oauthtoken {}", token.expose()),
                );
            let res = self
                .outbound
                .execute(req)
                .await
                .map_err(errors::transport)?;
            let status = res.status().as_u16();
            let bytes = res.bytes().await.map_err(|_| {
                errors::err(
                    ErrorClass::Transient,
                    "Zoho could not be reached. It will be tried again.",
                    None,
                    Some(status),
                )
            })?;
            let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            if status == 401 && !retried {
                self.forget_token();
                retried = true;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(errors::from_reply(status, &body));
            }
            if !body.is_object() {
                return Err(errors::unreadable("not a JSON object"));
            }
            if body["code"].as_i64().is_some_and(|c| c != 0) {
                return Err(errors::from_reply(status, &body));
            }
            return Ok(body);
        }
    }

    /// Every row under `node` of the list at `path`, `per_page` a page, following
    /// `page_context.has_more_page`; stops after `max_calls` pages as `partial(page_limit)`.
    pub async fn pages(
        &self,
        path: &str,
        node: &str,
        query: &[(&str, &str)],
        per_page: usize,
        max_calls: usize,
    ) -> Result<Pages, ProviderError> {
        let per = per_page.max(1).to_string();
        let mut out = Pages::default();
        loop {
            let page = (out.pages + 1).to_string();
            let mut q = query.to_vec();
            q.extend([("page", page.as_str()), ("per_page", per.as_str())]);
            let body = self.get_json(path, &q).await?;
            let rows = body[node]
                .as_array()
                .ok_or_else(|| errors::unreadable(node))?;
            let more = body["page_context"]["has_more_page"].as_bool() == Some(true);
            if rows.is_empty() && more {
                return Err(errors::unreadable("empty page with more pages"));
            }
            out.pages += 1;
            out.rows.extend(rows.iter().cloned());
            if !more {
                return Ok(out);
            }
            if out.pages as usize >= max_calls {
                out.partial = Some(Partial::PageLimit);
                return Ok(out);
            }
        }
    }
}
