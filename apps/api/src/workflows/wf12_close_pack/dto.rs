//! WF-12 bodies (contracts §16.11 `ClosePack`). Amounts are decimal strings computed in SQL.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// Screen and voice label (plan risk: never read as statutory consolidation).
pub const LABEL: &str = "management pack; not audited consolidation";

#[derive(Deserialize, ToSchema)]
pub struct ClosePackRequest {
    /// Last day of the period, `YYYY-MM-DD`.
    #[schema(value_type = String, format = Date)]
    period_end: Option<String>,
}

impl Validate for ClosePackRequest {
    type Valid = NaiveDate;

    fn validate(self, r: &mut Rules) -> Option<NaiveDate> {
        r.required("period_end", self.period_end).and_then(|s| {
            NaiveDate::parse_from_str(&s, "%Y-%m-%d")
                .map_err(|_| r.add("period_end", "The period end must be a date (YYYY-MM-DD)."))
                .ok()
        })
    }
}

#[derive(Serialize, ToSchema)]
pub struct ClosePackCreated {
    pub close_pack_id: Uuid,
}

/// One entity's trial balance in the pack.
#[derive(Serialize, ToSchema)]
pub struct ClosePackEntity {
    pub entity_id: Uuid,
    pub entity_label: String,
    /// `fetched`, `missing`, `unbalanced` (debits ≠ credits; shown, not totalled) or `unmapped`.
    pub status: String,
    /// When this entity's ledger was read.
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
    /// Account ids in the entity's ERP with a balance and no group account.
    pub unmapped_accounts: Vec<String>,
}

/// One group trial-balance row: a group account (none = unmapped) in one currency.
#[derive(Serialize, ToSchema)]
pub struct ClosePackTotal {
    #[schema(required = true)]
    pub group_account_id: Option<Uuid>,
    #[schema(required = true)]
    pub code: Option<String>,
    #[schema(required = true)]
    pub name: Option<String>,
    pub currency_ref: String,
    #[schema(example = "41200.00")]
    pub debit: String,
    #[schema(example = "0")]
    pub credit: String,
}

/// One elimination proposal from WF-09 (a list; Sayla posts nothing).
#[derive(Serialize, ToSchema)]
pub struct ClosePackElimination {
    /// The WF-09 group run the matched balance comes from.
    pub ic_recon_run_id: Uuid,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub currency_ref: String,
    #[schema(example = "1000.00")]
    pub amount: String,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One group close pack (WF-12); shown while collecting too.")]
pub struct ClosePack {
    pub id: Uuid,
    pub group_run_id: Uuid,
    pub period_end: NaiveDate,
    /// `collecting`, `ready` or `stale` (a later read shows the ledger changed).
    pub status: String,
    /// The group run: `running`, `succeeded`, `partial` or `failed`.
    pub run_status: String,
    #[schema(example = "management pack; not audited consolidation")]
    pub label: String,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    pub entities: Vec<ClosePackEntity>,
    /// Per group account and currency; no conversion between currencies.
    pub totals: Vec<ClosePackTotal>,
    pub eliminations: Vec<ClosePackElimination>,
    /// Open intercompany review cases for this period end.
    pub open_ic_cases: i64,
}
