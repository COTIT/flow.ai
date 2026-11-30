//! CONTROL failure → `ErrorClass` (contracts §15.5, facts §2). Messages are translated (en/nl),
//! so classes come from the HTTP status; only two fixed English strings are matched. Details
//! never hold tokens or passwords.

use serde_json::Value;

use crate::{
    integrations::capability::{ErrorClass, ProviderError},
    outbound::Failure,
};

/// Longest CONTROL message kept.
const MESSAGE_MAX: usize = 200;
/// Detail of a call that was not answered.
pub const UNREACHABLE: &str = "CONTROL could not be reached. It will be tried again.";
/// `AccessToWorkspace` refusal text (facts §0).
const BAD_WORKSPACE: &str = "Invalid workspace id";
/// Route fallback text (facts §0).
const NO_ROUTE: &str = "Page Not Found. If error persists, contact us";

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
            format!("CONTROL host refused: {e}"),
            None,
            None,
        ),
        Failure::Http(_) => err(ErrorClass::Transient, UNREACHABLE, None, None),
    }
}

/// 2xx whose body is not the expected shape.
pub fn unreadable(what: &str) -> ProviderError {
    err(
        ErrorClass::Unknown,
        format!("CONTROL sent a reply that could not be read ({what})."),
        None,
        None,
    )
}

fn cut(s: &str) -> String {
    s.chars().take(MESSAGE_MAX).collect()
}

/// First `errors` field and its first message (Laravel 422), else `message`, else `error`.
fn message(body: &Value) -> String {
    if let Some((field, msgs)) = body["errors"].as_object().and_then(|m| m.iter().next())
        && let Some(first) = msgs.as_array().and_then(|a| a.first()).and_then(Value::as_str)
    {
        return cut(&format!("{field}: {first}"));
    }
    body["message"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .map(cut)
        .unwrap_or_else(|| "CONTROL refused the request.".to_owned())
}

/// Class of a non-2xx reply by status.
pub fn from_reply(status: u16, body: &Value) -> ProviderError {
    let text = body["message"].as_str().unwrap_or_default();
    let (class, detail) = match status {
        401 => (
            ErrorClass::Auth,
            "CONTROL refused the access token. Create a new token for the integration user."
                .to_owned(),
        ),
        400 if text == BAD_WORKSPACE => (
            ErrorClass::Validation,
            "The CONTROL workspace ID is not valid.".to_owned(),
        ),
        400 | 422 => (ErrorClass::Validation, message(body)),
        403 => (
            ErrorClass::Permission,
            "The CONTROL integration user lacks a permission for this read.".to_owned(),
        ),
        404 if text == NO_ROUTE => (
            ErrorClass::Unknown,
            "CONTROL does not have this API route (version mismatch?).".to_owned(),
        ),
        404 => (ErrorClass::NotFound, "CONTROL has no such record.".to_owned()),
        429 => (
            ErrorClass::Transient,
            "CONTROL is busy. It will be tried again.".to_owned(),
        ),
        500.. => (
            ErrorClass::Transient,
            "CONTROL had a server error. It will be tried again.".to_owned(),
        ),
        _ => (ErrorClass::Unknown, message(body)),
    };
    err(class, detail, Some(status.to_string()), Some(status))
}
