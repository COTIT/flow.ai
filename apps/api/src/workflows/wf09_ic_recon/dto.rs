//! WF-09 bodies (contracts §16.11 `IcReconRun`). Amounts are decimal strings computed in SQL.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// Line results, in display order of the counts.
pub const RESULTS: [&str; 5] = [
    "matched",
    "timing",
    "unmatched",
    "currency_differs",
    "unverifiable",
];

#[derive(Deserialize, ToSchema)]
pub struct IcReconRunRequest {
    /// Entity A (its books are side `a`).
    #[schema(value_type = Uuid)]
    entity_id: Option<String>,
    /// Entity B (side `b`).
    #[schema(value_type = Uuid)]
    counterparty_entity_id: Option<String>,
    /// Last day of the period, `YYYY-MM-DD`.
    #[schema(value_type = String, format = Date)]
    period_end: Option<String>,
}

/// Valid run request.
pub struct RunInput {
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub period_end: NaiveDate,
}

impl Validate for IcReconRunRequest {
    type Valid = RunInput;

    fn validate(self, r: &mut Rules) -> Option<RunInput> {
        let mut id = |f: &str, v: Option<String>| {
            r.required(f, v).and_then(|s| {
                Uuid::parse_str(&s)
                    .map_err(|_| r.add(f, "The entity must be a valid id."))
                    .ok()
            })
        };
        let a = id("entity_id", self.entity_id);
        let b = id("counterparty_entity_id", self.counterparty_entity_id);
        if let (Some(a), Some(b)) = (a, b) {
            r.check(
                "counterparty_entity_id",
                a != b,
                "The counterparty must be another entity.",
            );
        }
        let end = r.required("period_end", self.period_end).and_then(|s| {
            NaiveDate::parse_from_str(&s, "%Y-%m-%d")
                .map_err(|_| r.add("period_end", "The period end must be a date (YYYY-MM-DD)."))
                .ok()
        });
        Some(RunInput {
            entity_id: a?,
            counterparty_entity_id: b?,
            period_end: end?,
        })
    }
}

#[derive(Serialize, ToSchema)]
pub struct IcReconRunCreated {
    pub group_run_id: Uuid,
}

/// Net per currency: side a, side b and their difference (a + b; zero when the books agree).
#[derive(Serialize, ToSchema)]
pub struct IcReconNet {
    pub currency_ref: String,
    #[schema(example = "41200.00")]
    pub side_a: String,
    #[schema(example = "-39950.00")]
    pub side_b: String,
    #[schema(example = "1250.00")]
    pub difference: String,
}

#[derive(Serialize, ToSchema, Default)]
pub struct IcReconCounts {
    pub matched: i64,
    pub timing: i64,
    pub unmatched: i64,
    pub currency_differs: i64,
    pub unverifiable: i64,
}

#[derive(Serialize, ToSchema)]
pub struct IcReconLine {
    /// `a` or `b`.
    pub side: String,
    pub record_id: Uuid,
    pub ext_id: String,
    #[schema(required = true)]
    pub label: Option<String>,
    #[schema(required = true)]
    pub doc_date: Option<NaiveDate>,
    pub currency_ref: String,
    pub amount: String,
    #[schema(required = true)]
    pub r#ref: Option<String>,
    /// `matched`, `timing`, `unmatched`, `currency_differs` or `unverifiable`.
    pub result: String,
    #[schema(required = true)]
    pub match_no: Option<i32>,
    /// The review case on this line, if one was opened.
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One intercompany reconciliation (WF-09); shown while running too.")]
pub struct IcReconRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub period_end: NaiveDate,
    pub window_days: i16,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    pub net: Vec<IcReconNet>,
    pub counts: IcReconCounts,
    /// Up to 1000 lines, differences first.
    pub lines: Vec<IcReconLine>,
}

#[derive(Serialize, ToSchema)]
pub struct IcReconRunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub period_end: NaiveDate,
    pub created_at: DateTime<Utc>,
}

/// `?result=` filter of a run's lines.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IcReconRunQuery {
    /// One of `matched`, `timing`, `unmatched`, `currency_differs`, `unverifiable`.
    pub result: Option<String>,
}
