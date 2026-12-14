use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    AppError, AppState,
    http::response::{Data, Envelope, MessageBody},
    modules::farm_logins::dto::FarmSession,
};

use super::service;

#[derive(Deserialize, ToSchema)]
pub struct OtpRequest {
    phone: String,
}

#[derive(Deserialize, ToSchema)]
pub struct OtpVerify {
    phone: String,
    #[schema(format = Password, min_length = 6, max_length = 6)]
    code: String,
}

#[utoipa::path(
    post, path = "/farm/login/otp", tag = "farm_logins",
    operation_id = "farm_logins_request_otp", summary = "Request a farmer sign-in code by SMS",
    request_body = OtpRequest,
    responses(
        (status = 204, description = "Same result for unknown, throttled and eligible numbers"),
        (status = 404, body = MessageBody, description = "SMS not configured"),
    )
)]
pub async fn request(
    State(state): State<AppState>,
    Json(body): Json<OtpRequest>,
) -> Result<StatusCode, AppError> {
    let sms = state.sms.ok_or(AppError::NotFound)?;
    // Never expose account existence through provider latency, response body or status.
    tokio::spawn(async move {
        if service::request(&state.db, &sms, &body.phone)
            .await
            .is_err()
        {
            tracing::warn!("farmer sign-in SMS unavailable");
        }
    });
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/farm/login/otp/verify", tag = "farm_logins",
    operation_id = "farm_logins_verify_otp", summary = "Exchange a one-time farmer sign-in code",
    request_body = OtpVerify,
    responses(
        (status = 200, body = Envelope<FarmSession>, description = "Signed in"),
        (status = 401, body = MessageBody, description = "Invalid, expired or consumed code"),
        (status = 404, body = MessageBody, description = "SMS not configured"),
    )
)]
pub async fn verify(
    State(state): State<AppState>,
    Json(body): Json<OtpVerify>,
) -> Result<Data<FarmSession>, AppError> {
    Ok(Data(
        service::verify(&state, &body.phone, &body.code).await?,
    ))
}
