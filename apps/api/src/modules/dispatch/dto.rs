//! WF-08 bodies (contracts §14). Quantities are exact `numeric` rendered as strings (K25).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// Plan statuses (`dispatch_plans.status`).
pub const STATUSES: [&str; 8] = [
    "proposed",
    "pending_approval",
    "executing",
    "done",
    "failed",
    "rejected",
    "waiting",
    "superseded",
];

#[derive(Deserialize, ToSchema)]
pub struct DispatchCheckRequest {
    /// A dispatch pair (`wf08_dispatch`).
    #[schema(value_type = Uuid)]
    pub pair_id: Option<String>,
    /// The order number as the ERP shows it.
    #[schema(example = "S00042", max_length = 100)]
    pub order: Option<String>,
}

/// Valid check input.
pub struct Check {
    pub pair_id: Uuid,
    pub order: String,
}

impl Validate for DispatchCheckRequest {
    type Valid = Check;

    fn validate(self, r: &mut Rules) -> Option<Check> {
        let pair = r.required("pair_id", self.pair_id);
        let order = r.required("order", self.order).map(|o| o.trim().to_owned());
        let pair_id = pair.and_then(|p| match Uuid::parse_str(p.trim()) {
            Ok(id) => Some(id),
            Err(_) => {
                r.add("pair_id", "The pair must be a valid id.");
                None
            }
        });
        if let Some(o) = &order {
            r.check(
                "order",
                (1..=100).contains(&o.chars().count()),
                "The order must be 1 to 100 characters.",
            );
        }
        Some(Check {
            pair_id: pair_id?,
            order: order?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct DispatchSubmitRequest {
    /// One of the plan's `options`.
    #[schema(example = "split")]
    pub option: Option<String>,
}

impl Validate for DispatchSubmitRequest {
    type Valid = String;

    fn validate(self, r: &mut Rules) -> Option<String> {
        let o = r.required("option", self.option)?;
        r.check(
            "option",
            matches!(o.as_str(), "ship_all" | "split" | "wait"),
            "The selected option is invalid.",
        );
        Some(o)
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// Dispatch pair id.
    pub pair: Option<String>,
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct DispatchSummary {
    /// Sum over lines, product units.
    pub open_qty: String,
    pub ship_now_qty: String,
    pub backorder_qty: String,
    /// Latest expected date of a short line (Odoo forecast).
    #[schema(required = true)]
    pub expected_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub struct DispatchPlanLine {
    pub product_label: String,
    pub uom_label: String,
    pub open_qty: String,
    pub reserved_qty: String,
    pub free_now_qty: String,
    pub ship_now_qty: String,
    pub backorder_qty: String,
    #[schema(required = true)]
    pub expected_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub struct DispatchExecution {
    pub id: Uuid,
    pub status: String,
    #[schema(required = true)]
    pub reason: Option<String>,
    /// Readable; never a raw code.
    #[schema(required = true)]
    pub error_detail: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct DispatchWriteStep {
    /// `reserve`, `split` or `note`.
    pub step: String,
    /// `done`, `rejected`, `not_needed`, `ambiguous`; null while Odoo's answer is unknown.
    #[schema(required = true)]
    pub outcome: Option<String>,
    #[schema(required = true)]
    pub sent_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Can this order ship? One check of one order, with its options.")]
pub struct DispatchPlan {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub order_ref: String,
    pub order_name: String,
    /// The delivery that becomes the pick list.
    #[schema(required = true)]
    pub picking_name: Option<String>,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    #[schema(required = true)]
    pub promised_at: Option<DateTime<Utc>>,
    /// When Odoo was read.
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
    /// Workspace time zone for display.
    pub tz: String,
    pub options: Vec<String>,
    #[schema(required = true)]
    pub option: Option<String>,
    pub summary: DispatchSummary,
    /// Detail only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<DispatchPlanLine>>,
    #[schema(required = true)]
    pub approval_request_id: Option<Uuid>,
    #[schema(required = true)]
    pub execution: Option<DispatchExecution>,
    /// Detail only: Odoo calls of the latest attempt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<DispatchWriteStep>>,
    /// WF-17 group credit exposure of the order's customer; null when it is not a confirmed group
    /// customer. Informational: never blocks the plan.
    #[schema(required = true)]
    pub credit: Option<crate::workflows::wf17_credit_exposure::dto::CreditLine>,
    /// `{pick_list_name, backorder_name?, note_posted?}` once done.
    #[schema(value_type = Option<Object>, required = true)]
    pub result: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
