//! Cross-report request and response shapes (contracts §11.9). Amounts are decimal strings
//! computed in SQL.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    workflows::wf05_report::{FULFILLED, RFQ_VS_PO, SHIPPED},
};

/// One report template.
#[derive(Serialize, ToSchema)]
pub struct ReportTemplate {
    /// `fulfilled_without_invoice`, `rfq_vs_po` (Odoo + NetSuite pairs) or `shipped_not_invoiced`
    /// (Zoho Inventory pairs).
    pub key: &'static str,
    pub title: &'static str,
    /// Accepted params (`date_from`, `date_to`).
    pub params: Vec<&'static str>,
}

/// Longest date range of one run.
pub const MAX_DAYS: i64 = 366;

/// Every template takes a date range and nothing else.
pub const PARAMS: [&str; 2] = ["date_from", "date_to"];

/// The templates.
pub fn templates() -> Vec<ReportTemplate> {
    vec![
        ReportTemplate {
            key: FULFILLED,
            title: "Deliveries without a NetSuite invoice",
            params: PARAMS.to_vec(),
        },
        ReportTemplate {
            key: RFQ_VS_PO,
            title: "Odoo RFQs changed in the window vs NetSuite purchase orders",
            params: PARAMS.to_vec(),
        },
        ReportTemplate {
            key: SHIPPED,
            title: "Zoho sales order lines shipped but not invoiced",
            params: PARAMS.to_vec(),
        },
    ]
}

fn template(r: &mut Rules, v: Option<String>) -> Option<String> {
    let v = r.required("template_key", v)?;
    let ok = [FULFILLED, RFQ_VS_PO, SHIPPED].contains(&v.as_str());
    r.check("template_key", ok, "The selected template key is invalid.");
    ok.then_some(v)
}

fn uuid(r: &mut Rules, field: &str, v: Option<String>) -> Option<Uuid> {
    let v = r.required(field, v)?;
    let id = Uuid::parse_str(v.trim()).ok();
    r.check(
        field,
        id.is_some(),
        format!("The {field} must be a valid UUID."),
    );
    id
}

fn date(r: &mut Rules, field: &str, v: Option<&Value>) -> Option<NaiveDate> {
    let Some(v) = v else {
        r.missing(field);
        return None;
    };
    let d = v
        .as_str()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    r.check(
        field,
        d.is_some(),
        format!("The {field} must be a date (yyyy-mm-dd)."),
    );
    d
}

/// A date range: `date_from <= date_to`.
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// Dates from `params`; any other key fails on `params` (Verzo cannot pass raw filters).
fn range(r: &mut Rules, params: &BTreeMap<String, Value>) -> Option<Range> {
    let extra: Vec<&str> = params
        .keys()
        .map(String::as_str)
        .filter(|k| !PARAMS.contains(k))
        .collect();
    r.check(
        "params",
        extra.is_empty(),
        format!(
            "Only date_from and date_to are accepted, not {}.",
            extra.join(", ")
        ),
    );
    let from = date(r, "date_from", params.get("date_from"));
    let to = date(r, "date_to", params.get("date_to"));
    let (from, to) = (from?, to?);
    r.check(
        "date_to",
        from <= to,
        "The date_to must be on or after date_from.",
    );
    r.check(
        "date_to",
        (to - from).num_days() < MAX_DAYS,
        format!("A report covers at most {MAX_DAYS} days."),
    );
    let years = 2000..=2100;
    r.check(
        "date_from",
        years.contains(&from.year()) && years.contains(&to.year()),
        "Dates must fall between the years 2000 and 2100.",
    );
    Some(Range { from, to })
}

/// POST runs body.
#[derive(Deserialize, ToSchema)]
pub struct RunCreateRequest {
    template_key: Option<String>,
    pair_id: Option<String>,
    /// yyyy-mm-dd, workspace time zone.
    #[schema(value_type = Option<String>)]
    date_from: Option<Value>,
    #[schema(value_type = Option<String>)]
    date_to: Option<Value>,
    /// Any other key is refused on `params`.
    #[serde(flatten)]
    #[schema(ignore)]
    extra: BTreeMap<String, Value>,
}

/// Valid run request.
pub struct RunInput {
    pub template_key: String,
    pub pair_id: Uuid,
    pub range: Range,
}

impl Validate for RunCreateRequest {
    type Valid = RunInput;

    fn validate(self, r: &mut Rules) -> Option<RunInput> {
        let template_key = template(r, self.template_key);
        let pair_id = uuid(r, "pair_id", self.pair_id);
        let mut params = self.extra;
        for (k, v) in [("date_from", self.date_from), ("date_to", self.date_to)] {
            if let Some(v) = v {
                params.insert(k.into(), v);
            }
        }
        let range = range(r, &params);
        Some(RunInput {
            template_key: template_key?,
            pair_id: pair_id?,
            range: range?,
        })
    }
}

