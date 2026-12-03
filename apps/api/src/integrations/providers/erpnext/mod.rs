//! ERPNext (Frappe v16) adapter: `token key:secret` auth, v1 `/api/resource` and `/api/method`
//! calls, offset paging, probe. Facts: `docs/integrations/facts/erpnext.md`; names frozen in
//! contracts §13. EW1 reads only.

use std::{sync::Arc, time::Duration};

use serde_json::Value;
use sqlx::PgPool;
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::{
    crypto::CredentialKey,
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections::{repo::ConnectionRow, secrets},
        fetch::{Pages, Partial, ROW_CEILING, encode},
        providers::ConnCtx,
    },
    modules::auth::token::PlainSecret,
    outbound::Outbound,
};

pub mod errors;
#[cfg(test)]
pub mod fake;
pub mod num;
pub mod probe;
pub mod sink;
pub mod source;
#[cfg(test)]
mod tests;
pub mod wf13;
pub mod wf15;
pub mod wf16;
pub mod wf22;

/// The one sealed secret (contracts §13.1).
pub const SECRET_NAME: &str = "api_secret";
/// Default `page_size` (contracts §13.1).
pub const PAGE_SIZE: i64 = 100;
/// Whole-call limit; reads only, so a slow call is retried later.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Where the secret comes from when it isn't loaded yet.
struct Opener {
    db: PgPool,
    credentials: Option<Arc<CredentialKey>>,
    ws: Uuid,
    connection_id: Uuid,
}

/// ERPNext client bound to one site and company.
pub struct Client {
    outbound: Outbound,
    base_url: String,
    api_key: String,
    company: String,
    page_size: usize,
    secret: OnceCell<PlainSecret>,
    opener: Option<Opener>,
    timeout: Duration,
}

fn auth(detail: &str) -> ProviderError {
    errors::err(ErrorClass::Auth, detail, None, None)
}

/// Request path for a DocType, optionally one document; both are single encoded segments.
pub fn resource_path(doctype: &str, name: Option<&str>) -> String {
    match name {
        Some(n) => format!("/api/resource/{}/{}", encode(doctype), encode(n)),
        None => format!("/api/resource/{}", encode(doctype)),
    }
}

impl Client {
    /// Client for an `erpnext` row (contracts §13.1); the secret stays sealed until first use.
    pub fn for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError> {
        let text = |k: &str| row.config.get(k).and_then(Value::as_str).map(str::to_owned);
        let missing = |what: &str| {
            errors::err(
                ErrorClass::Validation,
                format!("ERPNext config has no {what}."),
                None,
                None,
            )
        };
        let mut c = Self::new(
            ctx.outbound.clone(),
            &text("base_url").ok_or_else(|| missing("base_url"))?,
            &text("api_key").ok_or_else(|| missing("api_key"))?,
            &text("company").ok_or_else(|| missing("company"))?,
            None,
        );
        if let Some(n) = row.config.get("page_size").and_then(Value::as_u64) {
            c.page_size = n.clamp(1, 500) as usize;
        }
        c.opener = Some(Opener {
            db: ctx.db.clone(),
            credentials: ctx.credentials.clone(),
            ws: row.workspace_id,
            connection_id: row.id,
        });
        Ok(c)
    }

    /// Client with the secret in memory (tests, live smoke kit).
    pub fn new(
        outbound: Outbound,
        base_url: &str,
        api_key: &str,
        company: &str,
        secret: Option<&str>,
    ) -> Self {
        Self {
            outbound,
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key: api_key.to_owned(),
            company: company.to_owned(),
            page_size: PAGE_SIZE as usize,
            secret: secret
                .map(|s| OnceCell::new_with(Some(PlainSecret::new(s.to_owned()))))
                .unwrap_or_default(),
            opener: None,
            timeout: TIMEOUT,
        }
    }

    /// Same client with another per-request timeout and page size.
    pub fn tuned(mut self, timeout: Duration, page_size: usize) -> Self {
        self.timeout = timeout;
        self.page_size = page_size.max(1);
        self
    }

    /// Company every list is filtered by.
    pub fn company(&self) -> &str {
        &self.company
    }

    async fn secret(&self) -> Result<&PlainSecret, ProviderError> {
        self.secret
            .get_or_try_init(|| async {
                let o = self
                    .opener
                    .as_ref()
                    .ok_or_else(|| auth("No API secret is stored for this connection."))?;
                let cred = o.credentials.as_deref().ok_or_else(|| {
                    auth("The server has no credentials key to open the API secret.")
                })?;
                secrets::open(&o.db, cred, o.ws, o.connection_id, SECRET_NAME)
                    .await
                    .map_err(|e| match e {
                        AppError::NotFound => auth("No API secret is stored for this connection."),
                        _ => auth("The stored API secret could not be opened."),
                    })
            })
            .await
    }

