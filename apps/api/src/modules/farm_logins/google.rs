//! Optional Google Identity Services sign-in for explicitly provisioned Field staff.

use std::time::{Duration, Instant};

use axum::{
    extract::State,
    http::{HeaderMap, HeaderValue, header},
};
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{JwkSet, KeyAlgorithm, PublicKeyUse},
};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;

use super::{dto::FarmSession, repo};
use crate::{
    AppError, AppState,
    http::{
        farm::{ADMIN, FIELD_OFFICER, OPS},
        json::{Rules, Validate, ValidatedJson},
        response::{Data, Envelope, MessageBody},
    },
    modules::auth::{
        service::issue_token,
        token::{self, PlainSecret},
    },
    outbound::Outbound,
};

const KEYS: &str = "https://www.googleapis.com/oauth2/v3/certs";
const COOKIE: &str = "__Host-field-google";
const UNAVAILABLE: AppError = AppError::Unavailable("Google sign-in is temporarily unavailable.");

pub struct GoogleLogin {
    client_id: String,
    http: Outbound,
    keys: Mutex<Option<(Instant, JwkSet)>>,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    aud: String,
    azp: Option<String>,
    nonce: String,
    iat: i64,
    email: String,
    email_verified: bool,
    hd: Option<String>,
}

impl GoogleLogin {
    pub fn new(client_id: String, http: Outbound) -> Self {
        Self {
            client_id,
            http,
            keys: Mutex::new(None),
        }
    }

    async fn fetch_keys(&self) -> Result<(Instant, JwkSet), AppError> {
        let request = self
            .http
            .request(reqwest::Method::GET, KEYS)
            .timeout(Duration::from_secs(5));
        let mut response = self.http.send(request).await.map_err(|_| UNAVAILABLE)?;
        if !response.status().is_success() {
            return Err(UNAVAILABLE);
        }
        let ttl = response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.split(',')
                    .find_map(|s| s.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
            })
            .unwrap_or(60)
            .min(3600);
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
            if bytes.len() + chunk.len() > 64 * 1024 {
                return Err(UNAVAILABLE);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok((
            Instant::now() + Duration::from_secs(ttl),
            serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE)?,
        ))
    }

    async fn verify(&self, jwt: &str, nonce: &str) -> Result<Claims, AppError> {
        let header = decode_header(jwt).map_err(|_| AppError::InvalidCredentials)?;
        if header.alg != Algorithm::RS256 {
            return Err(AppError::InvalidCredentials);
        }
        let kid = header.kid.ok_or(AppError::InvalidCredentials)?;
        // Refresh once per cache lifetime, never per user-supplied key id.
        let mut cache = self.keys.lock().await;
        if cache
            .as_ref()
            .is_none_or(|(until, _)| *until <= Instant::now())
        {
            *cache = Some(self.fetch_keys().await?);
        }
        let key = cache
            .as_ref()
            .and_then(|(_, keys)| keys.find(&kid))
            .filter(|jwk| {
                jwk.common.key_algorithm == Some(KeyAlgorithm::RS256)
                    && jwk.common.public_key_use == Some(PublicKeyUse::Signature)
            })
            .ok_or(AppError::InvalidCredentials)?;
        let key = DecodingKey::from_jwk(key).map_err(|_| AppError::InvalidCredentials)?;
        drop(cache);

        let mut policy = Validation::new(Algorithm::RS256);
        policy.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
        policy.set_audience(&[&self.client_id]);
        policy.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        policy.validate_nbf = true;
        policy.leeway = 0;
        let c = decode::<Claims>(jwt, &key, &policy)
            .map_err(|_| AppError::InvalidCredentials)?
            .claims;
        let now = chrono::Utc::now().timestamp();
        if c.nonce != nonce
            || c.aud != self.client_id
            || c.azp.as_ref().is_some_and(|id| id != &self.client_id)
            || !(now - 330..=now + 30).contains(&c.iat)
            || c.sub.is_empty()
            || !c.email_verified
            || !(c.email.ends_with("@gmail.com") || c.hd.as_ref().is_some_and(|hd| !hd.is_empty()))
        {
            return Err(AppError::InvalidCredentials);
        }
        Ok(c)
    }
}

#[derive(Serialize, ToSchema)]
pub struct GoogleChallenge {
    nonce: String,
}

#[derive(Deserialize, ToSchema)]
pub struct GoogleLoginRequest {
    #[schema(value_type = String, format = Password, max_length = 16384)]
    credential: Option<String>,
}

impl Validate for GoogleLoginRequest {
    type Valid = PlainSecret;

    fn validate(self, rules: &mut Rules) -> Option<Self::Valid> {
        Some(PlainSecret::new(rules.text(
            "credential",
            self.credential,
            16384,
        )))
    }
}

