//! WF-02 bodies (contracts §11.6): match summaries and details, review cases, decide, tolerances.
//! Quantities and amounts are exact `numeric` rendered as strings (K25).

use std::str::FromStr;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// Match results, worst first.
pub const RESULTS: [&str; 6] = [
    "unverifiable",
    "mismatch",
    "awaiting_receipt",
    "awaiting_bill",
    "within_tolerance",
    "matched",
];
pub const CASE_STATUSES: [&str; 5] = [
    "open",
    "awaiting_correction",
    "accepted",
    "resolved_verified",
    "superseded",
];
pub const CASE_KEYS: [&str; 9] = [
    "wf02_match",
    "wf04_stock",
    "wf09_ic_recon",
    "wf10_in_transit",
    "wf14_vendor_dedupe",
    "wf18_bank_change",
    "wf19_access_review",
    "wf20_group_ar",
    "wf21_fx_rates",
];
const REASON_MAX: usize = 2000;
const MAX_TOLERANCES: usize = 50;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MatchListQuery {
    /// WF-02 pair id.
    pub pair: Option<String>,
    /// Worst line result of the PO's latest run.
    pub result: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CaseListQuery {
    /// One of the review case workflow keys (`wf02_match`, `wf04_stock`, … `wf20_group_ar`).
    pub workflow_key: Option<String>,
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Latest comparison of one PO.")]
pub struct MatchSummary {
    pub po_ref: String,
    pub pair_id: Uuid,
    #[schema(required = true)]
    pub po_name: Option<String>,
    pub currency_ref: String,
    pub worst_result: String,
    pub open_cases: i64,
    pub as_of: DateTime<Utc>,
    pub run_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct MatchSource {
    pub record_id: Uuid,
    pub kind: String,
    pub ext_id: String,
    pub label: String,
}

#[derive(Serialize, ToSchema)]
pub struct MatchLine {
    pub po_line_ref: String,
    #[schema(required = true)]
    pub product_label: Option<String>,
    #[schema(required = true)]
    pub uom_label: Option<String>,
    pub control: String,
    pub ordered_qty: String,
    pub received_qty: String,
    pub billed_qty: String,
    #[schema(required = true)]
    pub ordered_amount: Option<String>,
    #[schema(required = true)]
    pub billed_amount: Option<String>,
    pub draft_billed: bool,
    pub result: String,
    pub reasons: Vec<String>,
    pub sources: Vec<MatchSource>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Latest comparison of one PO with its lines; payment state is Odoo's own, read-only."
)]
pub struct MatchDetail {
    pub po_ref: String,
    pub pair_id: Uuid,
    #[schema(required = true)]
    pub po_name: Option<String>,
    pub currency_ref: String,
    pub worst_result: String,
    pub open_cases: i64,
    pub as_of: DateTime<Utc>,
    pub run_id: Uuid,
    pub lines: Vec<MatchLine>,
    #[schema(required = true)]
    pub payment_state: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct CaseActor {
    pub user_id: Uuid,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct CaseDecision {
    pub decision: String,
    pub actor_kind: String,
    #[schema(required = true)]
    pub actor: Option<CaseActor>,
    #[schema(required = true)]
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One thing a person must look at (X3).")]
pub struct ReviewCase {
    pub id: Uuid,
    pub workflow_key: String,
    /// Wave-1 anchor; null for wave-2 cases (contracts §16.6).
    #[schema(required = true)]
    pub pair_id: Option<Uuid>,
    /// Wave-2 anchor: the group run that opened the case; null for wave-1 cases.
    #[schema(required = true)]
    pub group_run_id: Option<Uuid>,
    /// Wave-2: the entity whose books hold the subject; null for wave-1 cases.
    #[schema(required = true)]
    pub entity_id: Option<Uuid>,
    pub subject_ref: String,
    pub reason: String,
    pub status: String,
    pub read_run_id: Uuid,
    pub as_of: DateTime<Utc>,
    /// `{"record_ids":[uuid], "summary":"readable"}`
    #[schema(value_type = Object)]
    pub evidence: Value,
    pub decisions: Vec<CaseDecision>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// What the case is about in words: `P00042 · Honey 500g` (WF-02), `Main WH · Honey` (WF-04) or
    /// `HQ Ltd · INV/2026/0042` (WF-09).
    #[schema(required = true)]
    pub title: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct CaseDecideRequest {
    /// `accept` or `request_correction`.
    decision: Option<String>,
    /// Why, in the person's own words.
    #[schema(max_length = 2000)]
    reason: Option<String>,
    /// The case's `read_run_id` exactly as listed: the check the person saw.
    #[schema(value_type = Option<Uuid>)]
    snapshot_seen: Option<String>,
}

/// Valid decide body.
pub struct Decide {
    pub decision: String,
    pub reason: String,
    pub snapshot_seen: Uuid,
}

impl Validate for CaseDecideRequest {
    type Valid = Decide;

    fn validate(self, r: &mut Rules) -> Option<Decide> {
        let decision = r.required("decision", self.decision).unwrap_or_default();
        if !decision.is_empty() {
            r.check(
                "decision",
                matches!(decision.as_str(), "accept" | "request_correction"),
                "The decision must be accept or request_correction.",
            );
        }
        let reason = r.text("reason", self.reason, REASON_MAX);
        let seen = r.required("snapshot_seen", self.snapshot_seen);
        let snapshot_seen = seen.as_deref().and_then(|s| Uuid::parse_str(s).ok());
        if seen.is_some() && snapshot_seen.is_none() {
            r.add("snapshot_seen", "The snapshot seen must be a valid id.");
        }
        Some(Decide {
            decision,
            reason,
            snapshot_seen: snapshot_seen.unwrap_or_default(),
        })
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(description = "Tolerance per currency; no row = exact (D-24).")]
pub struct Tolerance {
    #[schema(example = "EUR")]
    pub currency_ref: String,
    #[schema(example = "2")]
    pub qty_pct: String,
    #[schema(example = "0")]
    pub qty_abs: String,
    #[schema(example = "0")]
    pub amount_pct: String,
    pub amount_abs_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct TolerancesRequest {
    tolerances: Option<Vec<ToleranceInput>>,
}

#[derive(Deserialize, ToSchema)]
pub struct ToleranceInput {
    currency_ref: Option<String>,
    qty_pct: Option<String>,
    qty_abs: Option<String>,
    amount_pct: Option<String>,
    amount_abs_minor: Option<i64>,
}

/// Non-negative exact decimal text; Rust only parses, SQL stores it as `numeric`.
fn non_negative(r: &mut Rules, field: &str, v: Option<String>) -> String {
    let v = v.unwrap_or_else(|| "0".into());
    let ok = v.len() <= 40 && Decimal::from_str(v.trim()).is_ok_and(|d| !d.is_sign_negative());
    r.check(
        field,
        ok,
        format!("The {field} must be a number of zero or more."),
    );
    v.trim().to_owned()
}

impl Validate for TolerancesRequest {
    type Valid = Vec<Tolerance>;

    fn validate(self, r: &mut Rules) -> Option<Vec<Tolerance>> {
        let Some(list) = self.tolerances else {
            r.missing("tolerances");
            return None;
        };
        r.check(
            "tolerances",
            list.len() <= MAX_TOLERANCES,
            format!("At most {MAX_TOLERANCES} tolerances."),
        );
        let mut out: Vec<Tolerance> = Vec::with_capacity(list.len());
        for (i, t) in list.into_iter().enumerate() {
            let f = |k: &str| format!("tolerances.{i}.{k}");
            let currency_ref = r.text(&f("currency_ref"), t.currency_ref, 64);
            if out.iter().any(|o| o.currency_ref == currency_ref) {
                r.add(&f("currency_ref"), "Each currency can have one tolerance.");
            }
            let amount_abs_minor = t.amount_abs_minor.unwrap_or(0);
            r.check(
                &f("amount_abs_minor"),
                amount_abs_minor >= 0,
                "The amount abs minor must be zero or more.",
            );
            out.push(Tolerance {
                currency_ref,
                qty_pct: non_negative(r, &f("qty_pct"), t.qty_pct),
                qty_abs: non_negative(r, &f("qty_abs"), t.qty_abs),
                amount_pct: non_negative(r, &f("amount_pct"), t.amount_pct),
                amount_abs_minor,
            });
        }
        Some(out)
    }
}
