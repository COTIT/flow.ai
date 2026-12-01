//! HTTP edge for /v1/workspace/{workspace}/group/parties/{party}/credit-limits and
//! /workflows/credit-exposure/runs (contracts §16.11).

use axum::extract::{Path, State};

use super::{
    dto::{CreditExposure, CreditLimit, CreditLimitsInput, RunCreated, RunInput},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        json::ValidatedJson,
        response::{Data, Envelope, Message, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
    integrations::connections::handlers::{IntegrationManage, IntegrationView},
};

/// GET /group/parties/{party}/credit-limits.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/parties/{party}/credit-limits", tag = "group",
    operation_id = "group_credit_limits_get", summary = "A group customer's credit limits per currency",
    description = "Limits live in Sayla only; nothing is pushed into an ERP. Amounts are minor units.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("party" = Uuid, Path, description = "Group party id")),
    responses(
        (status = 200, body = Envelope<Vec<CreditLimit>>, description = "The limits, by currency"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party"),
    ),
    security(("bearer" = []))
)]
pub async fn limits(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, party)): Path<(String, String)>,
) -> Result<Data<Vec<CreditLimit>>, AppError> {
    Ok(Data(
        service::limits(&state, access.workspace_id, &party).await?,
    ))
}

/// POST /group/parties/{party}/credit-limits.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/parties/{party}/credit-limits", tag = "group",
    operation_id = "group_credit_limits_update", summary = "Replace a group customer's credit limits",
    description = "Full replace by currency; currencies left out are removed. Kept in Sayla only (D-W16).",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("party" = Uuid, Path, description = "Group party id")),
    request_body = CreditLimitsInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party"),
        (status = 422, body = UnprocessableBody, description = "Invalid limits, or the party is not a customer"),
    ),
    security(("bearer" = []))
)]
pub async fn update_limits(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, party)): Path<(String, String)>,
    ValidatedJson(rows): ValidatedJson<CreditLimitsInput>,
) -> Result<Message, AppError> {
    service::replace_limits(&state, &access, &party, rows).await?;
    Ok(Message("ok"))
}

/// POST /workflows/credit-exposure/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/credit-exposure/runs", tag = "workflows",
    operation_id = "workflows_credit_exposure_runs_create",
    summary = "Can this group customer take more? Start a credit exposure check",
    description = "Reads open invoices and open orders of the customer's confirmed records in every entity (reads only, one read per entity). Exposure per currency is summed in SQL and compared with the group limit; no currency conversion. A second request while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = RunInput,
    responses(
        (status = 202, body = Envelope<RunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party, or not a customer"),
        (status = 422, body = UnprocessableBody, description = "Invalid party id"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<RunInput>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/credit-exposure/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/credit-exposure/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_credit_exposure_runs_get",
    summary = "One credit exposure check: each entity's data age and exposure per currency against the limit",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("group_run" = Uuid, Path, description = "Group run id")),
    responses(
        (status = 200, body = Envelope<CreditExposure>, description = "The check (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<CreditExposure>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}