#[utoipa::path(
    post, path = "/farm/login/google/challenge", tag = "farm_logins",
    operation_id = "farm_logins_google_challenge", summary = "Start Google sign-in for Field staff",
    responses(
        (status = 200, body = Envelope<GoogleChallenge>, description = "Single-use nonce bound to a secure browser cookie for five minutes"),
        (status = 404, body = MessageBody, description = "Google sign-in is disabled"),
    )
)]
pub async fn challenge(
    State(state): State<AppState>,
) -> Result<(HeaderMap, Data<GoogleChallenge>), AppError> {
    state.google_login.as_ref().ok_or(AppError::NotFound)?;
    let (secret, digest) = token::generate()?;
    repo::start_google_login(&state.db, &digest).await?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{COOKIE}={}; Max-Age=300; Path=/; Secure; HttpOnly; SameSite=Strict",
            secret.expose()
        ))
        .map_err(|_| UNAVAILABLE)?,
    );
    Ok((
        headers,
        Data(GoogleChallenge {
            nonce: hex::encode(digest),
        }),
    ))
}

fn cookie_digest(headers: &HeaderMap) -> Result<[u8; 32], AppError> {
    let mut values = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|s| s.trim().split_once('='))
        .filter_map(|(key, value)| (key == COOKIE).then_some(value));
    let value = values
        .next()
        .filter(|v| token::looks_valid(v))
        .ok_or(AppError::InvalidCredentials)?;
    if values.next().is_some() {
        return Err(AppError::InvalidCredentials);
    }
    Ok(token::hash(value))
}

