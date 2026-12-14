//! Staff browser sessions. JavaScript sees only a binding to an HttpOnly cookie.
//! The existing bearer extractors (including assistant login IDs) stay authoritative.
use axum::{
    Json,
    extract::{Request, State},
    http::{
        HeaderMap, HeaderValue,
        header::{AUTHORIZATION, COOKIE, ORIGIN, SET_COOKIE},
    },
    middleware::Next,
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{dto::TokenResponse, service::Session, token};
use crate::{
    AppState,
    error::AppError,
    http::{
        auth::AuthUser,
        response::{Data, Envelope, MessageBody},
    },
    modules::workspaces::repo::active_workspace_ids,
};

const DENIED: AppError = AppError::Forbidden("This browser sign-in is not available.");

// Fixed origins, independent of Host, Forwarded and return parameters. Each has
// exactly one callback (/login). A local API also serves the legacy dev port.
fn origin(state: &AppState, client: &str) -> Result<&'static str, AppError> {
    let apps = match state.frontend_url.as_ref() {
        "https://office.genesy.app" => [
            "https://office.genesy.app",
            "https://flow.genesy.app",
            "https://app.ruahaenergy.com",
            "https://till.genesy.app",
        ],
        "https://staging-office.genesy.app" => [
            "https://staging-office.genesy.app",
            "https://staging-flow.genesy.app",
            "https://staging-field.genesy.app",
            "https://staging-till.genesy.app",
        ],
        "http://localhost:5173" | "http://localhost:3001" => [
            "http://localhost:3001",
            "http://localhost:3005",
            "http://localhost:3002",
            "http://localhost:3003",
        ],
        _ => return Err(DENIED),
    };
    match client {
        "office" => Ok(apps[0]),
        "flow" => Ok(apps[1]),
        "field" => Ok(apps[2]),
        "till" => Ok(apps[3]),
        _ => Err(DENIED),
    }
}

fn check_origin(state: &AppState, headers: &HeaderMap, client: &str) -> Result<(), AppError> {
    let expected = origin(state, client)?;
    if headers.get(ORIGIN).and_then(|v| v.to_str().ok()) != Some(expected) {
        return Err(DENIED);
    }
    Ok(())
}

pub fn session_cookie(client: &str, plain: &str, expires_at: DateTime<Utc>) -> HeaderValue {
    let age = (expires_at - Utc::now()).num_seconds().max(0);
    let mut cookie = HeaderValue::from_str(&format!(
        "__Host-sayla-{client}={plain}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Lax"
    ))
    .expect("internal client and hex token");
    cookie.set_sensitive(true);
    cookie
}

fn cookie<'a>(headers: &'a HeaderMap, client: &str) -> Option<&'a str> {
    let name = format!("__Host-sayla-{client}");
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .find_map(|pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name && token::looks_valid(value)).then_some(value)
        })
}

pub fn handle(client: &str, plain: &str) -> String {
    format!(
        "browser.{client}.{}",
        hex::encode(token::hash(&format!("sayla:{client}:{plain}")))
    )
}

// Requiring the non-simple Authorization header prevents ambient cookie auth /
// CSRF. A stale tab cannot accidentally execute a write under a newer login.
pub async fn resolve(mut request: Request, next: Next) -> Response {
    for (key, prefix) in [
        (AUTHORIZATION, "Bearer "),
        ("x-till-session".parse().unwrap(), ""),
    ] {
        let headers = request.headers();
        let Some(reference) = headers
            .get(&key)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix(prefix))
        else {
            continue;
        };
        let Some((client, _)) = reference
            .strip_prefix("browser.")
            .and_then(|v| v.split_once('.'))
        else {
            continue;
        };
        if !matches!(client, "office" | "field" | "flow" | "till")
            || (prefix.is_empty() && client != "till")
        {
            continue;
        }
        let Some(plain) = cookie(headers, client).filter(|p| handle(client, p) == reference) else {
            continue;
        };
        let mut value = HeaderValue::from_str(&format!("{prefix}{plain}")).expect("hex token");
        value.set_sensitive(true);
        request.headers_mut().insert(key, value);
    }
    next.run(request).await
}

pub fn requested(state: &AppState, headers: &HeaderMap) -> Result<bool, AppError> {
    if !headers.contains_key("x-sayla-browser") {
        return Ok(false);
    }
    check_origin(state, headers, "office")?;
    Ok(true)
}

pub async fn login_response(
    state: &AppState,
    headers: &HeaderMap,
    session: Session,
    browser: bool,
) -> Result<(HeaderMap, Data<TokenResponse>), AppError> {
    if !browser {
        return Ok((HeaderMap::new(), Data(session.into())));
    }
    let mut tx = state.db.begin().await?;
    if let Some(old) = cookie(headers, "office") {
        sqlx::query("DELETE FROM access_tokens WHERE token_hash=$1 AND browser_client='office'")
            .bind(token::hash(old).as_slice())
            .execute(&mut *tx)
            .await?;
    }
    let plain = session.token.expose();
    let expiry:DateTime<Utc>=sqlx::query_scalar("UPDATE access_tokens SET browser_client='office', expires_at=LEAST(expires_at,created_at+interval '30 days') WHERE token_hash=$1 RETURNING expires_at")
        .bind(token::hash(plain).as_slice()).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(response("office", plain, expiry, session.workspace_ids))
}

