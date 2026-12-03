//! WF-21 bodies (contracts §16.11 `FxTolerance`, `FxRatesRun`). Rates, spreads and tolerances are
//! decimal strings computed and compared in SQL.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// Pairs in one request or tolerance list, at most.
const MAX_PAIRS: usize = 50;

/// How far the entities' rates of one pair may spread; no row = they must be equal.
#[derive(Serialize, ToSchema, Debug)]
pub struct FxTolerance {
    #[schema(example = "USD")]
    pub base_ref: String,
    #[schema(example = "KES")]
    pub quote_ref: String,
    /// Highest allowed spread, in percent of the lowest rate.
    #[schema(example = "0.5")]
    pub tolerance_pct: String,
}

#[derive(Deserialize, ToSchema)]
pub struct FxToleranceInput {
    #[schema(value_type = String, max_length = 64)]
    base_ref: Option<String>,
    #[schema(value_type = String, max_length = 64)]
    quote_ref: Option<String>,
    /// Decimal string or number, 0 to 100.
    #[schema(value_type = String, example = "0.5")]
    tolerance_pct: Option<Value>,
}

/// Full replace of the workspace's rate tolerances; pairs left out are removed.
#[derive(Deserialize, ToSchema)]
pub struct FxTolerancesInput {
    tolerances: Option<Vec<FxToleranceInput>>,
}

/// One valid tolerance.
#[derive(Debug, PartialEq)]
pub struct TolInput {
    pub base_ref: String,
    pub quote_ref: String,
    pub tolerance_pct: Decimal,
}

/// A currency code as the ERPs name it: trimmed, 1..64, no `/`.
fn code(r: &mut Rules, f: &str, v: Option<String>) -> Option<String> {
    let v = r.required(f, v)?;
    let v = v.trim().to_owned();
    let ok = (1..=64).contains(&v.chars().count()) && !v.contains('/');
    r.check(
        f,
        ok,
        "Give a currency code of up to 64 characters, without /.",
    );
    ok.then_some(v)
}

/// Base and quote of item `i` under `list`; refuses the same currency and a pair listed twice
/// (either way round).
fn pair(
    r: &mut Rules,
    list: &str,
    i: usize,
    (b, q): (Option<String>, Option<String>),
    seen: &mut HashSet<(String, String)>,
) -> Option<(String, String)> {
    let f = |k: &str| format!("{list}.{i}.{k}");
    let (b, q) = (code(r, &f("base_ref"), b), code(r, &f("quote_ref"), q));
    let (b, q) = (b?, q?);
    r.check(
        &f("quote_ref"),
        b != q,
        "The quote currency must differ from the base currency.",
    );
    let key = if b < q {
        (b.clone(), q.clone())
    } else {
        (q.clone(), b.clone())
    };
    r.check(
        &f("quote_ref"),
        seen.insert(key),
        "This pair is listed twice.",
    );
    Some((b, q))
}

impl Validate for FxTolerancesInput {
    type Valid = Vec<TolInput>;

    fn validate(self, r: &mut Rules) -> Option<Vec<TolInput>> {
        let Some(list) = self.tolerances else {
            r.missing("tolerances");
            return None;
        };
        r.check(
            "tolerances",
            list.len() <= MAX_PAIRS,
            format!("At most {MAX_PAIRS} tolerances."),
        );
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(list.len());
        for (i, x) in list.into_iter().enumerate() {
            let p = pair(r, "tolerances", i, (x.base_ref, x.quote_ref), &mut seen);
            let f = format!("tolerances.{i}.tolerance_pct");
            let pct = match x.tolerance_pct {
                Some(v) => r.decimal(&f, &v, Decimal::ZERO, Decimal::ONE_HUNDRED),
                None => Some(Decimal::ZERO),
            };
            if let (Some((b, q)), Some(pct)) = (p, pct) {
                out.push(TolInput {
                    base_ref: b,
                    quote_ref: q,
                    tolerance_pct: pct,
                });
            }
        }
        Some(out)
    }
}

/// One currency pair to compare: "1 base = rate quote".
#[derive(Deserialize, ToSchema)]
pub struct FxPairInput {
    #[schema(value_type = String, max_length = 64, example = "USD")]
    base_ref: Option<String>,
    #[schema(value_type = String, max_length = 64, example = "KES")]
    quote_ref: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct FxRatesRunRequest {
    /// The rate date `YYYY-MM-DD` (e.g. a month end).
    #[schema(value_type = String, format = Date)]
    rate_date: Option<String>,
    /// Pairs to compare; none = the tolerance pairs plus every pair an entity has a rate for.
    pairs: Option<Vec<FxPairInput>>,
}

/// Valid run request.
#[derive(Debug, PartialEq)]
pub struct RunInput {
    pub rate_date: NaiveDate,
    pub pairs: Option<Vec<(String, String)>>,
}

impl Validate for FxRatesRunRequest {
    type Valid = RunInput;

