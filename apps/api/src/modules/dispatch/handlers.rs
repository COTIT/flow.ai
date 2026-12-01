//! HTTP edge for /v1/workspace/{workspace}/workflows/dispatch*.

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{DispatchCheckRequest, DispatchPlan, DispatchSubmitRequest, ListQuery},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody, ValidationErrorBody},
    http::{
        list::Paginated,
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
};

permissions! {
    IntegrationView => "integration.view",
}

/// POST /workflows/dispatch/checks.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/dispatch/checks", tag = "workflows",
    operation_id = "workflows_dispatch_check", summary = "Can this order ship? Check an order now",
    description = "Reads the sales order, its open delivery and free stock from the ERP (reads only) and stores a plan with the options it allows: `ship_all`, `split` (ship what is free now, backorder the rest) or `wait`. Quantities and options are computed by the server. A new check replaces an earlier unsubmitted plan of the same order.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = DispatchCheckRequest,
    responses(
        (status = 201, body = Envelope<DispatchPlan>, description = "The plan with lines and options"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign dispatch pair"),
        (status = 409, body = MessageBody, description = "`dispatch_in_progress`: the order already waits for approval or is being prepared"),
        (status = 422, body = UnprocessableBody, description = "Fields, or `pair_not_active`, `order_not_found`, `order_too_large`, `erp_unreachable`"),
    ),
    security(("bearer" = []))
)]
pub async fn check(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<DispatchCheckRequest>,
) -> Result<Answer, AppError> {
    service::check(&state, &access, input, key).await
}

/// GET /workflows/dispatch.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/dispatch", tag = "workflows",
    operation_id = "workflows_dispatch_list", summary = "List dispatch plans",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<DispatchPlan>, description = "One page, newest first (no lines)"),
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
) -> Result<Json<Paginated<DispatchPlan>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/dispatch/{plan}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/dispatch/{plan}", tag = "workflows",
    operation_id = "workflows_dispatch_get", summary = "Get one dispatch plan",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("plan" = Uuid, Path, description = "Plan id")),
    responses(
        (status = 200, body = Envelope<DispatchPlan>, description = "With lines, execution and ERP steps"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign plan"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<DispatchPlan>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/dispatch/{plan}/submit.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/dispatch/{plan}/submit", tag = "workflows",
    operation_id = "workflows_dispatch_submit", summary = "Choose how to dispatch an order",
    description = "`wait` closes the plan with no ERP change. `ship_all` and `split` create an approval request; nothing changes in the ERP until another person approves it.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("plan" = Uuid, Path, description = "Plan id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = DispatchSubmitRequest,
    responses(
        (status = 200, body = Envelope<DispatchPlan>, description = "Submitted"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign plan"),
        (status = 409, body = MessageBody, description = "`dispatch_plan_changed`"),
        (status = 422, body = UnprocessableBody, description = "Field, `dispatch_option_unavailable`, `dispatch_blocked` or `no_eligible_approver`"),
    ),
    security(("bearer" = []))
)]
pub async fn submit(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<DispatchSubmitRequest>,
) -> Result<Answer, AppError> {
    service::submit(&state, &access, &id, input, key).await
}
