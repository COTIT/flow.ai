//! WF-04 bodies (contracts §11.8): scopes, run-now, checks. Quantities are exact `numeric`
//! rendered as strings (K25).

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// Line results (`stock_check_lines.result`).
pub const RESULTS: [&str; 7] = [
    "equal",
    "within_threshold",
    "discrepancy",
    "stale",
    "unit_unmapped",
    "not_expected_equal",
    "qty_unknown",
];
const MAX_SCOPES: usize = 100;
const MAX_LOCATIONS: usize = 50;

#[derive(Serialize, ToSchema)]
#[schema(description = "These Odoo locations together are compared with this NetSuite location.")]
pub struct StockScope {
    pub id: Uuid,
    #[schema(example = json!(["8", "12"]))]
    pub odoo_location_ids: Vec<String>,
    #[schema(example = "3")]
    pub netsuite_location_id: String,
    pub expected_equal: bool,
    #[schema(example = "Main WH")]
    pub label: String,
}

#[derive(Deserialize, ToSchema)]
pub struct StockScopesRequest {
    scopes: Option<Vec<StockScopeInput>>,
}

#[derive(Deserialize, ToSchema)]
pub struct StockScopeInput {
    /// Odoo `stock.location` ids (digits).
    odoo_location_ids: Option<Vec<String>>,
    netsuite_location_id: Option<String>,
    /// D-42: false (listed, never alerted) until the customer says the two should match.
    expected_equal: Option<bool>,
    #[schema(max_length = 100)]
    label: Option<String>,
}

/// One valid scope.
pub struct ScopeIn {
    pub odoo_location_ids: Vec<String>,
    pub netsuite_location_id: String,
    pub expected_equal: bool,
    pub label: String,
}

fn digits(s: &str) -> bool {
    (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

/// A NetSuite id safe as a URL path segment.
fn ns_id(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Validate for StockScopesRequest {
    type Valid = Vec<ScopeIn>;

    fn validate(self, r: &mut Rules) -> Option<Vec<ScopeIn>> {
        let Some(list) = self.scopes else {
            r.missing("scopes");
            return None;
        };
        r.check(
            "scopes",
            list.len() <= MAX_SCOPES,
            format!("At most {MAX_SCOPES} location pairs."),
        );
        let mut out: Vec<ScopeIn> = Vec::with_capacity(list.len());
        for (i, s) in list.into_iter().enumerate() {
            let f = |k: &str| format!("scopes.{i}.{k}");
            let ids: Vec<String> = s
                .odoo_location_ids
                .unwrap_or_default()
                .into_iter()
                .map(|x| x.trim().to_owned())
                .collect();
            r.check(
                &f("odoo_location_ids"),
                (1..=MAX_LOCATIONS).contains(&ids.len())
                    && ids.iter().all(|x| digits(x) || Uuid::parse_str(x).is_ok()),
                format!(
                    "Give 1 to {MAX_LOCATIONS} location ids (Odoo numbers or Sayla Office warehouse ids)."
                ),
            );
            let ns = r.text(&f("netsuite_location_id"), s.netsuite_location_id, 100);
            if !ns.is_empty() {
                r.check(
                    &f("netsuite_location_id"),
                    ns_id(&ns),
                    "The NetSuite location id may hold letters, digits, - and _ only.",
                );
            }
            if out.iter().any(|o| o.netsuite_location_id == ns) {
                r.add(
                    &f("netsuite_location_id"),
                    "Each NetSuite location can be paired once.",
                );
            }
            let label = r.text(&f("label"), s.label, 100);
            out.push(ScopeIn {
                odoo_location_ids: ids,
                netsuite_location_id: ns,
                expected_equal: s.expected_equal.unwrap_or(false),
                label,
            });
        }
        Some(out)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct StockCheckRequest {
    #[schema(value_type = Option<Uuid>)]
    pair_id: Option<String>,
}

impl Validate for StockCheckRequest {
    type Valid = Option<Uuid>;

    /// A missing or unreadable pair id is a 404 (contracts §11.8), decided by the service.
    fn validate(self, _: &mut Rules) -> Option<Option<Uuid>> {
        Some(self.pair_id.and_then(|p| Uuid::parse_str(p.trim()).ok()))
    }
}

#[derive(Serialize, ToSchema)]
pub struct StockCheckCreated {
    pub stock_check_id: Uuid,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StockCheckListQuery {
    /// WF-04 pair id.
    pub pair: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StockCheckGetQuery {
    /// Only lines with this result.
    pub result: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct StockCheckLine {
    pub item_label: String,
    pub scope_label: String,
    #[schema(required = true, example = "12")]
    pub odoo_qty: Option<String>,
    #[schema(required = true)]
    pub netsuite_qty: Option<String>,
    #[schema(required = true)]
    pub diff: Option<String>,
    #[schema(required = true)]
    pub odoo_fetched_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub netsuite_fetched_at: Option<DateTime<Utc>>,
    pub result: String,
    pub reasons: Vec<String>,
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One on-hand comparison of a pair; `counts` per line result.")]
pub struct StockCheck {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub definition: String,
    pub status: String,
    #[schema(required = true)]
    pub error_category: Option<String>,
    pub freshness_minutes: i32,
    pub counts: BTreeMap<String, i64>,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<StockCheckLine>>,
}