fn response(
    client: &str,
    plain: &str,
    expiry: DateTime<Utc>,
    workspace_ids: Vec<Uuid>,
) -> (HeaderMap, Data<TokenResponse>) {
    let mut headers = HeaderMap::new();
    headers.insert(SET_COOKIE, session_cookie(client, plain, expiry));
    (
        headers,
        Data(TokenResponse {
            access_token: handle(client, plain),
            token_type: "Browser",
            workspace_ids,
        }),
    )
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BrowserAuthorize {
    client: String,
    challenge: String,
    workspace_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct BrowserCode {
    code: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BrowserExchange {
    client: String,
    code: String,
    verifier: String,
}

#[derive(sqlx::FromRow)]
pub struct Grant {
    pub user_id: Uuid,
    pub root_id: Uuid,
    pub workspace_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

#[utoipa::path(post,path="/browser/authorize",tag="auth",operation_id="auth_browser_authorize",summary="Authorize a staff application with an S256 challenge",request_body=BrowserAuthorize,security(("bearer"=[])),responses(
(status=200,body=Envelope<BrowserCode>,description="Single-use code valid for 60 seconds"),
(status=401,body=MessageBody,description="Sign in at Office"),
(status=403,body=MessageBody,description="Invalid client, origin or workspace")))]
pub async fn authorize(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(input): Json<BrowserAuthorize>,
) -> Result<Data<BrowserCode>, AppError> {
    check_origin(&state, &headers, "office")?;
    if !matches!(input.client.as_str(), "flow" | "field" | "till")
        || !matches!(URL_SAFE_NO_PAD.decode(&input.challenge),Ok(v) if v.len()==32)
    {
        return Err(DENIED);
    }
    let root = cookie(&headers, "office").ok_or(AppError::Unauthorized)?;
    let (plain, hash) = token::generate()?;
    let issued=sqlx::query("INSERT INTO browser_codes (root_id,client,challenge,workspace_id,code_hash)
        SELECT t.id,$2,$3,m.workspace_id,$5 FROM access_tokens t
        JOIN workspace_members m ON m.user_id=t.user_id AND m.active
        JOIN workspaces w ON w.id=m.workspace_id AND w.deleted_at IS NULL
        WHERE t.id=$1 AND t.token_hash=$6 AND t.expires_at>now() AND t.browser_client='office' AND m.workspace_id=$4")
        .bind(user.token_id).bind(input.client).bind(input.challenge).bind(input.workspace_id).bind(hash.as_slice()).bind(token::hash(root).as_slice()).execute(&state.db).await?;
    if issued.rows_affected() != 1 {
        return Err(DENIED);
    }
    Ok(Data(BrowserCode {
        code: plain.expose().to_owned(),
    }))
}

pub async fn redeem(
    state: &AppState,
    headers: &HeaderMap,
    client: &str,
    code: &str,
    verifier: &str,
) -> Result<Grant, AppError> {
    check_origin(state, headers, client)?;
    if !token::looks_valid(code)
        || !(43..=128).contains(&verifier.len())
        || !verifier
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
    {
        return Err(DENIED);
    }
    sqlx::query_as::<_, Grant>(
        "DELETE FROM browser_codes c USING access_tokens t,users u,workspace_members m,workspaces w
      WHERE c.code_hash=$1 AND c.client=$2 AND c.challenge=$3 AND c.expires_at>now()
        AND t.id=c.root_id AND t.browser_client='office' AND t.expires_at>now()
        AND u.id=t.user_id AND u.deleted_at IS NULL AND m.user_id=u.id AND m.active
        AND m.workspace_id=c.workspace_id AND w.id=m.workspace_id AND w.deleted_at IS NULL
      RETURNING t.user_id,c.root_id,c.workspace_id,t.expires_at",
    )
    .bind(token::hash(code).as_slice())
    .bind(client)
    .bind(URL_SAFE_NO_PAD.encode(token::hash(verifier)))
    .fetch_optional(&state.db)
    .await?
    .ok_or(DENIED)
}

#[utoipa::path(post,path="/browser/exchange",tag="auth",operation_id="auth_browser_exchange",summary="Redeem an Office login for Flow or Field",request_body=BrowserExchange,responses(
(status=200,body=Envelope<TokenResponse>,description="Cookie-bound application session"),
(status=403,body=MessageBody,description="Untrusted origin, invalid proof, expired or used code")))]
pub async fn exchange(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<BrowserExchange>,
) -> Result<(HeaderMap, Data<TokenResponse>), AppError> {
    let client = &input.client;
    if !matches!(client.as_str(), "flow" | "field") {
        return Err(DENIED);
    }
    let grant = redeem(&state, &headers, client, &input.code, &input.verifier).await?;
    let mut ids = active_workspace_ids(&state.db, grant.user_id).await?;
    let index = ids
        .iter()
        .position(|v| *v == grant.workspace_id)
        .ok_or(DENIED)?;
    ids.swap(0, index);
    let (plain, hash) = token::generate()?;
    let mut tx = state.db.begin().await?;
    // Serialize against logout; never resurrect an expired family.
    let inserted=sqlx::query("INSERT INTO access_tokens(user_id,name,token_hash,expires_at,browser_client,browser_root_id)
      SELECT user_id,'auth_token',$1,expires_at,$2,id FROM access_tokens WHERE id=$3 AND expires_at>now() FOR KEY SHARE")
      .bind(hash.as_slice()).bind(client).bind(grant.root_id).execute(&mut *tx).await?;
    if inserted.rows_affected() != 1 {
        return Err(DENIED);
    }
    tx.commit().await?;
    Ok(response(client, plain.expose(), grant.expires_at, ids))
}