/// POST definitions body.
#[derive(Deserialize, ToSchema)]
pub struct DefinitionCreateRequest {
    template_key: Option<String>,
    pair_id: Option<String>,
    /// `{"date_from","date_to"}`; any other key is refused.
    #[schema(value_type = Option<Object>)]
    params: Option<Value>,
    /// Saved definitions feed the `cross_erp_exceptions` email.
    saved: Option<bool>,
    #[serde(flatten)]
    #[schema(ignore)]
    extra: BTreeMap<String, Value>,
}

/// Valid definition.
pub struct DefinitionInput {
    pub template_key: String,
    pub pair_id: Uuid,
    pub range: Range,
    pub saved: bool,
}

impl Validate for DefinitionCreateRequest {
    type Valid = DefinitionInput;

    fn validate(self, r: &mut Rules) -> Option<DefinitionInput> {
        let template_key = template(r, self.template_key);
        let pair_id = uuid(r, "pair_id", self.pair_id);
        r.check(
            "params",
            self.extra.is_empty(),
            "Only template_key, pair_id, params and saved are accepted.",
        );
        let params: BTreeMap<String, Value> = match self.params {
            Some(Value::Object(m)) => m.into_iter().collect(),
            Some(_) => {
                r.add("params", "The params must be an object.");
                BTreeMap::new()
            }
            None => BTreeMap::new(),
        };
        let range = range(r, &params);
        Some(DefinitionInput {
            template_key: template_key?,
            pair_id: pair_id?,
            range: range?,
            saved: self.saved.unwrap_or(false),
        })
    }
}

/// GET run query.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RunQuery {
    /// matched, unmatched or ambiguous.
    pub match_state: Option<String>,
    #[param(value_type = Option<i64>)]
    pub page: Option<String>,
    #[param(value_type = Option<i64>)]
    pub page_size: Option<String>,
}

/// One total: sum and count per currency and match state, summed in SQL at read time.
#[derive(Serialize, ToSchema, Debug)]
pub struct Total {
    pub currency_ref: Option<String>,
    pub match_state: String,
    /// Decimal string; null when no row of the group has an amount.
    pub amount: Option<String>,
    pub count: i64,
}

/// Rows per match state.
#[derive(Serialize, ToSchema, Debug, Default)]
pub struct Counts {
    pub matched: i64,
    pub unmatched: i64,
    pub ambiguous: i64,
}

/// The record a row starts from.
#[derive(Serialize, ToSchema, Debug)]
pub struct LeftRef {
    pub record_id: Uuid,
    pub kind: String,
    pub ext_id: String,
    pub label: String,
    pub doc_date: Option<NaiveDate>,
    pub event_at: Option<DateTime<Utc>>,
}

/// A record a row matched.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct RightRef {
    pub record_id: Uuid,
    pub kind: String,
    pub ext_id: String,
    pub label: String,
}

/// One report row.
#[derive(Serialize, ToSchema, Debug)]
pub struct RowOut {
    pub left: LeftRef,
    pub right: Vec<RightRef>,
    pub match_state: String,
    pub currency_ref: Option<String>,
    /// Odoo amount (operational, D-52); decimal string.
    pub amount: Option<String>,
}

/// A report run with totals, counts and one page of rows.
#[derive(Serialize, ToSchema, Debug)]
pub struct ReportRun {
    pub id: Uuid,
    pub template_key: String,
    pub pair_id: Uuid,
    /// queued, running, succeeded, partial or failed.
    pub status: String,
    /// row_ceiling or page_limit when `partial`.
    pub partial_reason: Option<String>,
    /// transient, authorization, data, conflict, missing or unknown_outcome when `failed`.
    pub error_category: Option<String>,
    pub tz: String,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    /// Oldest read time of the two snapshots.
    pub as_of: Option<DateTime<Utc>>,
    pub totals: Vec<Total>,
    pub counts: Counts,
    pub rows: Vec<RowOut>,
}

/// 202 answer of POST runs.
#[derive(Serialize, ToSchema)]
pub struct RunCreated {
    pub report_run_id: Uuid,
}

/// 201 answer of POST definitions.
#[derive(Serialize, ToSchema)]
pub struct DefinitionCreated {
    pub report_definition_id: Uuid,
}

/// Who saved a definition.
#[derive(Serialize, ToSchema, Debug)]
pub struct Creator {
    pub user_id: Uuid,
    pub name: String,
}

/// A saved or one-off definition.
#[derive(Serialize, ToSchema, Debug)]
pub struct ReportDefinition {
    pub id: Uuid,
    pub template_key: String,
    pub pair_id: Uuid,
    #[schema(value_type = Object)]
    pub params: Value,
    pub saved: bool,
    pub created_by: Option<Creator>,
    pub created_at: DateTime<Utc>,
}