    /// One call; returns the status and body bytes, or the transport failure (writes need to
    /// tell "never sent" from "sent, reply lost").
    pub async fn raw(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<(&str, String)>,
    ) -> Result<Result<(u16, Vec<u8>), crate::outbound::Failure>, ProviderError> {
        let secret = self.secret().await?;
        let mut url = format!("{}{path}", self.base_url);
        for (i, (k, v)) in query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&format!("{}={}", encode(k), encode(v)));
        }
        let mut req = self
            .outbound
            .request(method, &url)
            .timeout(self.timeout)
            .header(
                "Authorization",
                format!("token {}:{}", self.api_key, secret.expose()),
            )
            .header("Accept", "application/json")
            .header("User-Agent", "verzo");
        if let Some((ctype, b)) = body {
            req = req.header("Content-Type", ctype).body(b);
        }
        let res = match self.outbound.execute(req).await {
            Ok(r) => r,
            Err(f) => return Ok(Err(f)),
        };
        let status = res.status().as_u16();
        let bytes = res
            .bytes()
            .await
            .map_err(|_| errors::unsent(Some(status)))?;
        Ok(Ok((status, bytes.to_vec())))
    }

    /// One call to `path` (already encoded) with `query` pairs; `form` sends a form body.
    /// Returns the 2xx JSON object.
    pub async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        form: Option<&[(&str, &str)]>,
    ) -> Result<Value, ProviderError> {
        let body = form.map(|f| {
            let pairs: Vec<String> = f
                .iter()
                .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
                .collect();
            ("application/x-www-form-urlencoded", pairs.join("&"))
        });
        let (status, bytes) = self
            .raw(method, path, query, body)
            .await?
            .map_err(errors::transport)?;
        if !(200..300).contains(&status) {
            return Err(errors::from_reply(status, &bytes));
        }
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(v) if v.is_object() => Ok(v),
            _ => Err(errors::unreadable("not a JSON object")),
        }
    }

    /// GET a whitelisted method; returns its `message`.
    pub async fn method(
        &self,
        dotted: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, ProviderError> {
        let body = self
            .send(
                reqwest::Method::GET,
                &format!("/api/method/{dotted}"),
                query,
                None,
            )
            .await?;
        Ok(body["message"].clone())
    }

    /// One document (children embedded) as its `data` object.
    pub async fn get_doc(&self, doctype: &str, name: &str) -> Result<Value, ProviderError> {
        let body = self
            .send(
                reqwest::Method::GET,
                &resource_path(doctype, Some(name)),
                &[],
                None,
            )
            .await?;
        match &body["data"] {
            d @ Value::Object(_) => Ok(d.clone()),
            _ => Err(errors::unreadable("data")),
        }
    }

    /// One list page: `fields`, `filters` (JSON), `order_by`, `limit_start`, `limit_page_length`.
    pub async fn list(
        &self,
        doctype: &str,
        fields: &Value,
        filters: &Value,
        order_by: &str,
        start: usize,
        len: usize,
    ) -> Result<Vec<Value>, ProviderError> {
        let (f, w, s, l) = (
            fields.to_string(),
            filters.to_string(),
            start.to_string(),
            len.max(1).to_string(),
        );
        let body = self
            .send(
                reqwest::Method::GET,
                &resource_path(doctype, None),
                &[
                    ("fields", &f),
                    ("filters", &w),
                    ("order_by", order_by),
                    ("limit_start", &s),
                    ("limit_page_length", &l),
                ],
                None,
            )
            .await?;
        body["data"]
            .as_array()
            .cloned()
            .ok_or_else(|| errors::unreadable("data"))
    }

    /// Every row of a list, `page_size` at a time, until a short page; stops at the row ceiling
    /// as `partial(row_ceiling)`. Never asks for `limit_page_length=0` (= all rows, facts §3).
    pub async fn pages(
        &self,
        doctype: &str,
        fields: &Value,
        filters: &Value,
        order_by: &str,
        ceiling: usize,
    ) -> Result<Pages, ProviderError> {
        let ceiling = ceiling.min(ROW_CEILING);
        let mut out = Pages::default();
        loop {
            let rows = self
                .list(
                    doctype,
                    fields,
                    filters,
                    order_by,
                    out.rows.len(),
                    self.page_size,
                )
                .await?;
            out.pages += 1;
            let short = rows.len() < self.page_size;
            out.rows.extend(rows);
            if short && out.rows.len() <= ceiling {
                return Ok(out);
            }
            if out.rows.len() >= ceiling {
                out.rows.truncate(ceiling);
                out.partial = Some(Partial::RowCeiling);
                return Ok(out);
            }
        }
    }
}
