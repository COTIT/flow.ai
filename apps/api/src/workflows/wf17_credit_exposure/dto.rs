//! WF-17 bodies (contracts §16.11 `CreditExposure`, credit limits, the WF-08 credit line).
//! Exposure amounts are decimal strings from SQL; limits are integer minor units.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// One group credit limit (Sayla only, never pushed to an ERP).
#[derive(Serialize, Deserialize, ToSchema, Debug, PartialEq)]
pub struct CreditLimit {
    /// Currency code as entered; exposure is compared per currency, never converted.
    #[schema(example = "KES")]
    pub currency_ref: String,
    /// Limit in minor units (cents).
    #[schema(example = 5000000)]
    pub limit_minor: i64,
    /// Digits after the decimal point of this currency (0..6).
    #[schema(example = 2)]
    pub currency_decimals: i16,
}

#[derive(Deserialize, ToSchema)]
pub struct CreditLimitInput {
    #[schema(max_length = 64)]
    currency_ref: Option<String>,
    #[schema(value_type = i64, minimum = 0)]
    limit_minor: Option<Value>,
    #[schema(value_type = i64, minimum = 0, maximum = 6)]
    currency_decimals: Option<Value>,
}

/// Full replace of a customer's group limits; absent currencies are removed.
#[derive(Deserialize, ToSchema)]
pub struct CreditLimitsInput {
    limits: Option<Vec<CreditLimitInput>>,
}

impl Validate for CreditLimitsInput {
    type Valid = Vec<CreditLimit>;

    fn validate(self, r: &mut Rules) -> Option<Vec<CreditLimit>> {
        let Some(list) = self.limits else {
            r.missing("limits");
            return None;
        };
        r.check("limits", list.len() <= 50, "At most 50 currencies.");
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(list.len());
        for (i, l) in list.into_iter().enumerate() {
            let f = |k: &str| format!("limits.{i}.{k}");
            let cur = r
                .text(&f("currency_ref"), l.currency_ref, 64)
                .to_uppercase();
            let limit = match l.limit_minor {
                Some(v) => r.integer(&f("limit_minor"), &v, 0, i64::MAX),
                None => {
                    r.missing(&f("limit_minor"));
                    None
                }
            };
            let dec = match l.currency_decimals {
                Some(v) => r.integer(&f("currency_decimals"), &v, 0, 6),
                None => {
                    r.missing(&f("currency_decimals"));
                    None
                }
            };
            r.check(
                &f("currency_ref"),
                cur.is_empty() || seen.insert(cur.clone()),
                "This currency is listed twice.",
            );
            if let (Some(limit_minor), Some(d)) = (limit, dec) {
                out.push(CreditLimit {
                    currency_ref: cur,
                    limit_minor,
                    currency_decimals: i16::try_from(d).unwrap_or(0),
                });
            }
        }
        Some(out)
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(as = CreditExposureRunInput, description = "The group customer to check.")]
pub struct RunInput {
    #[schema(value_type = String, format = Uuid)]
    party_id: Option<String>,
}

impl Validate for RunInput {
    type Valid = Uuid;

    fn validate(self, r: &mut Rules) -> Option<Uuid> {
        let raw = r.required("party_id", self.party_id);
        crate::http::list::id(r, "party_id", raw.as_deref())
    }
}

#[derive(Serialize, ToSchema)]
#[schema(as = CreditExposureRunCreated, description = "The credit exposure run answering this question.")]
pub struct RunCreated {
    pub group_run_id: Uuid,
}

/// One entity's open documents of the customer in one currency.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct CreditExposureEntity {
    pub entity_id: Uuid,
    #[schema(example = "1160.50")]
    pub open_invoices: String,
    #[schema(example = "1000.00")]
    pub open_orders: String,
    /// False = this entity could not be read now; its last good figures are shown.
    pub fresh: bool,
    /// The ERP's own credit limit for this customer, display only (Odoo, NetSuite, ERPNext).
    #[schema(required = true)]
    pub erp_limit: Option<String>,
}

/// Exposure in one currency against the group limit (no FX).
#[derive(Serialize, ToSchema, Debug)]
pub struct CreditExposureCurrency {
    pub currency_ref: String,
    /// Null = no group limit in this currency.
    #[schema(required = true, example = 5000000)]
    pub limit_minor: Option<i64>,
    #[schema(example = 2)]
    pub decimals: i32,
    /// Open invoices + open orders across entities, rounded to `decimals`.
    #[schema(example = "41200.00")]
    pub exposure: String,
    /// Null = no limit, or an entity is not fresh and the fresh figures stay within the limit.
    #[schema(required = true)]
    pub over: Option<bool>,
    pub entities: Vec<CreditExposureEntity>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One group credit exposure check (WF-17); shown while running too.")]
pub struct CreditExposure {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    pub party_id: Uuid,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    pub per_currency: Vec<CreditExposureCurrency>,
}

/// The credit line of a WF-08 dispatch check (informational; never blocks).
#[derive(Serialize, ToSchema, Debug)]
pub struct CreditLine {
    pub party_id: Uuid,
    /// `within`, `over`, `unknown` (still reading, or an entity not fresh) or `no_limit`.
    pub state: String,
    #[schema(required = true)]
    pub group_run_id: Option<Uuid>,
    pub per_currency: Vec<CreditExposureCurrency>,
}

/// `over` beats `unknown` beats `within`; no limit row at all = `no_limit`.
pub fn state(has_limits: bool, per_currency: &[CreditExposureCurrency]) -> &'static str {
    if !has_limits {
        "no_limit"
    } else if per_currency.iter().any(|c| c.over == Some(true)) {
        "over"
    } else if per_currency.iter().any(|c| c.over.is_none()) {
        "unknown"
    } else {
        "within"
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn cur(over: Option<bool>) -> CreditExposureCurrency {
        CreditExposureCurrency {
            currency_ref: "KES".into(),
            limit_minor: Some(1),
            decimals: 2,
            exposure: "0.00".into(),
            over,
            entities: vec![],
        }
    }

    #[test]
    fn wf17_state_order() {
        assert_eq!(state(false, &[cur(Some(true))]), "no_limit");
        assert_eq!(state(true, &[cur(None), cur(Some(true))]), "over");
        assert_eq!(state(true, &[cur(None), cur(Some(false))]), "unknown");
        assert_eq!(state(true, &[cur(Some(false))]), "within");
    }

    #[test]
    fn wf17_limits_input_rules() {
        let ok: CreditLimitsInput = serde_json::from_value(json!({"limits": [
            {"currency_ref": " kes ", "limit_minor": 5000000, "currency_decimals": 2}]}))
        .unwrap();
        let mut r = Rules::default();
        let v = ok.validate(&mut r).unwrap();
        assert!(r.into_result().is_ok());
        assert_eq!(v[0].currency_ref, "KES");
        let bad: CreditLimitsInput = serde_json::from_value(json!({"limits": [
            {"currency_ref": "KES", "limit_minor": -1, "currency_decimals": 2},
            {"currency_ref": "kes", "limit_minor": 1.5, "currency_decimals": 7}]}))
        .unwrap();
        let mut r = Rules::default();
        bad.validate(&mut r);
        let e = r.into_result().unwrap_err().to_string();
        assert!(!e.is_empty());
    }
}
