//! WF-11 bodies (contracts §16.11 `CustomerView`). Amounts are decimal strings from SQL.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::{group_runs::GroupRunSource, parties::dto::Party},
};

/// Longest window one view may ask for.
pub const MAX_DAYS: i64 = 366;

#[derive(Deserialize, ToSchema)]
#[schema(as = CustomerViewRunInput)]
pub struct RunInput {
    #[schema(value_type = String, format = Uuid)]
    pub party_id: Option<String>,
    #[schema(value_type = String, format = Date, example = "2026-11-01")]
    pub date_from: Option<String>,
    #[schema(value_type = String, format = Date, example = "2026-11-30")]
    pub date_to: Option<String>,
}

/// Valid run request.
pub struct NewRun {
    pub party_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

fn date(r: &mut Rules, field: &str, v: Option<String>) -> Option<NaiveDate> {
    let v = r.required(field, v)?;
    let d = NaiveDate::parse_from_str(v.trim(), "%Y-%m-%d").ok();
    r.check(
        field,
        d.is_some(),
        format!(
            "The {} must be a date (YYYY-MM-DD).",
            field.replace('_', " ")
        ),
    );
    d
}

impl Validate for RunInput {
    type Valid = NewRun;

    fn validate(self, r: &mut Rules) -> Option<NewRun> {
        let raw = r.required("party_id", self.party_id);
        let party_id = crate::http::list::id(r, "party_id", raw.as_deref());
        let from = date(r, "date_from", self.date_from);
        let to = date(r, "date_to", self.date_to);
        if let (Some(f), Some(t)) = (from, to) {
            r.check(
                "date_to",
                t >= f,
                "The end date must be on or after the start date.",
            );
            r.check(
                "date_to",
                (t - f).num_days() < MAX_DAYS,
                "Ask for at most 366 days at a time.",
            );
        }
        Some(NewRun {
            party_id: party_id?,
            from: from?,
            to: to?,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(as = CustomerViewRunCreated, description = "The customer-view run answering this question.")]
pub struct RunCreated {
    pub group_run_id: Uuid,
}

/// Sum per entity, currency and document kind.
#[derive(Serialize, ToSchema, Debug)]
#[schema(as = CustomerViewTotal)]
pub struct Total {
    pub entity_id: Uuid,
    #[schema(required = true)]
    pub currency_ref: Option<String>,
    #[schema(example = "invoice")]
    pub kind: String,
    /// Null when the ERP gives no amount (e.g. Odoo deliveries).
    #[schema(required = true, example = "1160.50")]
    pub amount: Option<String>,
    pub count: i64,
}

/// One document in the timeline.
#[derive(Serialize, ToSchema, Debug)]
#[schema(as = CustomerViewLine)]
pub struct Line {
    pub entity_id: Uuid,
    pub kind: String,
    pub record_id: Uuid,
    pub ext_id: String,
    pub label: String,
    #[schema(required = true)]
    pub doc_date: Option<NaiveDate>,
    #[schema(required = true)]
    pub state: Option<String>,
    #[schema(required = true)]
    pub currency_ref: Option<String>,
    #[schema(required = true)]
    pub amount: Option<String>,
    /// Deep link into the ERP, when known.
    #[schema(required = true)]
    pub link: Option<String>,
}

/// What we shipped and billed to one group customer across entities.
#[derive(Serialize, ToSchema)]
pub struct CustomerView {
    pub group_run_id: Uuid,
    #[schema(example = "succeeded")]
    pub status: String,
    pub party: Party,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub sources: Vec<GroupRunSource>,
    pub totals: Vec<Total>,
    pub timeline: Vec<Line>,
}

/// One past view (Office history).
#[derive(Serialize, ToSchema)]
#[schema(as = CustomerViewRunSummary)]
pub struct RunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    pub party_id: Uuid,
    pub party_label: String,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RunsQuery {
    #[param(value_type = Option<i64>)]
    pub page: Option<String>,
    #[param(value_type = Option<i64>)]
    pub page_size: Option<String>,
}
