//! Zoho Self Client refresh-token grant (facts §1a–§1b): `POST {accounts}/oauth/v2/token` with
//! `grant_type=refresh_token`. Process-wide token cache valid until expiry − 60 s; one refresh at
//! a time (cached reads never wait). Tokens and secrets are never logged or persisted.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{Client, SecretSource, errors};
use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections::secrets,
        fetch::encode,
    },
    modules::auth::token::PlainSecret,
};

/// Secret name of a Zoho connection (contracts §12.1).
pub const SECRET_NAME: &str = "oauth_refresh";
/// A cached token is dropped this long before Zoho's expiry.
const EARLY: Duration = Duration::from_secs(60);
/// Token path on the accounts host (facts §1a).
const TOKEN_PATH: &str = "/oauth/v2/token";

type Cache = Mutex<HashMap<String, (Arc<PlainSecret>, Instant)>>;
static TOKENS: LazyLock<Cache> = LazyLock::new(Cache::default);
// One refresh at a time across connections: refreshes are rare (about hourly per connection).
static REFRESH: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(tokio::sync::Mutex::default);

fn auth_err(detail: impl Into<String>) -> ProviderError {
    errors::err(ErrorClass::Auth, detail, None, None)
}

/// Client secret + refresh token from the `oauth_refresh` JSON blob.
pub struct OauthSecret {
    pub client_secret: PlainSecret,
    pub refresh_token: PlainSecret,
}

/// Parse the stored blob; `None` unless both fields are non-empty text.
pub fn parse_secret(blob: &str) -> Option<OauthSecret> {
    let v: Value = serde_json::from_str(blob).ok()?;
    let field = |k: &str| {
        v[k].as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| PlainSecret::new(s.to_owned()))
    };
    Some(OauthSecret {
        client_secret: field("client_secret")?,
        refresh_token: field("refresh_token")?,
    })
}

impl Client {
    fn cache_key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.endpoints.accounts, self.client_id, self.organization_id, self.source_id
        )
    }

    fn cached(&self) -> Option<Arc<PlainSecret>> {
        let map = TOKENS.lock().ok()?;
        let (tok, until) = map.get(&self.cache_key())?;
        (Instant::now() < *until).then(|| tok.clone())
    }

    /// Drop the cached token (after Zoho refused it).
    pub(crate) fn forget_token(&self) {
        if let Ok(mut map) = TOKENS.lock() {
            map.remove(&self.cache_key());
        }
    }

    /// A token with at least 60 s left: cached, else refreshed.
    pub(crate) async fn token(&self) -> Result<Arc<PlainSecret>, ProviderError> {
        if let Some(t) = self.cached() {
            return Ok(t);
        }
        let _one = REFRESH.lock().await;
        // Another caller may have refreshed while this one waited.
        if let Some(t) = self.cached() {
            return Ok(t);
        }
        let (tok, ttl) = self.fetch_token().await?;
        let tok = Arc::new(tok);
        if let Some(until) = Instant::now().checked_add(ttl.saturating_sub(EARLY))
            && ttl > EARLY
            && let Ok(mut map) = TOKENS.lock()
        {
            map.insert(self.cache_key(), (tok.clone(), until));
        }
        Ok(tok)
    }

    async fn secret(&self) -> Result<OauthSecret, ProviderError> {
        let blob = match &self.secret {
            SecretSource::Plain(p) => PlainSecret::new(p.expose().to_owned()),
            SecretSource::Sealed {
                db,
                key,
                ws,
                connection_id,
            } => {
                let key = key.as_deref().ok_or_else(|| {
                    errors::err(
                        ErrorClass::Unknown,
                        "CREDENTIALS_KEY is not set, so the refresh token can't be opened.",
                        None,
                        None,
                    )
                })?;
                secrets::open(db, key, *ws, *connection_id, SECRET_NAME)
                    .await
                    .map_err(|e| match e {
                        AppError::NotFound => {
                            auth_err("No refresh token is stored for this connection.")
                        }
                        _ => errors::err(
                            ErrorClass::Unknown,
                            "The refresh token could not be opened.",
                            None,
                            None,
                        ),
                    })?
            }
        };
        parse_secret(blob.expose())
            .ok_or_else(|| auth_err("The stored Zoho secret is not valid JSON with both fields."))
    }

    /// Refresh grant (facts §1a step 4, §1b). `api_domain` must be this data centre's API host.
    async fn fetch_token(&self) -> Result<(PlainSecret, Duration), ProviderError> {
        let s = self.secret().await?;
        let body = format!(
            "grant_type=refresh_token&client_id={}&client_secret={}&refresh_token={}",
            encode(&self.client_id),
            encode(s.client_secret.expose()),
            encode(s.refresh_token.expose()),
        );
        let req = self
            .outbound
            .request(
                reqwest::Method::POST,
                &format!("{}{TOKEN_PATH}", self.endpoints.accounts),
            )
            .timeout(self.timeout)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body);
        let res = self
            .outbound
            .execute(req)
            .await
            .map_err(errors::transport)?;
        let status = res.status().as_u16();
        let reply: Value = match res.bytes().await {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => Value::Null,
        };
        let token = reply["access_token"].as_str().filter(|t| !t.is_empty());
        if status == 200
            && let Some(tok) = token
        {
            if let Some(domain) = reply["api_domain"].as_str()
                && domain.trim_end_matches('/') != self.endpoints.api
            {
                return Err(auth_err("This Zoho account is in a different data centre."));
            }
            let secs = reply["expires_in"].as_u64().unwrap_or(3600);
            return Ok((PlainSecret::new(tok.to_owned()), Duration::from_secs(secs)));
        }
        let code = reply["error"].as_str().map(str::to_owned);
        let class = match status {
            429 | 500.. => ErrorClass::Transient,
            _ => ErrorClass::Auth,
        };
        let why = code.clone().unwrap_or_else(|| format!("HTTP {status}"));
        Err(errors::err(
            class,
            format!("Zoho refused the refresh token ({why})."),
            code,
            Some(status),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoho_secret_blob_needs_both_fields() {
        let ok = parse_secret(r#"{"client_secret": "a", "refresh_token": "b"}"#).unwrap();
        assert_eq!(
            (ok.client_secret.expose(), ok.refresh_token.expose()),
            ("a", "b")
        );
        for bad in [
            "token",
            r#"{"client_secret": "a"}"#,
            r#"{"client_secret": " ", "refresh_token": "b"}"#,
            r#"{"client_secret": 1, "refresh_token": "b"}"#,
            "[]",
        ] {
            assert!(parse_secret(bad).is_none(), "{bad}");
        }
    }
}
