//! HTTP edge for /v1/workspace/{workspace}/workflows/ic-orders* (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    dto::{IcOrderScanRequest, IcOrderSubmitRequest},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::Paginated,
        response::{Data, Envelope, Message, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
    workflows::wf13_ic_bill::dto::{IcProposal, ListQuery},
};

permissions! {
    IntegrationView => "integration.view",
    IntegrationApprove => "integration.approve",
}

/// GET /workflows/ic-orders.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/ic-orders", tag = "workflows",
    operation_id = "workflows_ic_orders_list", summary = "List intercompany order proposals",
    description = "One proposal per confirmed purchase order to an intercompany vendor: the draft sales order Sayla would create in the seller entity at the purchase order's price.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<IcProposal>, description = "One page, newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown status"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<IcProposal>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/ic-orders/{proposal}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/ic-orders/{proposal}", tag = "workflows",
    operation_id = "workflows_ic_orders_get",
    summary = "One intercompany purchase order and the draft sales order Sayla proposes for it",
    description = "Lines, mapped ids, the untaxed amount copied exactly from the purchase order, the live gate of the seller's ERP, and the execution once approved.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("proposal" = Uuid, Path, description = "Proposal id"),
    ),
    responses(
        (status = 200, body = Envelope<IcProposal>, description = "The proposal"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<IcProposal>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/ic-orders/scan.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/ic-orders/scan", tag = "workflows",
    operation_id = "workflows_ic_orders_scan", summary = "Read intercompany purchase orders now",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = IcOrderScanRequest,
    responses(
        (status = 202, body = MessageBody, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-WF-16 pair"),
        (status = 422, body = UnprocessableBody, description = "Missing or bad pair id, or `counterparty_not_set`"),
    ),
    security(("bearer" = []))
)]
pub async fn scan(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    ValidatedJson(pair): ValidatedJson<IcOrderScanRequest>,
) -> Result<(StatusCode, Message), AppError> {
    service::scan(&state, access.workspace_id, pair).await?;
    Ok((StatusCode::ACCEPTED, Message("ok")))
}

/// POST /workflows/ic-orders/{proposal}/submit.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/ic-orders/{proposal}/submit", tag = "workflows",
    operation_id = "workflows_ic_orders_submit",
    summary = "Ask another person to approve a draft sales order in the seller entity",
    description = "Repeat the target entity and amount shown. The ERP is untouched until another person approves; then Sayla creates one draft sales order (never confirmed).",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("proposal" = Uuid, Path, description = "Proposal id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = IcOrderSubmitRequest,
    responses(
        (status = 200, body = Envelope<IcProposal>, description = "Sent for approval"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
        (status = 409, body = MessageBody, description = "`proposal_state_changed`"),
        (status = 422, body = UnprocessableBody, description = "Fields, `gate_not_passed` or `no_eligible_approver`"),
    ),
    security(("bearer" = []))
)]
pub async fn submit(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<IcOrderSubmitRequest>,
) -> Result<Answer, AppError> {
    service::submit(&state, &access, &id, input, key).await
}
