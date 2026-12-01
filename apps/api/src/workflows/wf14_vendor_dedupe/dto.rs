//! WF-14 bodies (contracts §16.11 `VendorDedupeRun`). Amounts are decimal strings from SQL; bank
//! values never appear (Y7).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// POST body: empty (every entity of the workspace is read).
#[derive(Deserialize, ToSchema)]
pub struct VendorDedupeRunRequest {}

impl Validate for VendorDedupeRunRequest {
    type Valid = ();

    fn validate(self, _: &mut Rules) -> Option<()> {
        Some(())
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The vendor dedupe run answering this request.")]
pub struct VendorDedupeRunCreated {
    pub group_run_id: Uuid,
}

/// One bill of a duplicate candidate.
#[derive(Serialize, ToSchema)]
pub struct VendorDedupeBill {
    pub entity_id: Uuid,
    pub record_id: Uuid,
    pub ext_id: String,
    pub label: String,
    /// State as the ERP reports it.
    #[schema(required = true)]
    pub state: Option<String>,
}

/// Same group vendor, vendor invoice number, currency and amount in two or more entities.
#[derive(Serialize, ToSchema)]
pub struct VendorDedupeCandidate {
    pub vendor_party_id: Uuid,
    pub vendor_label: String,
    /// Vendor invoice number, upper case, without spaces, dots and dashes.
    #[schema(example = "INV778")]
    pub normalized_ref: String,
    pub currency_ref: String,
    #[schema(example = "1500.00")]
    pub amount: String,
    pub bills: Vec<VendorDedupeBill>,
    /// The review case of this duplicate (latest), if one was opened.
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One group vendor check (WF-14); shown while running too.")]
pub struct VendorDedupeRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    /// Vendor links suggested (same tax id or bank details) and waiting for a person.
    pub suggested_links: i64,
    /// Up to 500 possible duplicate bills.
    pub candidates: Vec<VendorDedupeCandidate>,
}

#[derive(Serialize, ToSchema)]
pub struct VendorDedupeRunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    /// Possible duplicate bills found.
    pub candidates: i64,
    pub created_at: DateTime<Utc>,
}
