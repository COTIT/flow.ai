//! CONTROL token (facts §1): a Sanctum token `<id>|<text>`, stored sealed as `api_key`, or got
//! once from `POST /v1/login` with a CONTROL user's email + password (contracts §15.1). The
//! password lives only in memory for that one call: never stored, logged, echoed or put in a URL.

use std::time::Duration;

use serde_json::{Value, json};

use super::{Client, TokenSource, errors};
use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections::secrets,
    },
    modules::auth::token::PlainSecret,
    outbound::Outbound,
};

/// Secret name of a CONTROL connection (contracts §15.1).
pub const SECRET_NAME: &str = "api_key";
/// One sign-in call; the user waits on the save.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15);

/// What a user saved as `api_key`. No Debug: `Login` holds the password.
pub enum SecretInput {
    /// A Sanctum token, sealed as is.
    Token(PlainSecret),
    /// One-time sign-in.
    Login { email: String, password: PlainSecret },
}

/// Token `<digits>|<text without spaces>`, or JSON with non-empty `email` and `password`.
pub fn parse_secret(text: &str) -> Option<SecretInput> {
    let text = text.trim();
    if text.starts_with('{') {
        let v: Value = serde_json::from_str(text).ok()?;
        let field = |k: &str| v[k].as_str().filter(|s| !s.trim().is_empty());
        return Some(SecretInput::Login {
            email: field("email")?.trim().to_owned(),
            password: PlainSecret::new(field("password")?.to_owned()),
        });
    }
    let (id, rest) = text.split_once('|')?;
    let ok = !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && !rest.is_empty()
        && !rest.chars().any(char::is_whitespace);
    ok.then(|| SecretInput::Token(PlainSecret::new(text.to_owned())))
}

/// Why a sign-in gave no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exchange {
    Refused,
    NotMember,
    Unreachable,
}

impl Exchange {
    /// 422 text on `secrets.api_key` (contracts §15.1).
    pub fn message(self) -> &'static str {
        match self {
            Self::Refused => "CONTROL refused the email or password.",
            Self::NotMember => "This CONTROL user is not a member of that workspace.",
            Self::Unreachable => {
                "CONTROL could not be reached to sign in. Check the base URL and try again."
            }
        }
    }
}

/// `POST <base_url>/v1/login`; the token when `workspace_id` is among the user's workspaces.
pub async fn exchange(
    outbound: &Outbound,
    base_url: &str,
    workspace_id: &str,
    email: &str,
    password: &PlainSecret,
) -> Result<PlainSecret, Exchange> {
    let url = format!("{}/v1/login", base_url.trim_end_matches('/'));
    let body = PlainSecret::new(json!({"email": email, "password": password.expose()}).to_string());
    let req = outbound
        .request(reqwest::Method::POST, &url)
        .timeout(LOGIN_TIMEOUT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .body(body.expose().to_owned());
    let res = outbound
        .execute(req)
        .await
        .map_err(|_| Exchange::Unreachable)?;
    let status = res.status().as_u16();
    let reply: Value = res
        .bytes()
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    match status {
        200..300 => {}
        401 | 422 => return Err(Exchange::Refused),
        _ => return Err(Exchange::Unreachable),
    }
    let data = &reply["data"];
    let token = data["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .filter(|_| data["token_type"] == "Bearer")
        .ok_or(Exchange::Unreachable)?;
    let member = data["workspace_ids"]
        .as_array()
        .is_some_and(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .any(|id| id.eq_ignore_ascii_case(workspace_id))
        });
    if !member {
        return Err(Exchange::NotMember);
    }
    Ok(PlainSecret::new(token.to_owned()))
}

fn auth_err(detail: &str) -> ProviderError {
    errors::err(ErrorClass::Auth, detail, None, None)
}

impl Client {
    /// The token: in memory, or the sealed `api_key` opened once per client.
    pub(crate) async fn token(&self) -> Result<&PlainSecret, ProviderError> {
        self.token
            .get_or_try_init(|| async {
                let text = match &self.source {
                    TokenSource::Plain(p) => PlainSecret::new(p.expose().to_owned()),
                    TokenSource::Sealed {
                        db,
                        key,
                        ws,
                        connection_id,
                    } => {
                        let key = key.as_deref().ok_or_else(|| {
                            errors::err(
                                ErrorClass::Unknown,
                                "CREDENTIALS_KEY is not set, so the CONTROL token can't be opened.",
                                None,
                                None,
                            )
                        })?;
                        secrets::open(db, key, *ws, *connection_id, SECRET_NAME)
                            .await
                            .map_err(|e| match e {
                                AppError::NotFound => {
                                    auth_err("No CONTROL token is stored for this connection.")
                                }
                                _ => errors::err(
                                    ErrorClass::Unknown,
                                    "The CONTROL token could not be opened.",
                                    None,
                                    None,
                                ),
                            })?
                    }
                };
                match parse_secret(text.expose()) {
                    Some(SecretInput::Token(t)) => Ok(t),
                    _ => Err(auth_err("The stored CONTROL token is not valid.")),
                }
            })
            .await
    }
}
