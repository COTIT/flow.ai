//! WF-16 request bodies. The proposal body is WF-13's `IcProposal` (contracts §16.11: one shape for
//! ic-bills and ic-orders); amounts are exact decimal strings (K25), never computed here.

use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    workflows::wf13_ic_bill::dto::Confirmation,
};

#[derive(Deserialize, ToSchema)]
pub struct IcOrderScanRequest {
    /// The `wf16_ic_order` pair whose buyer purchase orders are read now.
    #[schema(value_type = Option<Uuid>)]
    pair_id: Option<String>,
}

impl Validate for IcOrderScanRequest {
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

/// The seller-side submitter repeats the target entity and amount they saw; any difference is
/// refused (W-12).
#[derive(Deserialize, ToSchema)]
pub struct IcOrderSubmitRequest {
    /// The seller entity the draft sales order goes to.
    #[schema(value_type = Option<Uuid>)]
    target_entity_id: Option<String>,
    /// The purchase order's untaxed amount as shown.
    #[schema(example = "1160.50", max_length = 40)]
    amount: Option<String>,
}

impl Validate for IcOrderSubmitRequest {
    type Valid = Confirmation;

    fn validate(self, r: &mut Rules) -> Option<Confirmation> {
        let t = r.required("target_entity_id", self.target_entity_id);
        let id = t.as_deref().and_then(|s| Uuid::parse_str(s).ok());
        if t.is_some() && id.is_none() {
            r.add(
                "target_entity_id",
                "The target entity id must be a valid id.",
            );
        }
        let amount = r.text("amount", self.amount, 40);
        if !amount.is_empty() && amount.parse::<rust_decimal::Decimal>().is_err() {
            r.add("amount", "The amount must be a decimal number.");
        }
        Some(Confirmation {
            target_entity_id: id.unwrap_or_default(),
            amount,
        })
    }
}
