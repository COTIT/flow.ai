//! Zoho failure → `ErrorClass` (contracts §12.5, facts §2–§3). Every Zoho call here is a read,
//! so anything that may pass on retry is `Transient`. Details never hold tokens or secrets.

use serde_json::Value;

use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    outbound::Failure,
};

/// Longest Zoho `message` kept.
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

/// Request not answered. A guard refusal is a config error; anything else may pass later.
pub fn transport(f: Failure) -> ProviderError {
    match f {
        Failure::Refused(e) => err(
            ErrorClass::Validation,
            format!("Zoho host refused: {e}"),
            None,
            None,
        ),
        Failure::Http(_) => err(
            ErrorClass::Transient,
            "Zoho could not be reached. It will be tried again.",
            None,
            None,
        ),
    }
}

/// 2xx whose body is not the documented shape.
pub fn unreadable(what: &str) -> ProviderError {
    err(
        ErrorClass::Unknown,
        format!("Zoho sent a reply that could not be read ({what})."),
        None,
        None,
    )
}

/// Class of a refused reply (non-2xx, or 2xx with `code != 0`) by status, then Zoho `code`.
pub fn from_reply(status: u16, body: &Value) -> ProviderError {
    let code = body["code"].as_i64();
    let message: String = body["message"]
        .as_str()
        .unwrap_or("Zoho refused the request.")
        .chars()
        .take(MESSAGE_MAX)
        .collect();
    let (class, detail) = match (status, code) {
        (429, Some(44)) => (
            ErrorClass::Transient,
            "Zoho's per-minute limit was reached. It will be tried again.".to_owned(),
        ),
        (429, Some(45)) => (
            ErrorClass::Transient,
            "Zoho's daily API limit for this organization is used up. Sayla tries again tomorrow."
                .to_owned(),
        ),
        (429, _) => (
            ErrorClass::Transient,
            "Zoho is busy. It will be tried again.".to_owned(),
        ),
        (401, _) => (
            ErrorClass::Auth,
            "Zoho refused the access token. Create a new Self Client code and save a new refresh token."
                .to_owned(),
        ),
        // Not in Zoho's status list; body shape is Z-L9.
        (403, _) => (
            ErrorClass::Permission,
            "The Zoho token lacks a scope for this read.".to_owned(),
        ),
        (404, _) => (ErrorClass::NotFound, "Zoho has no such record.".to_owned()),
        (400, _) => (ErrorClass::Validation, message),
        (405, _) => (
            ErrorClass::Unknown,
            "Zoho refused the request method.".to_owned(),
        ),
        (500.., _) => (
            ErrorClass::Transient,
            "Zoho had a server error. It will be tried again.".to_owned(),
        ),
        _ => (ErrorClass::Unknown, message),
    };
    err(class, detail, code.map(|c| c.to_string()), Some(status))
}
