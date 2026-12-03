//! HTTP edge for /v1/workspace/{workspace}/review-cases/{case}/callbacks (contracts §16.11).

use axum::extract::{Path, State};

use super::{
    dto::{CallbackCreated, CallbackInput},
    service,
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::workspace::permissions,
    http::{
        response::{Envelope, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
};

permissions! {
    IntegrationReconcile => "integration.reconcile",
}

/// POST /review-cases/{case}/callbacks.
#[utoipa::path(
    post, path = "/workspace/{workspace}/review-cases/{case}/callbacks", tag = "review_cases",
    operation_id = "review_cases_callbacks_create",
    summary = "Record a call-back on a bank-detail change case",
    description = "WF-18 cases only. Records who was called, when, and what they said, on the number from the vendor's previous master data. Closing the case (decide `accept`) needs a confirming call-back recorded by another person. Bank numbers are never sent or returned.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("case" = Uuid, Path, description = "Case id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = CallbackInput,
    responses(
        (status = 201, body = Envelope<CallbackCreated>, description = "Recorded"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign case, or not a bank-detail change case"),
        (status = 409, body = MessageBody, description = "`review_case_already_decided`"),
        (status = 422, body = ValidationErrorBody, description = "Bad time, contact, outcome or note"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    Path((_, case)): Path<(String, String)>,
    Keyed { input, key }: Keyed<CallbackInput>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, &case, input, key).await
}
