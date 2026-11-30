//! Exact Zoho ids (facts §14, §17): the schema says string, examples send JSON numbers, one above
//! 2^53. `arbitrary_precision` keeps the number token's text, so both forms stay exact. Decimals
//! use `workflows::wf05_report::read::dec` (exact; `""` → `None`).

use serde_json::Value;

/// Longest id kept (matches `ext_records.ext_id` room).
const ID_MAX: usize = 30;

/// Digit text of an id sent as a string or an integer token; fractions, exponents, signs → None.
pub fn id(v: &Value) -> Option<String> {
    let text = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!text.is_empty() && text.len() <= ID_MAX && text.bytes().all(|b| b.is_ascii_digit()))
        .then_some(text)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;

    use super::*;
    use crate::workflows::wf05_report::read::dec;

    #[test]
    fn zoho_ids_kept_exact_above_2_pow_53() {
        let v: Value = serde_json::from_str(
            r#"{"a": 4815000000044972, "b": 2077500000000002000, "c": "460000000038080"}"#,
        )
        .unwrap();
        assert_eq!(id(&v["a"]).as_deref(), Some("4815000000044972"));
        assert_eq!(id(&v["b"]).as_deref(), Some("2077500000000002000"));
        assert_eq!(id(&v["c"]).as_deref(), Some("460000000038080"));
    }

    #[test]
    fn zoho_id_with_exponent_or_fraction_is_unreadable() {
        let v: Value = serde_json::from_str(
            r#"[4.8E15, 1.5, -7, "12a", "", null, true, "1234567890123456789012345678901"]"#,
        )
        .unwrap();
        for x in v.as_array().unwrap() {
            assert_eq!(id(x), None, "{x}");
        }
    }

    #[test]
    fn zoho_decimals_parse_exact_never_f64() {
        let v: Value = serde_json::from_str(
            r#"[40.6, 350, 0.30000000000000004, "12.5", 2077500000000002000.01]"#,
        )
        .unwrap();
        let got: Vec<Decimal> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|x| dec(x).unwrap())
            .collect();
        for (g, want) in got.iter().zip([
            "40.6",
            "350",
            "0.30000000000000004",
            "12.5",
            "2077500000000002000.01",
        ]) {
            assert_eq!(*g, Decimal::from_str(want).unwrap());
        }
    }

    #[test]
    fn zoho_empty_stock_string_is_null_not_zero() {
        assert_eq!(dec(&Value::String(String::new())), None);
        assert_eq!(dec(&Value::Null), None);
    }
}