#[utoipa::path(
    post, path = "/farm/login/google", tag = "farm_logins",
    operation_id = "farm_logins_google_login", summary = "Sign in pre-linked Field staff with Google",
    request_body = GoogleLoginRequest,
    responses(
        (status = 200, body = Envelope<FarmSession>, description = "Signed in"),
        (status = 401, body = MessageBody, description = "Invalid challenge, credential or staff account"),
        (status = 404, body = MessageBody, description = "Google sign-in is disabled"),
        (status = 422, body = crate::error::ValidationErrorBody, description = "Missing or oversized credential"),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidatedJson(credential): ValidatedJson<GoogleLoginRequest>,
) -> Result<Data<FarmSession>, AppError> {
    let google = state.google_login.as_ref().ok_or(AppError::NotFound)?;
    let digest = cookie_digest(&headers)?;
    if !repo::consume_google_login(&state.db, &digest).await? {
        return Err(AppError::InvalidCredentials);
    }
    let claims = google
        .verify(credential.expose(), &hex::encode(digest))
        .await?;
    let mut tx = state.db.begin().await?;
    let user = repo::google_account(&mut *tx, &claims.sub, &claims.email)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    let memberships = repo::memberships(&mut *tx, user).await?;
    if !memberships.as_array().is_some_and(|rows| {
        rows.iter()
            .any(|m| matches!(m["role"].as_str(), Some(ADMIN | OPS | FIELD_OFFICER)))
    }) {
        return Err(AppError::InvalidCredentials);
    }
    let token = issue_token(&mut *tx, user, state.token_ttl).await?;
    tx.commit().await?;
    Ok(Data(FarmSession {
        access_token: token.expose().to_owned(),
        token_type: "Bearer",
        must_change_password: false,
        memberships,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::{
        rand::SystemRandom,
        rsa::KeySize,
        signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair},
    };
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
    use serde_json::{Value, json};
    use std::sync::Arc;
    use uuid::Uuid;

    // An ephemeral issuer for the test only. Verification uses the real JWT and JWKS path.
    fn issuer() -> (GoogleLogin, RsaKeyPair) {
        let pair = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let public = pair.public_key();
        let jwks = serde_json::from_value(json!({"keys": [{
            "kid": "test", "kty": "RSA", "use": "sig", "alg": "RS256",
            "n": B64.encode(public.modulus().big_endian_without_leading_zero()),
            "e": B64.encode(public.exponent().big_endian_without_leading_zero())
        }]}))
        .unwrap();
        let mut verifier = GoogleLogin::new("staff-web".into(), Outbound::new(&[]).unwrap());
        *verifier.keys.get_mut() = Some((Instant::now() + Duration::from_secs(600), jwks));
        (verifier, pair)
    }

    fn signed(pair: &RsaKeyPair, nonce: &str, changes: Value) -> String {
        let now = chrono::Utc::now().timestamp();
        let mut claims = json!({
            "sub": "staff-1", "email": "staff@example.test", "email_verified": true,
            "hd": "example.test", "aud": "staff-web", "iss": "https://accounts.google.com",
            "exp": now + 3600, "iat": now, "nonce": nonce
        });
        claims
            .as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        let unsigned = format!(
            "{}.{}",
            B64.encode(br#"{"alg":"RS256","kid":"test"}"#),
            B64.encode(claims.to_string())
        );
        let mut signature = vec![0; pair.public_modulus_len()];
        pair.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            unsigned.as_bytes(),
            &mut signature,
        )
        .unwrap();
        format!("{unsigned}.{}", B64.encode(signature))
    }

    #[tokio::test]
    async fn google_requires_a_valid_signature_and_claims_for_this_browser_and_client() {
        let (verifier, pair) = issuer();
        assert!(
            verifier
                .verify(&signed(&pair, "a", json!({})), "a")
                .await
                .is_ok()
        );
        let (_, wrong_key) = issuer();
        assert!(
            verifier
                .verify(&signed(&wrong_key, "a", json!({})), "a")
                .await
                .is_err()
        );
        for change in [
            json!({"aud":"other"}),
            json!({"azp":"other"}),
            json!({"iss":"https://example.test"}),
            json!({"exp":1}),
            json!({"iat":1}),
            json!({"nonce":"other"}),
            json!({"sub":""}),
            json!({"email_verified":false}),
            json!({"hd":null}),
        ] {
            assert!(
                verifier
                    .verify(&signed(&pair, "a", change.clone()), "a")
                    .await
                    .is_err(),
                "{change}"
            );
        }
    }

    async fn attempt(state: &AppState, pair: &RsaKeyPair) -> (HeaderMap, String) {
        let (headers, Data(challenge)) = challenge(State(state.clone())).await.unwrap();
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("Secure; HttpOnly; SameSite=Strict"));
        let mut request = HeaderMap::new();
        request.insert(
            header::COOKIE,
            cookie.split(';').next().unwrap().parse().unwrap(),
        );
        (request, signed(pair, &challenge.nonce, json!({})))
    }

    #[sqlx::test]
    async fn google_only_issues_once_for_preprovisioned_active_staff(db: sqlx::PgPool) {
        let mut state = crate::http::test_state(db.clone());
        assert!(matches!(
            challenge(State(state.clone())).await,
            Err(AppError::NotFound)
        ));
        let (verifier, pair) = issuer();
        state.google_login = Some(Arc::new(verifier));
        let user: Uuid = sqlx::query_scalar(
            "INSERT INTO users (first_name, last_name, email, email_verified_at, password_hash)
             VALUES ('Test', 'Staff', 'staff@example.test', now(), 'test') RETURNING id",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        let ws: Uuid = sqlx::query_scalar(
            "INSERT INTO workspaces (name, created_by_user_id) VALUES ('test', $1) RETURNING id",
        )
        .bind(user)
        .fetch_one(&db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO workspace_members (workspace_id, user_id) VALUES ($1, $2)")
            .bind(ws)
            .bind(user)
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO farm_memberships (workspace_id, user_id, role) VALUES ($1, $2, 'ops')",
        )
        .bind(ws)
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
        let exchange = |headers, jwt| {
            login(
                State(state.clone()),
                headers,
                ValidatedJson::<GoogleLoginRequest>(PlainSecret::new(jwt)),
            )
        };
        let (headers, jwt) = attempt(&state, &pair).await;
        assert!(
            matches!(
                exchange(headers, jwt).await,
                Err(AppError::InvalidCredentials)
            ),
            "email alone must never link a user"
        );
        sqlx::query("UPDATE users SET google_subject = 'staff-1' WHERE id = $1")
            .bind(user)
            .execute(&db)
            .await
            .unwrap();
        let (headers, jwt) = attempt(&state, &pair).await;
        assert!(exchange(HeaderMap::new(), jwt.clone()).await.is_err());
        let Data(session) = exchange(headers.clone(), jwt.clone()).await.unwrap();
        assert_eq!(session.memberships[0]["role"], "ops");
        assert!(token::looks_valid(&session.access_token));
        assert!(exchange(headers, jwt).await.is_err(), "no replay");
        let (headers, jwt) = attempt(&state, &pair).await;
        sqlx::query("UPDATE farm_google_challenges SET expires_at = now()")
            .execute(&db)
            .await
            .unwrap();
        assert!(exchange(headers, jwt).await.is_err(), "expired challenge");
        for sql in [
            "UPDATE users SET must_change_password = true",
            "UPDATE users SET must_change_password = false, google_subject = 'other-user'",
            "UPDATE users SET google_subject = 'staff-1', email_verified_at = NULL",
            "UPDATE users SET email_verified_at = now(), email = 'other@example.test'",
        ] {
            sqlx::query(sql).execute(&db).await.unwrap();
            let (headers, jwt) = attempt(&state, &pair).await;
            assert!(exchange(headers, jwt).await.is_err(), "{sql}");
        }
        sqlx::query("UPDATE users SET email = 'staff@example.test'")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("UPDATE workspace_members SET active = false")
            .execute(&db)
            .await
            .unwrap();
        let (headers, jwt) = attempt(&state, &pair).await;
        assert!(exchange(headers, jwt).await.is_err());
        sqlx::query("UPDATE workspace_members SET active = true")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("UPDATE farm_memberships SET revoked_at = now()")
            .execute(&db)
            .await
            .unwrap();
        let (headers, jwt) = attempt(&state, &pair).await;
        assert!(exchange(headers, jwt).await.is_err());
    }
}
