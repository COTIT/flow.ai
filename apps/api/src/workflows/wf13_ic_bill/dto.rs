//! WF-13 bodies (contracts §16.11 `IcProposal`). Amounts and quantities are exact decimal strings
//! (K25) as stored; nothing is computed here.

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
    "executing",
    "done",
    "failed",
    "rejected",
    "superseded",
];

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

/// A source id and its mapped target id (null while unmapped).
#[derive(Serialize, Deserialize, ToSchema, Default)]
pub struct MappedRef {
    #[schema(required = true)]
    pub source_id: Option<String>,
    #[schema(required = true)]
    pub target_id: Option<String>,
    /// Line text as read (items only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One invoice line and the bill line it becomes.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct IcLine {
    pub source_line_ext_id: String,
    pub item: MappedRef,
    pub uom: MappedRef,
    pub account: MappedRef,
    #[schema(required = true, example = "10")]
    pub qty: Option<String>,
    #[schema(required = true, example = "100.00")]
    pub price_unit: Option<String>,
    #[schema(required = true, example = "1000.00")]
    pub subtotal: Option<String>,
}

/// Why a proposal cannot be sent for approval yet.
#[derive(Serialize, ToSchema)]
#[schema(as = IcBlockedReason)]
pub struct BlockedReason {
    /// `unmapped`, `credit_note`, `amount_not_exact`, `counterparty_not_set`, `currency_not_allowed`.
    pub code: String,
    /// For `unmapped`: `item`, `uom`, `account` or `currency`.
    #[schema(required = true)]
    pub entity: Option<String>,
    #[schema(required = true)]
    pub source_id: Option<String>,
}

impl BlockedReason {
    /// `unmapped:item:3` → code, entity, source id.
    pub fn parse(s: &str) -> Self {
        let mut it = s.splitn(3, ':');
        let code = it.next().unwrap_or_default().to_owned();
        let entity = it.next().map(str::to_owned);
        let source_id = it.next().filter(|x| !x.is_empty()).map(str::to_owned);
        Self {
            code,
            entity,
            source_id,
        }
    }
}

/// The live gate a target's writes wait for.
#[derive(Serialize, ToSchema)]
#[schema(as = IcGate)]
pub struct Gate {
    #[schema(example = "W2-L7")]
    pub id: String,
    pub passed: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "One intercompany invoice and the draft bill Sayla proposes in the other entity."
)]
pub struct IcProposal {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub source_entity_id: Uuid,
    pub target_entity_id: Uuid,
    pub source_record_ext_id: String,
    /// Invoice number as read.
    #[schema(required = true)]
    pub source_label: Option<String>,
    /// Provider of the bill side (`netsuite`, `erpnext`, `zoho_inventory`, `odoo`, `office`).
    pub target_provider: String,
    pub status: String,
    pub blocked_reasons: Vec<BlockedReason>,
    pub lines: Vec<IcLine>,
    pub currency_ref: String,
    /// Untaxed invoice total, copied exactly.
    #[schema(example = "1160.50")]
    pub amount: String,
    /// Odoo (`W2-L5`) and Sayla Office (`office_native`) targets never pass here: Sayla shows
    /// the lines to key by hand.
    pub gate: Gate,
    #[schema(required = true)]
    pub approval_request_id: Option<Uuid>,
    #[schema(required = true)]
    pub execution: Option<ExecutionSummary>,
    /// The draft bill's id in the target ERP.
    #[schema(required = true)]
    pub result_ext_id: Option<String>,
    /// When the source invoice was read.
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct IcBillScanRequest {
    /// The `wf13_ic_bill` pair whose invoices are read now.
    #[schema(value_type = Option<Uuid>)]
    pair_id: Option<String>,
}

impl Validate for IcBillScanRequest {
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

/// The submitter repeats what they saw; any difference is refused (W-12).
#[derive(Deserialize, ToSchema)]
pub struct IcBillSubmitRequest {
    #[schema(value_type = Option<Uuid>)]
    target_entity_id: Option<String>,
    /// The proposal's amount as shown.
    #[schema(example = "1160.50", max_length = 40)]
    amount: Option<String>,
}

/// Confirmed target and amount text.
pub struct Confirmation {
    pub target_entity_id: Uuid,
    pub amount: String,
}

impl Validate for IcBillSubmitRequest {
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
        let decimal = amount.parse::<rust_decimal::Decimal>().is_ok();
        if !amount.is_empty() && !decimal {
            r.add("amount", "The amount must be a decimal number.");
        }
        Some(Confirmation {
            target_entity_id: id.unwrap_or_default(),
            amount,
        })
    }
}
