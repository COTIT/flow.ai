//! X7 paged reads (contracts §11.2). Odoo `search_read` with `limit/offset/order` (O1); NetSuite
//! record collections with `limit/offset` and `hasMore` (R2-N8). Both stop at a row ceiling and
//! say so; nothing is dropped silently.

use serde_json::{Value, json};

use crate::integrations::{
    capability::{ErrorClass, ProviderError},
    providers::{netsuite, odoo},
};

/// R2-N8: NetSuite serves at most 100,000 rows per query. Odoo documents none; the same bound is
/// our own cap there (§11.17 B1.2-D).
pub const ROW_CEILING: usize = 100_000;

/// Why a read stopped before the end (`ext_read_runs.partial_reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Partial {
    RowCeiling,
    /// Our cap on one-by-one record reads (`page_limit`).
    PageLimit,
}

impl Partial {
    /// Stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RowCeiling => "row_ceiling",
            Self::PageLimit => "page_limit",
        }
    }
}

/// Rows read, pages asked, and whether the read stopped early.
#[derive(Debug, Default)]
pub struct Pages {
    pub rows: Vec<Value>,
    pub pages: i32,
    pub partial: Option<Partial>,
}

fn unreadable(provider: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: format!("{provider} sent a page that could not be read."),
        code: None,
        http_status: None,
    }
}

/// Every `search_read` row of `model` matching `domain`, `limit` per page.
pub async fn odoo_pages(
    client: &odoo::Client,
    model: &str,
    domain: Value,
    fields: &[&str],
    order: &str,
    limit: usize,
) -> Result<Pages, ProviderError> {
    odoo_pages_capped(client, model, domain, fields, order, limit, ROW_CEILING).await
}

/// [`odoo_pages`] with the ceiling given (tests use a small one).
pub async fn odoo_pages_capped(
    client: &odoo::Client,
    model: &str,
    domain: Value,
    fields: &[&str],
    order: &str,
    limit: usize,
    ceiling: usize,
) -> Result<Pages, ProviderError> {
    let limit = limit.max(1);
    let mut out = Pages::default();
    loop {
        let args = json!({
            "domain": domain, "fields": fields, "order": order,
            "limit": limit, "offset": out.rows.len(),
        });
        let page = match client.call(model, "search_read", args).await? {
            Value::Array(rows) => rows,
            _ => return Err(unreadable("Odoo")),
        };
        out.pages += 1;
        let short = page.len() < limit;
        out.rows.extend(page);
        if short && out.rows.len() <= ceiling {
            return Ok(out);
        }
        if out.rows.len() >= ceiling {
            // More rows than the ceiling, or a full page ending exactly on it: say so.
            out.rows.truncate(ceiling);
            out.partial = Some(Partial::RowCeiling);
            return Ok(out);
        }
    }
}

/// Every item of the record collection at `path` (after `/services/rest/record/v1`) matching
/// `q` (already in NetSuite's filter grammar; encoded here). Items carry ids and links only (N2).
pub async fn netsuite_pages(
    client: &netsuite::Client,
    path: &str,
    q: &str,
    limit: usize,
) -> Result<Pages, ProviderError> {
    netsuite_pages_capped(client, path, q, limit, ROW_CEILING).await
}

/// [`netsuite_pages`] with the ceiling given (tests use a small one).
pub async fn netsuite_pages_capped(
    client: &netsuite::Client,
    path: &str,
    q: &str,
    limit: usize,
    ceiling: usize,
) -> Result<Pages, ProviderError> {
    let limit = limit.max(1);
    let mut out = Pages::default();
    let q = encode(q);
    loop {
        // R2-N8: offset must be a multiple of limit; k·limit always is.
        let offset = out.pages as usize * limit;
        let url = format!(
            "{}/{path}?q={q}&limit={limit}&offset={offset}",
            netsuite::RECORD_PATH
        );
        let body = client.get_json(&url).await?;
        let items = body["items"]
            .as_array()
            .ok_or_else(|| unreadable("NetSuite"))?;
        out.pages += 1;
        out.rows.extend(items.iter().cloned());
        let more = body["hasMore"].as_bool() == Some(true);
        if out.rows.len() > ceiling || (out.rows.len() == ceiling && more) {
            out.rows.truncate(ceiling);
            out.partial = Some(Partial::RowCeiling);
            return Ok(out);
        }
        if !more {
            return Ok(out);
        }
    }
}

/// Percent-encode a `q=` value (RFC 3986 unreserved kept).
pub fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
