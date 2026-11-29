//! Product price rules from Laravel ProductPriceTrait + Product saving hook. The maths runs in
//! Postgres (`product_price_normalise`, `product_prices`, `product_purchase_price`); this file
//! holds the shapes and PHP-style formatting.

use rust_decimal::Decimal;
use sqlx::PgExecutor;

use crate::{
    error::AppError,
    http::json::human,
    money::{Zero, format_decimals},
};

/// Which input wins when gross, price and impact all changed (Laravel `$priority`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Price,
    Impact,
}

/// Laravel `Product::normalizePriceImpact` (`product_price_normalise`): with a gross price > 0,
/// price and markup (`impact`, %) are derived from each other. Returns `(price, impact)`, or
/// 422 on the field that drove a derived value out of range.
pub async fn normalise(
    db: impl PgExecutor<'_>,
    gross: Option<Decimal>,
    price: Option<Decimal>,
    impact: Option<Decimal>,
    priority: Priority,
) -> Result<(Option<Decimal>, Option<Decimal>), AppError> {
    let r = super::repo::normalise(db, gross, price, impact, priority == Priority::Impact).await?;
    match r.bad {
        Some(field) => Err(out_of_range(&field)),
        None => Ok((r.price, r.impact)),
    }
}

/// 422 for the field [`normalise`] named.
pub fn out_of_range(field: &str) -> AppError {
    AppError::field(field, format!("The {} is out of range.", human(field)))
}

/// One live price correction band (Laravel PriceCorrection), passed to `product_prices`.
pub struct Band {
    pub value_from: Decimal,
    pub value_to: Decimal,
    pub round_on: Option<Decimal>,
    pub remove_amount: Option<Decimal>,
}

/// A `buildPrice` value: PHP `(string) $float`, so an exact zero is falsy -> `"0.00"`.
pub fn computed(v: Option<Decimal>, dp: u32) -> String {
    format_decimals(v, dp, true, Zero::Falsy)
}

/// A raw decimal column: an uncast DB string, so zero prints `"0"`; null prints `"0.00"`.
pub fn column(v: Option<Decimal>, dp: u32) -> String {
    format_decimals(v, dp, true, Zero::Column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn zero_prints_by_where_laravel_held_it() {
        assert_eq!(computed(Some(Decimal::ZERO), 4), "0.00");
        assert_eq!(column(Some(Decimal::ZERO), 4), "0");
        assert_eq!(column(None, 4), "0.00");
        assert_eq!(column(Some(d("220.50000000")), 4), "220.5");
    }

    /// PHP MoneyHelper at 4 dp: a computed float zero prints "0.00", a DB string zero "0".
    #[test]
    fn zero_rules_match_php_oracle() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/format_decimals.json"))
                .unwrap();
        let zero_case = |kind: &str| {
            fixture["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| {
                    c["kind"] == kind
                        && c["dp"] == 4
                        && c["rtrim"] == true
                        && c["value"].as_str().is_some_and(|v| d(v) == Decimal::ZERO)
                })
                .unwrap()["expected"]
                .clone()
        };
        assert_eq!(computed(Some(Decimal::ZERO), 4), zero_case("float"));
        assert_eq!(column(Some(Decimal::ZERO), 4), zero_case("db_string"));
    }
}
