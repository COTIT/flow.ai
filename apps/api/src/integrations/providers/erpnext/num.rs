//! Exact ERPNext values (facts §6–§7): names are text; money and quantities arrive as JSON
//! numbers that passed through a float, so the token text is kept and rounding happens in SQL.
//! Decimals use `workflows::wf05_report::read::dec` (exact; `null` → `None`).

use serde_json::Value;

/// Longest `name` kept (Frappe `varchar(140)`).
const NAME_MAX: usize = 140;

/// A document or child-row `name`: non-empty text, at most 140 chars.
pub fn name(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= NAME_MAX)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;
    use serde_json::json;

    use super::*;
    use crate::workflows::wf05_report::read::dec;

    #[test]
    fn erpnext_decimals_parse_exact_never_f64() {
        let v: Value = serde_json::from_str(
            r#"[1234.5, 0, 0.1, 99999999999.12345679, 0.30000000000000004, 1e-9]"#,
        )
        .unwrap();
        let want = [
            "1234.5",
            "0",
            "0.1",
            "99999999999.12345679",
            "0.30000000000000004",
            "0.000000001",
        ];
        for (x, w) in v.as_array().unwrap().iter().zip(want) {
            assert_eq!(dec(x), Some(Decimal::from_str(w).unwrap()), "{x}");
        }
    }

    #[test]
    fn erpnext_null_quantity_is_null_not_zero() {
        assert_eq!(dec(&Value::Null), None);
    }

    #[test]
    fn erpnext_names_kept_as_text() {
        assert_eq!(name(&json!("PO/2026 #1")).as_deref(), Some("PO/2026 #1"));
        assert_eq!(name(&json!("a1b2c3d4e5")).as_deref(), Some("a1b2c3d4e5"));
        for bad in [json!(""), json!(null), json!(12), json!("x".repeat(141))] {
            assert_eq!(name(&bad), None, "{bad}");
        }
    }
}
