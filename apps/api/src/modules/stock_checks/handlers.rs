//! HTTP edge for /v1/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes and
//! /workflows/stock-checks*.

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        StockCheck, StockCheckCreated, StockCheckGetQuery, StockCheckListQuery, StockCheckRequest,
        StockScope, StockScopesRequest,
    },
    service,
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::Paginated,
        response::{Data, Envelope, Message, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
};

permissions! {
    IntegrationView => "integration.view",
    IntegrationManage => "integration.manage",
}

/// GET /integrations/pairs/{pair}/stock-scopes.
#[utoipa::path(
    get, path = "/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes", tag = "integrations",
    operation_id = "integrations_stock_scopes_get", summary = "Get a stock pair's location scopes",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("pair" = Uuid, Path, description = "Pair id")),
    responses(
        (status = 200, body = Envelope<Vec<StockScope>>, description = "By NetSuite location"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-stock pair"),
    ),
    security(("bearer" = []))
)]
pub async fn scopes(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, pair)): Path<(String, String)>,
) -> Result<Data<Vec<StockScope>>, AppError> {
    Ok(Data(
        service::scopes(&state, access.workspace_id, &pair).await?,
    ))
}

/// POST /integrations/pairs/{pair}/stock-scopes.
#[utoipa::path(
    post, path = "/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes", tag = "integrations",
    operation_id = "integrations_stock_scopes_update", summary = "Save a stock pair's location scopes",
    description = "Upsert by `netsuite_location_id`; scopes not sent are deleted. A scope with check history cannot be deleted (`scope_in_use`).",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("pair" = Uuid, Path, description = "Pair id")),
    request_body = StockScopesRequest,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-stock pair"),
        (status = 409, body = MessageBody, description = "`scope_in_use`"),
        (status = 422, body = ValidationErrorBody, description = "Bad ids, label or repeated NetSuite location"),
    ),
    security(("bearer" = []))
)]
pub async fn save_scopes(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, pair)): Path<(String, String)>,
    ValidatedJson(list): ValidatedJson<StockScopesRequest>,
) -> Result<Message, AppError> {
    service::save_scopes(&state, access.workspace_id, &pair, list).await?;
    Ok(Message("ok"))
}

/// POST /workflows/stock-checks.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/stock-checks", tag = "workflows",
    operation_id = "workflows_stock_checks_create", summary = "Run a stock check now",
    description = "Read-only. A check already running for the pair answers with its id.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = StockCheckRequest,
    responses(
        (status = 202, body = Envelope<StockCheckCreated>, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-stock pair"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<StockCheckRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/stock-checks.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/stock-checks", tag = "workflows",
    operation_id = "workflows_stock_checks_list", summary = "List stock checks",
    params(("workspace" = Uuid, Path, description = "Workspace id"), StockCheckListQuery),
    responses(
        (status = 200, body = Paginated<StockCheck>, description = "One page, newest first; no lines"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Bad pair id"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<StockCheckListQuery>,
) -> Result<Json<Paginated<StockCheck>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/stock-checks/{stock_check}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/stock-checks/{stock_check}", tag = "workflows",
    operation_id = "workflows_stock_checks_get", summary = "Get one stock check with its lines",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("stock_check" = Uuid, Path, description = "Stock check id"),
        StockCheckGetQuery,
    ),
    responses(
        (status = 200, body = Envelope<StockCheck>, description = "The check and its lines"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign check"),
        (status = 422, body = ValidationErrorBody, description = "Unknown result"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
    Query(q): Query<StockCheckGetQuery>,
) -> Result<Data<StockCheck>, AppError> {
    Ok(Data(
        service::get(&state, access.workspace_id, &id, q).await?,
    ))
}
