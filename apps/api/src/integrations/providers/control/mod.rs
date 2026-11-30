//! CONTROL 360 adapter (read-only): Sanctum bearer GETs under `/v1/workspace/<uuid>/`, paging
//! by `meta.last_page`, ≤ 2 calls/s per client, probe, one-time sign-in exchange. Facts:
//! `docs/integrations/facts/control-360.md`; names frozen in contracts §15.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde_json::Value;
use sqlx::PgPool;
use tokio::sync::{Mutex, OnceCell};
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
pub mod errors;
#[cfg(test)]
pub mod fake;
pub mod num;
pub mod probe;
#[cfg(test)]
mod tests;

/// Whole-call limit; reads only, so a slow call is retried later.
const TIMEOUT: Duration = Duration::from_secs(30);
/// CONTROL's page-size cap (facts §4, `BaseModel::$pageSizeLimit`).
pub const PAGE_SIZE: usize = 100;
/// Calls one read run may make (PLAN-CONTROL D-C3).
pub const RUN_CALL_CAP: usize = 100;
/// Gap between two calls of one client: CONTROL has no rate limit of its own (facts §3, D-C4).
pub const MIN_GAP: Duration = Duration::from_millis(500);

/// Where the token comes from.
pub enum TokenSource {
    /// Token in memory (tests).
    Plain(PlainSecret),
    /// Sealed `api_key` of a connection, opened on first use.
    Sealed {
        db: PgPool,
        key: Option<Arc<CredentialKey>>,
        ws: Uuid,
        connection_id: Uuid,
    },
}

/// A CONTROL client bound to one workspace.
pub struct Client {
    outbound: Outbound,
    base_url: String,
    workspace_id: String,
    source: TokenSource,
    token: OnceCell<PlainSecret>,
    timeout: Duration,
    gap: Duration,
    last: Mutex<Option<Instant>>,
}

fn config_err(detail: &str) -> ProviderError {
    errors::err(ErrorClass::Validation, detail, None, None)
}

impl Client {
    /// Client on `base_url` (tests point it at a fake).
    pub fn new(outbound: Outbound, base_url: &str, workspace_id: &str, source: TokenSource) -> Self {
        Self {
            outbound,
            base_url: base_url.trim_end_matches('/').to_owned(),
            workspace_id: workspace_id.to_owned(),
            source,
            token: OnceCell::new(),
            timeout: TIMEOUT,
            gap: MIN_GAP,
            last: Mutex::new(None),
        }
    }

    /// Client for a `control_360` row (contracts §15.1); the token stays sealed until first use.
    pub fn for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        let text = |k: &str| row.config.get(k).and_then(Value::as_str);
        let base = text("base_url").ok_or_else(|| config_err("CONTROL config has no base_url."))?;
        let ws = text("workspace_id")
            .ok_or_else(|| config_err("CONTROL config has no workspace_id."))?;
        Ok(Self::new(
            ctx.outbound.clone(),
            base,
            ws,
            TokenSource::Sealed {
                db: ctx.db.clone(),
                key: ctx.credentials.clone(),
                ws: row.workspace_id,
                connection_id: row.id,
            },
        ))
    }

    /// Same client with another per-request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Same client with another gap between calls.
    pub fn with_gap(mut self, gap: Duration) -> Self {
        self.gap = gap;
        self
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> String {
        let mut url = format!(
            "{}/v1/workspace/{}/{}",
            self.base_url,
            encode(&self.workspace_id),
            path.trim_start_matches('/')
        );
        for (i, (k, v)) in query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&format!("{}={}", encode(k), encode(v)));
        }
        url
    }

    /// Wait until `gap` has passed since this client's previous call.
    async fn pace(&self) {
        let mut last = self.last.lock().await;
        if let Some(at) = *last {
            let since = at.elapsed();
            if since < self.gap {
                tokio::time::sleep(self.gap - since).await;
            }
        }
        *last = Some(Instant::now());
    }

    /// GET `path` (after `/v1/workspace/<uuid>/`) as a JSON object. No retry here: a 401 means
    /// the token is gone (Sanctum tokens never refresh), other failures retry through jobs.
    pub async fn get_json(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, ProviderError> {
        let token = self.token().await?;
        let url = self.url(path, query);
        self.pace().await;
        let req = self
            .outbound
            .request(reqwest::Method::GET, &url)
            .timeout(self.timeout)
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", token.expose()));
        let res = self
            .outbound
            .execute(req)
            .await
            .map_err(errors::transport)?;
        let status = res.status().as_u16();
        let bytes = res
            .bytes()
            .await
            .map_err(|_| errors::err(ErrorClass::Transient, errors::UNREACHABLE, None, Some(status)))?;
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(errors::from_reply(status, &body));
        }
        if !body.is_object() {
            return Err(errors::unreadable("not a JSON object"));
        }
        Ok(body)
    }

    /// Every row under `data` of the list at `path`, `PAGE_SIZE` a page, until
    /// `meta.current_page >= meta.last_page`; a reply without `meta` (a `?limit=` list) is one
    /// page. Stops after `max_calls` pages as `partial(page_limit)`.
    pub async fn pages(
        &self,
        path: &str,
        query: &[(&str, &str)],
        max_calls: usize,
    ) -> Result<Pages, ProviderError> {
        let size = PAGE_SIZE.to_string();
        let paged = !query.iter().any(|(k, _)| *k == "limit");
        let mut out = Pages::default();
        loop {
            let page = (out.pages + 1).to_string();
            let mut q = query.to_vec();
            if paged {
                q.extend([("page", page.as_str()), ("page_size", size.as_str())]);
            }
            let body = self.get_json(path, &q).await?;
            let rows = body["data"]
                .as_array()
                .ok_or_else(|| errors::unreadable("data"))?;
            let meta = &body["meta"];
            let (current, last) = (meta["current_page"].as_u64(), meta["last_page"].as_u64());
            let more = matches!((current, last), (Some(c), Some(l)) if c < l);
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
