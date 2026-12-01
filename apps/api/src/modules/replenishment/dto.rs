//! WF-06 bodies (contracts §11.10). Quantities and money are exact `numeric` rendered as strings
//! (K25); the estimate is rounded in SQL.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    modules::approvals::dto::ExecutionSummary,
};

pub const STATUSES: [&str; 9] = [
    "draft",
    "blocked",
    "pending_approval",
    "approved",
    "rejected",
    "executing",
    "done",
    "superseded",
    "failed",
];
const REASON_MAX: usize = 2000;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// WF-06 pair id.
    pub pair: Option<String>,
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The Odoo figures the quantity comes from, as read (decimal strings).")]
pub struct Rationale {
    #[schema(required = true)]
    pub min: Option<String>,
    #[schema(required = true)]
    pub max: Option<String>,
    #[schema(required = true)]
    pub forecast: Option<String>,
    /// Open request-for-quotation quantity of the product (all locations).
    #[schema(required = true)]
    pub in_progress: Option<String>,
    #[schema(required = true)]
    pub qty_to_order: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "One replenishment proposal for a reorder rule (Odoo, Sayla Office or Zoho Inventory)."
)]
pub struct ReplenishProposal {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    /// Provider of the pair's source connection (`odoo`, `office`, `zoho_inventory`): the system
    /// the reorder rule lives in, for the screen's wording.
    #[schema(example = "odoo")]
    pub source_provider: String,
    pub product_label: String,
    pub location_label: String,
    #[schema(required = true)]
    pub supplier_label: Option<String>,
    #[schema(example = "5.00000000")]
    pub qty: String,
    pub uom_label: String,
    /// Vendor price, unrounded, in `currency_ref`.
    #[schema(required = true, example = "1.335")]
    pub unit_price: Option<String>,
    #[schema(required = true)]
    pub currency_ref: Option<String>,
    /// Estimate: `unit_price × qty` rounded to the currency's decimals in SQL.
    #[schema(required = true, example = "4.01")]
    pub est_cost: Option<String>,
    pub rationale: Rationale,
    /// NetSuite `quantityOnOrder` of the mapped item, all locations; null = not checked.
    #[schema(required = true)]
    pub netsuite_on_order: Option<String>,
    /// Reason given when the on-order hint was acknowledged.
    #[schema(required = true)]
    pub acknowledged_reason: Option<String>,
    /// When Odoo was read for this proposal.
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub approval_request_id: Option<Uuid>,
    #[schema(required = true)]
    pub execution: Option<ExecutionSummary>,
    #[schema(required = true)]
    pub result_rfq_ref: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct ReplenishScanRequest {
    /// The `wf06_replenish` pair whose Odoo reorder rules are read now.
    #[schema(value_type = Option<Uuid>)]
    pair_id: Option<String>,
}

impl Validate for ReplenishScanRequest {
    type Valid = Uuid;

    fn validate(self, r: &mut Rules) -> Option<Uuid> {
        let v = r.required("pair_id", self.pair_id);
        let id = v.as_deref().and_then(|s| Uuid::parse_str(s).ok());
        if v.is_some() && id.is_none() {
            r.add("pair_id", "The pair id must be a valid id.");
        }
        Some(id.unwrap_or_default())
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AcknowledgeRequest {
    /// Why ordering is right although NetSuite shows stock on order.
    #[schema(max_length = 2000)]
    reason: Option<String>,
}

impl Validate for AcknowledgeRequest {
    type Valid = String;

    fn validate(self, r: &mut Rules) -> Option<String> {
        Some(r.text("reason", self.reason, REASON_MAX))
    }
}

#[derive(Serialize, ToSchema)]
pub struct ProposalSubmitted {
    pub approval_request_id: Uuid,
}
