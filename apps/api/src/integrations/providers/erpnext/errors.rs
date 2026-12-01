//! ERPNext failure → `ErrorClass` (contracts §13.5, facts §4). Reads `exc_type` and the first
//! `_server_messages` entry. Details never hold the key or secret.

use serde_json::Value;

use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    outbound::Failure,
};

/// Longest server message kept.
const MESSAGE_MAX: usize = 200;

/// A provider error.
pub fn err(
    class: ErrorClass,
    detail: impl Into<String>,
    code: Option<String>,
    http_status: Option<u16>,
) -> ProviderError {
    ProviderError {
        class,
        detail: detail.into(),
        code,
        http_status,
    }
}

/// Reply lost before its body was read.
pub fn unsent(status: Option<u16>) -> ProviderError {
    err(
        ErrorClass::Transient,
        "ERPNext could not be reached. It will be tried again.",
        None,
        status,
    )
}

/// Request not answered. A guard refusal is a config error; anything else may pass later.
pub fn transport(f: Failure) -> ProviderError {
    match f {
        Failure::Refused(e) => err(
            ErrorClass::Validation,
            format!("ERPNext host refused: {e}"),
            None,
            None,
        ),
        Failure::Http(_) => unsent(None),
    }
}

/// 2xx whose body is not the documented shape.
pub fn unreadable(what: &str) -> ProviderError {
    err(
        ErrorClass::Unknown,
        format!("ERPNext sent a reply that could not be read ({what})."),
        None,
        None,
    )
}

/// Text without `<…>` tags, trimmed, at most `MESSAGE_MAX` chars.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.trim().chars().take(MESSAGE_MAX).collect()
}

/// First user message: `_server_messages` is a JSON string holding a list of JSON strings,
/// each an object with `message` or a bare string (facts §4).
pub fn server_message(body: &Value) -> Option<String> {
    let list: Vec<Value> = serde_json::from_str(body["_server_messages"].as_str()?).ok()?;
    list.iter().find_map(|item| {
        let inner = item.as_str()?;
        let msg = match serde_json::from_str::<Value>(inner) {
            Ok(Value::Object(o)) => o.get("message")?.as_str()?.to_owned(),
            Ok(Value::String(s)) => s,
            _ => inner.to_owned(),
        };
        Some(plain(&msg)).filter(|m| !m.is_empty())
    })
}

/// Class of a non-2xx reply by status, then `exc_type`.
pub fn from_reply(status: u16, bytes: &[u8]) -> ProviderError {
    let body: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let exc = body["exc_type"].as_str().map(str::to_owned);
    let message = server_message(&body);
    let said = |fallback: &str| message.clone().unwrap_or_else(|| fallback.to_owned());
    let auth_exc = exc
        .as_deref()
        .is_some_and(|e| e.starts_with("InvalidAuthorization") || e == "CSRFTokenError");
    let (class, detail) = match status {
        401 => (ErrorClass::Auth, AUTH.to_owned()),
        400 if auth_exc => (ErrorClass::Auth, AUTH.to_owned()),
        403 => (
            ErrorClass::Permission,
            "The ERPNext API user lacks a role for this.".to_owned(),
        ),
        404 => (
            ErrorClass::NotFound,
            "ERPNext has no such record.".to_owned(),
        ),
        409 => (ErrorClass::Conflict, said("ERPNext refused a duplicate.")),
        // A unique Custom Field clash is 417 `UniqueValidationError` (E-L6), not 409.
        417 if exc.as_deref() == Some("UniqueValidationError") => {
            (ErrorClass::Conflict, said("ERPNext refused a duplicate."))
        }
        417 if exc.as_deref() == Some("TimestampMismatchError") => (
            ErrorClass::Conflict,
            "The ERPNext document changed meanwhile.".to_owned(),
        ),
        417 => (ErrorClass::Validation, said("ERPNext refused the request.")),
        429 => (
            ErrorClass::Transient,
            "ERPNext asked Verzo to slow down. It will be tried again.".to_owned(),
        ),
        500.. => (
            ErrorClass::Transient,
            "ERPNext had a server error. It will be tried again.".to_owned(),
        ),
        _ => (ErrorClass::Unknown, said("ERPNext refused the request.")),
    };
    err(class, detail, exc, Some(status))
}

const AUTH: &str = "ERPNext refused the API key and secret. Generate new keys for the API user.";
