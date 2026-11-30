//! HTTP edge for /v1/workspace/{workspace}/workflows/replenishment*.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    dto::{
        AcknowledgeRequest, ListQuery, ProposalSubmitted, ReplenishProposal, ReplenishScanRequest,
    },
    service,
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::Paginated,
        response::{Envelope, Message, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, KeyOnly, Keyed},
};

permissions! {
    IntegrationView => "integration.view",
    IntegrationApprove => "integration.approve",
}

/// GET /workflows/replenishment.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/replenishment", tag = "workflows",
    operation_id = "workflows_replenishment_list", summary = "List replenishment proposals",
    description = "One proposal per Odoo reorder rule that needs stock; the cost is an estimate.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<ReplenishProposal>, description = "One page, newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown status or bad pair id"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<ReplenishProposal>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// POST /workflows/replenishment/scan.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/replenishment/scan", tag = "workflows",
    operation_id = "workflows_replenishment_scan", summary = "Read Odoo reorder rules now",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = ReplenishScanRequest,
    responses(
        (status = 202, body = MessageBody, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-replenishment pair"),
        (status = 422, body = ValidationErrorBody, description = "Missing or bad pair id"),
    ),
    security(("bearer" = []))
)]
pub async fn scan(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    ValidatedJson(pair): ValidatedJson<ReplenishScanRequest>,
) -> Result<(StatusCode, Message), AppError> {
    service::scan(&state, access.workspace_id, pair).await?;
    Ok((StatusCode::ACCEPTED, Message("ok")))
}

/// POST /workflows/replenishment/{proposal}/submit.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/replenishment/{proposal}/submit", tag = "workflows",
    operation_id = "workflows_replenishment_submit", summary = "Ask for approval of a proposal",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    responses(
        (status = 201, body = Envelope<ProposalSubmitted>, description = "Approval request created"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
        (status = 409, body = MessageBody, description = "`proposal_state_changed`"),
    ),
    security(("bearer" = []))
)]
pub async fn submit(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Path((_, id)): Path<(String, String)>,
    KeyOnly(key): KeyOnly,
) -> Result<Answer, AppError> {
    service::submit(&state, &access, &id, key).await
}

/// POST /workflows/replenishment/{proposal}/acknowledge.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/replenishment/{proposal}/acknowledge", tag = "workflows",
    operation_id = "workflows_replenishment_acknowledge", summary = "Acknowledge NetSuite stock on order",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = AcknowledgeRequest,
    responses(
        (status = 200, body = Envelope<ReplenishProposal>, description = "Acknowledged"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
        (status = 409, body = MessageBody, description = "`proposal_state_changed`"),
        (status = 422, body = ValidationErrorBody, description = "Missing or too long reason"),
    ),
    security(("bearer" = []))
)]
pub async fn acknowledge(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<AcknowledgeRequest>,
) -> Result<Answer, AppError> {
    service::acknowledge(&state, &access, &id, input, key).await
}
