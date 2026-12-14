//! HTTP edge for auth endpoints: extract, call service, wrap response.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, header::SET_COOKIE},
};

use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        auth::AnyUser,
        json::ValidatedJson,
        response::{Data, Envelope, Message, MessageBody},
    },
    modules::auth::{
        dto::{CreateWorkspaceRequest, LoginRequest, TokenResponse},
        service,
    },
};

/// 404 when signup is switched off, checked before the body is read, so a closed route looks
/// absent whatever is sent. Production keeps it off; the first owner comes from `create-owner`.
pub struct SignupOpen;

impl axum::extract::FromRequestParts<AppState> for SignupOpen {
    type Rejection = AppError;

    async fn from_request_parts(
        _: &mut axum::http::request::Parts,
        state: &AppState,
    ) -> Result<Self, AppError> {
        if state.signup_enabled {
            Ok(Self)
        } else {
            Err(AppError::NotFound)
        }
    }
}

/// POST /v1/create-workspace -> 201 token body.
#[utoipa::path(
    post, path = "/create-workspace", tag = "auth",
    operation_id = "auth_create_workspace", summary = "Sign up with a new workspace",
    request_body = CreateWorkspaceRequest,
    responses(
        (status = 201, body = Envelope<TokenResponse>, description = "Account and workspace created; logged in"),
        (status = 404, body = MessageBody, description = "Signup is switched off (`SIGNUP_ENABLED`)"),
        (status = 422, body = ValidationErrorBody, description = "Invalid input, email or workspace name taken"),
    )
)]
pub async fn create_workspace(
    State(state): State<AppState>,
    _open: SignupOpen,
    ValidatedJson(input): ValidatedJson<CreateWorkspaceRequest>,
) -> Result<(StatusCode, Data<TokenResponse>), AppError> {
    let session = service::create_workspace(&state, input).await?;
    Ok((StatusCode::CREATED, Data(session.into())))
}

/// POST /v1/login -> 200 token body.
#[utoipa::path(
    post, path = "/login", tag = "auth",
    operation_id = "auth_login", summary = "Log in",
    description="Office browser clients send X-Sayla-Browser with a same-origin request. Browser responses bind the returned reference to an HttpOnly cookie.",
    request_body = LoginRequest,
    responses(
        (status = 200, body = Envelope<TokenResponse>, description = "Logged in"),
        (status = 401, body = MessageBody, description = "Wrong email or password"),
        (status = 403, body = MessageBody, description = "Account has no active workspace; no token issued"),
        (status = 422, body = ValidationErrorBody, description = "Invalid input"),
        (status = 429, body = MessageBody, description = "Locked: 10 failed logins for this email in 15 minutes, or the IP limit", headers(("Retry-After" = u64, description = "Seconds until the lock lifts"))),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidatedJson(input): ValidatedJson<LoginRequest>,
) -> Result<(HeaderMap, Data<TokenResponse>), AppError> {
    let browser = super::browser::requested(&state, &headers)?;
    let session = service::login(&state, input).await?;
    super::browser::login_response(&state, &headers, session, browser).await
}

/// POST /v1/logout -> 200 `{"message":"ok"}`, current token dead.
#[utoipa::path(
    post, path = "/logout", tag = "auth",
    operation_id = "auth_logout", summary = "Log out (ends this token)",
    responses((status = 200, body = MessageBody, description = "Logged out")),
    security(("bearer" = []))
)]
pub async fn logout(
    State(state): State<AppState>,
    AnyUser(user): AnyUser,
) -> Result<(HeaderMap, Message), AppError> {
    let client: Option<String> =
        sqlx::query_scalar("SELECT browser_client FROM access_tokens WHERE id=$1")
            .bind(user.token_id)
            .fetch_one(&state.db)
            .await?;
    service::logout(&state, user.token_id).await?;
    let mut headers = HeaderMap::new();
    if let Some(client) = client {
        headers.insert(
            SET_COOKIE,
            super::browser::session_cookie(&client, "", chrono::Utc::now()),
        );
    }
    Ok((headers, Message("ok")))
}
