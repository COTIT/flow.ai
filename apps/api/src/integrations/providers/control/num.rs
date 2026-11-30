//! Exact CONTROL values (facts §5): quantities and money arrive as decimal strings already
//! rounded by CONTROL (`MoneyHelper::formatDecimals`); raw decimals may arrive as number
//! tokens (`arbitrary_precision` keeps their text). Ids are UUID text.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::Value;
use uuid::Uuid;

/// Exact decimal from a decimal string or number token; `""`, `null`, exponents → `None`.
pub fn dec(v: &Value) -> Option<Decimal> {
    let text = match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if text.is_empty() || text.contains(['e', 'E']) {
        return None;
    }
    Decimal::from_str(&text).ok()
}

/// Canonical lowercase UUID text, or `None`.
pub fn uuid(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    (s.len() == 36)
        .then(|| Uuid::parse_str(s).ok())
        .flatten()
        .map(|u| u.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_dec_parses_strings_exact_never_f64() {
        let v: Value = serde_json::from_str(
            r#"["0.00", "5.1", "1.13", "12", 12.5, "0.30000000000000004", 2077500000000002000.01]"#,
        )
        .unwrap();
        let want = [
            "0.00",
            "5.1",
            "1.13",
            "12",
            "12.5",
            "0.30000000000000004",
            "2077500000000002000.01",
        ];
        for (x, w) in v.as_array().unwrap().iter().zip(want) {
            assert_eq!(dec(x), Some(Decimal::from_str(w).unwrap()), "{x}");
        }
    }

    #[test]
    fn control_dec_empty_and_null_are_none() {
        assert_eq!(dec(&Value::String(String::new())), None);
        assert_eq!(dec(&Value::Null), None);
        assert_eq!(dec(&Value::Bool(true)), None);
    }

    #[test]
    fn control_dec_refuses_exponent() {
        let v: Value = serde_json::from_str(r#"["1e3", 4.8E15, "abc"]"#).unwrap();
        for x in v.as_array().unwrap() {
            assert_eq!(dec(x), None, "{x}");
        }
    }

    #[test]
    fn control_uuid_refuses_non_uuid() {
        let ok = Value::from("0B9A4C1E-5F6D-4A2B-9C8D-7E6F5A4B3C2D");
        assert_eq!(
            uuid(&ok).as_deref(),
            Some("0b9a4c1e-5f6d-4a2b-9c8d-7e6f5a4b3c2d")
        );
        for bad in [
            Value::from("12"),
            Value::from("0b9a4c1e5f6d4a2b9c8d7e6f5a4b3c2d"),
            Value::from(12),
            Value::Null,
        ] {
            assert_eq!(uuid(&bad), None, "{bad}");
        }
    }
}