    fn validate(self, r: &mut Rules) -> Option<RunInput> {
        let date = r.required("rate_date", self.rate_date).and_then(|s| {
            NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
                .map_err(|_| r.add("rate_date", "The date must be YYYY-MM-DD."))
                .ok()
        });
        let pairs = match self.pairs {
            None => None,
            Some(list) => {
                r.check(
                    "pairs",
                    (1..=MAX_PAIRS).contains(&list.len()),
                    format!("Give 1 to {MAX_PAIRS} pairs, or leave pairs out."),
                );
                let mut seen = HashSet::new();
                let mut out = vec![];
                for (i, x) in list.into_iter().enumerate() {
                    out.extend(pair(r, "pairs", i, (x.base_ref, x.quote_ref), &mut seen));
                }
                Some(out)
            }
        };
        Some(RunInput {
            rate_date: date?,
            pairs,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The rate check answering this request.")]
pub struct FxRatesRunCreated {
    pub group_run_id: Uuid,
}

/// One entity's rate of a pair, normalised to "1 base = rate quote".
#[derive(Serialize, ToSchema, Debug)]
pub struct FxEntityRate {
    pub entity_id: Uuid,
    /// Null = the entity's ERP has no rate for this pair on the date.
    #[schema(required = true, example = "129.87")]
    pub rate: Option<String>,
    /// `equal`, `within_tolerance`, `differs` or `missing`.
    pub state: String,
}

/// One currency pair across the entities.
#[derive(Serialize, ToSchema, Debug)]
pub struct FxRatePair {
    #[schema(example = "USD")]
    pub base_ref: String,
    #[schema(example = "KES")]
    pub quote_ref: String,
    /// (highest − lowest) / lowest × 100, rounded to 4 places; null with fewer than two rates.
    #[schema(required = true, example = "0.8")]
    pub spread_pct: Option<String>,
    /// `differs` (beyond tolerance), `missing` (an entity has no rate), `within_tolerance` or `equal`.
    pub state: String,
    pub rates: Vec<FxEntityRate>,
    /// The latest review case of this pair and date, if one was opened.
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One exchange-rate check (WF-21); shown while running too.")]
pub struct FxRatesRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    pub rate_date: NaiveDate,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    /// Differing pairs first, then missing, then the rest.
    pub pairs: Vec<FxRatePair>,
}

#[derive(Serialize, ToSchema)]
pub struct FxRatesRunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    pub rate_date: NaiveDate,
    /// Pairs beyond tolerance.
    pub differs: i64,
    pub created_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn errs<T>(v: Value) -> (Option<T::Valid>, String)
    where
        T: Validate + for<'de> Deserialize<'de>,
    {
        let i: T = serde_json::from_value(v).unwrap();
        let mut r = Rules::default();
        let out = i.validate(&mut r);
        let e = r
            .into_result()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        (out, e)
    }

    #[test]
    fn wf21_tolerances_input_rules() {
        let (ok, e) = errs::<FxTolerancesInput>(json!({"tolerances": [
            {"base_ref": " USD ", "quote_ref": "KES", "tolerance_pct": "0.5"},
            {"base_ref": "EUR", "quote_ref": "KES", "tolerance_pct": 2},
            {"base_ref": "GBP", "quote_ref": "KES"}]}));
        assert!(e.is_empty(), "{e}");
        let ok = ok.unwrap();
        assert_eq!(ok[0].base_ref, "USD");
        assert_eq!(ok[0].tolerance_pct.to_string(), "0.5");
        assert_eq!(ok[2].tolerance_pct, Decimal::ZERO);
        for bad in [
            json!([{"base_ref": "USD", "quote_ref": "USD"}]),
            json!([{"base_ref": "USD", "quote_ref": "KES"}, {"base_ref": "KES", "quote_ref": "USD"}]),
            json!([{"base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "-1"}]),
            json!([{"base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "101"}]),
            json!([{"base_ref": "US/D", "quote_ref": "KES"}]),
            json!([{"quote_ref": "KES"}]),
        ] {
            let (_, e) = errs::<FxTolerancesInput>(json!({ "tolerances": bad.clone() }));
            assert!(!e.is_empty(), "{bad}");
        }
        assert!(!errs::<FxTolerancesInput>(json!({})).1.is_empty());
    }

    #[test]
    fn wf21_run_input_rules() {
        let (ok, e) = errs::<FxRatesRunRequest>(json!({"rate_date": "2026-11-30"}));
        assert!(e.is_empty());
        assert_eq!(ok.unwrap().pairs, None);
        let (ok, _) = errs::<FxRatesRunRequest>(
            json!({"rate_date": "2026-11-30", "pairs": [{"base_ref": "USD", "quote_ref": "KES"}]}),
        );
        assert_eq!(
            ok.unwrap().pairs,
            Some(vec![("USD".to_owned(), "KES".to_owned())])
        );
        for bad in [
            json!({}),
            json!({"rate_date": "30/11/2026"}),
            json!({"rate_date": "2026-11-30", "pairs": []}),
            json!({"rate_date": "2026-11-30", "pairs": [{"base_ref": "USD"}]}),
        ] {
            assert!(
                !errs::<FxRatesRunRequest>(bad.clone()).1.is_empty(),
                "{bad}"
            );
        }
    }
}
