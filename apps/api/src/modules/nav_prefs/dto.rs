//! Nav prefs bodies and the href rule.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::http::json::{Rules, Validate, human};

/// Most pins a user keeps.
pub const MAX_PINS: usize = 3;
/// Longest href after the leading slash.
const HREF_MAX: usize = 80;

/// The caller's sidebar prefs in this workspace.
#[derive(Serialize, ToSchema)]
#[schema(description = "Pinned pages in the caller's order, and recent pages newest first.")]
pub struct NavPrefs {
    /// At most 3, in display order.
    #[schema(example = json!(["/orders", "/stock"]))]
    pub pins: Vec<String>,
    /// At most 8, newest first, no duplicates.
    #[schema(example = json!(["/invoices", "/orders"]))]
    pub recent: Vec<String>,
}

impl NavPrefs {
    /// No row yet.
    pub fn empty() -> Self {
        Self {
            pins: Vec::new(),
            recent: Vec::new(),
        }
    }
}

/// PUT /me/nav/pins: the full new pin list.
#[derive(Deserialize, ToSchema)]
#[schema(description = "Replaces all pins.")]
pub struct PinsBody {
    /// 0-3 distinct app paths matching `^/[a-z0-9/_-]{0,80}$`.
    #[schema(value_type = Vec<String>, max_items = 3, example = json!(["/orders"]))]
    pins: Option<Value>,
}

/// POST /me/nav/visits: one page the caller opened.
#[derive(Deserialize, ToSchema)]
#[schema(description = "A page the caller opened.")]
pub struct VisitBody {
    /// App path matching `^/[a-z0-9/_-]{0,80}$`.
    #[schema(value_type = String, example = "/orders")]
    href: Option<Value>,
}

/// `^/[a-z0-9/_-]{0,80}$`, minus a leading `//` (protocol-relative URL): in-app paths only, so
/// stored values can't become outside links.
fn is_href(v: &str) -> bool {
    v.strip_prefix('/').is_some_and(|rest| {
        rest.len() <= HREF_MAX
            && !rest.starts_with('/')
            && rest
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'/' | b'_' | b'-'))
    })
}

/// `v` as a valid href, else records a 422 on `field`.
fn href(r: &mut Rules, field: &str, v: &Value) -> Option<String> {
    let ok = v.as_str().filter(|s| is_href(s));
    r.check(
        field,
        ok.is_some(),
        format!("The {} format is invalid.", human(field)),
    );
    ok.map(str::to_owned)
}

impl Validate for PinsBody {
    type Valid = Vec<String>;

    fn validate(self, r: &mut Rules) -> Option<Vec<String>> {
        let Some(Value::Array(items)) = self.pins else {
            match self.pins {
                None | Some(Value::Null) => r.missing("pins"),
                Some(_) => r.add("pins", "The pins must be an array."),
            }
            return None;
        };
        if items.len() > MAX_PINS {
            r.add(
                "pins",
                format!("The pins may not have more than {MAX_PINS} items."),
            );
            return None;
        }
        let mut pins: Vec<String> = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            let field = format!("pins.{i}");
            if let Some(h) = href(r, &field, item) {
                let dup = pins.contains(&h);
                r.check(
                    &field,
                    !dup,
                    format!("The {field} field has a duplicate value."),
                );
                pins.push(h);
            }
        }
        Some(pins)
    }
}

impl Validate for VisitBody {
    type Valid = String;

    fn validate(self, r: &mut Rules) -> Option<String> {
        match self.href {
            None | Some(Value::Null) => {
                r.missing("href");
                None
            }
            Some(v) => href(r, "href", &v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_href;

    #[test]
    fn href_rule_matches_the_pattern() {
        for ok in [
            "/",
            "/orders",
            "/stock/levels",
            "/a_b-c/9",
            &format!("/{}", "a".repeat(80)),
        ] {
            assert!(is_href(ok), "{ok}");
        }
        for bad in [
            "",
            "orders",
            "/Orders",
            "/orders?x=1",
            "/orders#x",
            "/ü",
            "https://x.example",
            "//evil",
            &format!("/{}", "a".repeat(81)),
        ] {
            assert!(!is_href(bad), "{bad}");
        }
    }
}
