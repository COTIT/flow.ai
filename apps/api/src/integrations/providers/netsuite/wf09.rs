//! WF-09 NetSuite read: SuiteQL over posted accounting lines (facts R5 G2, PARTIAL). Table and
//! join names are from Oracle samples; `debit`, `credit`, `posting`, `subsidiary`, `entity` are
//! UNVERIFIED until live gate W2-L2. Accounting-line amounts are the subsidiary's base currency.

use serde_json::{Value, json};

use crate::integrations::{
    capability::{ErrorClass, ProviderError},
    fetch::{Pages, Partial, ROW_CEILING},
    providers::netsuite::{Client, errors},
};

/// SuiteQL page size (`limit` max 1000, R2-N8).
pub const PAGE: usize = 1000;

/// The query for one entity: lines on `accounts` with `partner`, posted, dated on or before `until`.
/// Every value is digits or an ISO date, checked by the caller; nothing else is interpolated.
pub fn gl_query(subsidiary: &str, partner: &str, accounts: &[String], until: &str) -> String {
    format!(
        "SELECT tal.transaction AS txn, tal.transactionline AS line, t.tranid, t.trandate, \
         tal.account, tal.debit, tal.credit \
         FROM transaction t \
         JOIN transactionLine tl ON tl.transaction = t.id \
         JOIN TransactionAccountingLine tal ON tal.transaction = tl.transaction AND tal.transactionline = tl.id \
         WHERE tl.subsidiary = {subsidiary} AND tl.entity = {partner} \
         AND tal.account IN ({}) AND tal.posting = 'T' \
         AND t.trandate <= TO_DATE('{until}', 'YYYY-MM-DD') \
         ORDER BY t.id, tl.id",
        accounts.join(", ")
    )
}

impl Client {
    /// Every row of a SuiteQL query, `PAGE` at a time, until `hasMore` is false; stops at the
    /// row ceiling as `partial(row_ceiling)` (A-Q10: 100,000 rows).
    pub async fn suiteql(&self, q: &str, ceiling: usize) -> Result<Pages, ProviderError> {
        let ceiling = ceiling.min(ROW_CEILING);
        let mut out = Pages::default();
        loop {
            let offset = out.rows.len();
            let path = format!("/services/rest/query/v1/suiteql?limit={PAGE}&offset={offset}");
            let body = self.post_query(&path, q).await?;
            let items = body["items"].as_array().ok_or_else(|| {
                errors::err(
                    ErrorClass::Unknown,
                    "NetSuite sent a page that could not be read.",
                    None,
                    Some(200),
                )
            })?;
            out.pages += 1;
            out.rows.extend(items.iter().cloned());
            let more = body["hasMore"].as_bool() == Some(true);
            if out.rows.len() > ceiling || (out.rows.len() == ceiling && more) {
                out.rows.truncate(ceiling);
                out.partial = Some(Partial::RowCeiling);
                return Ok(out);
            }
            if !more || items.is_empty() {
                return Ok(out);
            }
        }
    }

    /// POST a SuiteQL body with `Prefer: transient`; a 401 drops the token and retries once.
    async fn post_query(&self, path: &str, q: &str) -> Result<Value, ProviderError> {
        let mut retried = false;
        loop {
            let token = self.token().await?;
            let req = self
                .rest(reqwest::Method::POST, path, &token)
                .header("Prefer", "transient")
                .header("Content-Type", "application/json")
                .body(json!({ "q": q }).to_string());
            let reply = self.send(req).await.map_err(errors::for_read)?;
            match reply.status {
                200 => {
                    return serde_json::from_slice(&reply.body).map_err(|_| {
                        errors::err(
                            ErrorClass::Unknown,
                            "NetSuite sent a reply that is not JSON.",
                            None,
                            Some(200),
                        )
                    });
                }
                401 if !retried => {
                    self.forget_token();
                    retried = true;
                }
                s => return Err(errors::for_read(errors::from_status(s, &reply.body))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::gl_query;

    #[test]
    fn query_names_only_checked_values() {
        let q = gl_query("3", "77", &["121".into(), "221".into()], "2026-11-05");
        assert!(q.contains("tl.subsidiary = 3 AND tl.entity = 77"));
        assert!(q.contains("tal.account IN (121, 221)"));
        assert!(q.contains("TO_DATE('2026-11-05', 'YYYY-MM-DD')"));
    }
}
