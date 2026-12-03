//! WF-22 bodies (contracts §16.11 `ReturnProposal`). Quantities and amounts are exact decimal
//! strings (K25) as stored; nothing is computed here.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    modules::approvals::dto::{BlockedReason, ExecutionSummary, Person},
    workflows::{wf13_ic_bill::dto::MappedRef, wf15_item_onboard::dto::ItemGate},
};

/// Proposal statuses (`?status=`).
pub const STATUSES: [&str; 10] = [
    "draft",
    "blocked",
    "pending_approval",
    "approved",
    "executing",
    "done",
    "partially_done",
    "failed",
    "rejected",
    "superseded",
];

/// Most lines one return may hold.
const MAX_LINES: usize = 200;

/// One returned line of the invoice.
#[derive(Deserialize, ToSchema)]
pub struct ReturnLineInput {
    /// The invoice line: its id in the selling ERP, or the item's id or name on that invoice
    /// when exactly one line holds it.
    #[schema(example = "Maize 50kg", max_length = 200)]
    invoice_line_ext_id: Option<String>,
    /// Quantity coming back, above zero and at most what was invoiced and not yet returned.
    #[schema(value_type = Option<String>, example = "10")]
    qty: Option<Value>,
}

/// POST /workflows/returns.
#[derive(Deserialize, ToSchema)]
pub struct ReturnProposalInput {
    /// The entity that sold and invoiced (gets the credit note).
    sale_entity_id: Option<Uuid>,
    /// The entity whose stock takes the goods back (gets the return receipt).
    stock_entity_id: Option<Uuid>,
    /// The posted customer invoice: its id or number in the selling ERP.
    #[schema(example = "1042", max_length = 100)]
    invoice_ext_id: Option<String>,
    /// 1 to 200 lines.
    lines: Option<Vec<ReturnLineInput>>,
}

/// Validated create.
pub struct Create {
    pub sale_entity_id: Uuid,
    pub stock_entity_id: Uuid,
    pub invoice: String,
    pub refs: Vec<String>,
    pub qtys: Vec<Decimal>,
}

impl Validate for ReturnProposalInput {
    type Valid = Create;

    fn validate(self, r: &mut Rules) -> Option<Create> {
        if self.sale_entity_id.is_none() {
            r.missing("sale_entity_id");
        }
        if self.stock_entity_id.is_none() {
            r.missing("stock_entity_id");
        }
        r.check(
            "stock_entity_id",
            self.sale_entity_id.is_none() || self.sale_entity_id != self.stock_entity_id,
            "The stock entity must differ from the selling entity.",
        );
        let invoice = r.text("invoice_ext_id", self.invoice_ext_id, 100);
        let lines = self.lines.unwrap_or_default();
        r.check(
            "lines",
            (1..=MAX_LINES).contains(&lines.len()),
            "Give between 1 and 200 lines.",
        );
        let (mut refs, mut qtys) = (vec![], vec![]);
        for (i, l) in lines.into_iter().take(MAX_LINES).enumerate() {
            refs.push(r.text(
                &format!("lines.{i}.invoice_line_ext_id"),
                l.invoice_line_ext_id,
                200,
            ));
            let field = format!("lines.{i}.qty");
            let max = Decimal::from(1_000_000_000_000_i64);
            let q = r.decimal(&field, &l.qty.unwrap_or_default(), Decimal::ZERO, max);
            if q.is_some_and(|q| q.is_zero()) {
                r.add(&field, "The quantity must be above zero.");
            }
            qtys.push(q.unwrap_or_default());
        }
        Some(Create {
            sale_entity_id: self.sale_entity_id.unwrap_or_default(),
            stock_entity_id: self.stock_entity_id.unwrap_or_default(),
            invoice,
            refs,
            qtys,
        })
    }
}

/// POST …/{proposal}/submit: the caller repeats the two entities it saw (contracts §16.10 W-12).
#[derive(Deserialize, ToSchema)]
pub struct ReturnSubmitInput {
    /// The stock entity (return receipt) and the selling entity (credit note), in any order.
    target_entity_ids: Option<Vec<Uuid>>,
}

impl Validate for ReturnSubmitInput {
    type Valid = Vec<Uuid>;

    fn validate(self, r: &mut Rules) -> Option<Vec<Uuid>> {
        let Some(ids) = self.target_entity_ids else {
            r.missing("target_entity_ids");
            return None;
        };
        let mut seen = HashSet::new();
        r.check(
            "target_entity_ids",
            ids.len() == 2 && ids.iter().all(|i| seen.insert(*i)),
            "Name the stock entity and the selling entity.",
        );
        Some(ids)
    }
}

/// `?status=&page=&page_size=`.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReturnListQuery {
    /// One of the proposal statuses.
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

/// One returned invoice line. `item.target_id` is the item in the stock ERP (null while unmapped).
#[derive(Serialize, Deserialize, ToSchema)]
pub struct ReturnLine {
    pub invoice_line_ext_id: String,
    pub item: MappedRef,
    /// Unit as on the invoice.
    #[schema(required = true)]
    pub uom: Option<String>,
    #[schema(example = "10")]
    pub qty: String,
    /// Quantity on the invoice line.
    #[schema(required = true, example = "30")]
    pub invoiced_qty: Option<String>,
    /// Invoiced unit price as read.
    #[schema(required = true, example = "33.335")]
    pub price_unit: Option<String>,
    /// Credit for this line: `qty` × the invoiced unit price, rounded to the currency's decimals.
    #[schema(example = "333.35")]
    pub amount: String,
}

/// One of the two writes of a return.
#[derive(Serialize, ToSchema)]
pub struct ReturnStep {
    /// `return_receipt` (stock entity) or `credit_note` (selling entity).
    pub step: String,
    pub entity_id: Uuid,
    pub entity_label: String,
    /// `odoo`, `netsuite`, `erpnext`, `zoho_inventory` or `office`.
    pub provider: String,
    /// pending, waiting (the credit note, until the receipt is verified), executing, done,
    /// linked (the ERP already held the document), failed, or skipped (the receipt failed: no
    /// credit without goods).
    pub status: String,
    pub gate: ItemGate,
    #[schema(required = true)]
    pub execution: Option<ExecutionSummary>,
    /// The document in that ERP once made or linked.
    #[schema(required = true)]
    pub result_ext_id: Option<String>,
}

/// ReturnProposal (contracts §16.11).
#[derive(Serialize, ToSchema)]
#[schema(
    description = "One customer return: a return receipt in the stock entity's ERP and a credit note in the selling entity's ERP, under one approval."
)]
pub struct ReturnProposal {
    pub id: Uuid,
    pub sale_entity_id: Uuid,
    pub sale_entity_label: String,
    pub stock_entity_id: Uuid,
    pub stock_entity_label: String,
    pub invoice_ext_id: String,
    /// Invoice number as read.
    pub invoice_label: String,
    pub lines: Vec<ReturnLine>,
    pub currency_ref: String,
    /// Credit total (untaxed), the sum of the line amounts.
    #[schema(example = "413.60")]
    pub amount: String,
    /// draft, blocked, pending_approval, approved, executing, done, partially_done, failed,
    /// rejected, superseded.
    pub status: String,
    /// `unmapped` (entity `item`, the selling ERP's item id), `counterparty_not_set`,
    /// `connection_inactive`, `provider_not_supported`.
    pub blocked_reasons: Vec<BlockedReason>,
    #[schema(required = true)]
    pub approval_request_id: Option<Uuid>,
    pub requested_by: Person,
    /// Receipt first, then the credit note.
    pub steps: Vec<ReturnStep>,
    /// When the invoice was read.
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
