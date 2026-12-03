//! WF-20 bodies (contracts §16.11 `GroupArRun`, `Statement`). Amounts are decimal strings from
//! SQL, as read; nothing is converted between currencies (D-W04).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::{group_runs::GroupRunSource, parties::dto::Party},
};

/// Run-level label while an ERP's unapplied-amount field is not proven live (G9; Odoo, NetSuite,
/// Zoho; ERPNext's `unallocated_amount` is verified from source).
pub const UNAPPLIED_LABEL: &str = "documented contract only";

/// POST run body: one group customer, or every confirmed group customer when absent.
#[derive(Deserialize, ToSchema)]
pub struct GroupArRunRequest {
    /// Group customer to check; absent = every group customer.
    #[schema(value_type = Option<Uuid>)]
    party_id: Option<String>,
    /// Ageing date, `YYYY-MM-DD`; absent = the day the statement is read.
    #[schema(value_type = Option<String>, format = Date)]
    as_of: Option<String>,
}

/// Valid run request.
pub struct RunInput {
    pub party_id: Option<Uuid>,
    pub as_of: Option<NaiveDate>,
}

fn date(r: &mut Rules, field: &str, v: Option<&str>) -> Option<NaiveDate> {
    let v = v.map(str::trim).filter(|v| !v.is_empty())?;
    let d = NaiveDate::parse_from_str(v, "%Y-%m-%d").ok();
    r.check(field, d.is_some(), "The date must be a date (YYYY-MM-DD).");
    d
}

impl Validate for GroupArRunRequest {
    type Valid = RunInput;

    fn validate(self, r: &mut Rules) -> Option<RunInput> {
        let party_id = crate::http::list::id(r, "party_id", self.party_id.as_deref());
        let as_of = date(r, "as_of", self.as_of.as_deref());
        Some(RunInput { party_id, as_of })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The group receivables run answering this request.")]
pub struct GroupArRunCreated {
    pub group_run_id: Uuid,
}

/// `?as_of=` of the statement.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatementQuery {
    /// Ageing date `YYYY-MM-DD`; default the run's date, else today.
    pub as_of: Option<String>,
}

impl StatementQuery {
    /// The ageing date, or 422.
    pub fn parse(&self) -> Result<Option<NaiveDate>, crate::error::AppError> {
        let mut r = Rules::default();
        let d = date(&mut r, "as_of", self.as_of.as_deref());
        r.into_result()?;
        Ok(d)
    }
}

/// The unapplied customer payment of a match.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct GroupArPayment {
    /// Entity that received the payment.
    pub entity_id: Uuid,
    pub record_id: Uuid,
    #[schema(example = "11")]
    pub ext_id: String,
    #[schema(example = "PBNK1/2026/00011")]
    pub label: String,
    /// Payment total as read.
    #[schema(example = "500.00")]
    pub amount: String,
    /// Not applied to any invoice yet, as read (G9).
    #[schema(example = "500.00")]
    pub unapplied: String,
    #[schema(example = "KES")]
    pub currency_ref: String,
}

/// An open invoice of the same group customer in another entity.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct GroupArInvoice {
    pub entity_id: Uuid,
    pub record_id: Uuid,
    #[schema(example = "ACC-SINV-2026-00001")]
    pub ext_id: String,
    #[schema(example = "ACC-SINV-2026-00001")]
    pub label: String,
    /// Open amount as read.
    #[schema(example = "500.00")]
    pub open: String,
}

/// One payment that probably belongs to another entity's invoice.
#[derive(Serialize, ToSchema, Debug)]
pub struct GroupArMatch {
    pub party_id: Uuid,
    #[schema(example = "Duka Bora")]
    pub party_label: String,
    pub payment: GroupArPayment,
    pub invoices: Vec<GroupArInvoice>,
    /// `single` (one invoice, a review case is open) or `ambiguous` (several; listed, no case).
    #[schema(example = "single")]
    pub state: String,
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One group receivables run (WF-20); shown while running too.")]
pub struct GroupArRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    /// The group customer asked about; null = every group customer.
    #[schema(required = true)]
    pub party_id: Option<Uuid>,
    /// Ageing date asked for; null = today.
    #[schema(required = true)]
    pub as_of: Option<NaiveDate>,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    /// "documented contract only" while an entity's unapplied-amount read is not proven live (G9).
    #[schema(required = true)]
    pub unapplied_label: Option<String>,
    pub matches: Vec<GroupArMatch>,
}

/// Open amounts per ageing bucket (days past due, or past the invoice date without a due date).
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct GroupArBuckets {
    #[serde(rename = "0-30")]
    #[schema(example = "1160.50")]
    pub d0_30: String,
    #[serde(rename = "31-60")]
    #[schema(example = "0")]
    pub d31_60: String,
    #[serde(rename = "61-90")]
    #[schema(example = "500.00")]
    pub d61_90: String,
    #[serde(rename = "91+")]
    #[schema(example = "0")]
    pub d91: String,
}

/// One open invoice on the statement.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct GroupArItem {
    pub entity_id: Uuid,
    pub ext_id: String,
    pub label: String,
    #[schema(required = true)]
    pub doc_date: Option<NaiveDate>,
    #[schema(required = true)]
    pub due_date: Option<NaiveDate>,
    #[schema(example = "1160.50")]
    pub open: String,
    /// Days past due (negative = not due yet).
    #[schema(example = 12)]
    pub days: i32,
}

/// The statement in one currency.
#[derive(Serialize, ToSchema, Debug)]
pub struct GroupArCurrency {
    #[schema(example = "KES")]
    pub currency_ref: String,
    pub buckets: GroupArBuckets,
    #[schema(example = "1660.50")]
    pub total: String,
    pub items: Vec<GroupArItem>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "One group customer's statement: open invoices of every entity, aged per currency."
)]
pub struct GroupArStatement {
    pub party: Party,
    /// Ageing date used.
    pub as_of: NaiveDate,
    /// The finished run the statement is read from; null = no finished run yet.
    #[schema(required = true)]
    pub group_run_id: Option<Uuid>,
    /// Each entity's data age in that run.
    pub sources: Vec<GroupRunSource>,
    pub per_currency: Vec<GroupArCurrency>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn wf20_run_request_rules() {
        let ok: GroupArRunRequest = serde_json::from_value(json!({"as_of": "2026-12-01"})).unwrap();
        let mut r = Rules::default();
        let v = ok.validate(&mut r).unwrap();
        assert!(r.into_result().is_ok());
        assert_eq!(
            (v.party_id, v.as_of.unwrap().to_string()),
            (None, "2026-12-01".into())
        );
        let bad: GroupArRunRequest =
            serde_json::from_value(json!({"party_id": "x", "as_of": "1 Dec"})).unwrap();
        let mut r = Rules::default();
        bad.validate(&mut r);
        assert!(r.into_result().is_err());
    }
}
