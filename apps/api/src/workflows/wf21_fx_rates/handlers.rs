//! HTTP edge for /v1/workspace/{workspace}/group/fx-tolerances and /workflows/fx-rates/runs
//! (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        FxRatesRun, FxRatesRunCreated, FxRatesRunRequest, FxRatesRunSummary, FxTolerance,
        FxTolerancesInput,
    },
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        json::ValidatedJson,
        list::{Page, Paginated},
        response::{Data, Envelope, Message, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
    integrations::{
        PageQuery,
        connections::handlers::{IntegrationManage, IntegrationView},
    },
};

/// GET /group/fx-tolerances.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/fx-tolerances", tag = "group",
    operation_id = "group_fx_tolerances_get",
    summary = "How far our entities' exchange rates may differ, per currency pair",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<FxTolerance>>, description = "The tolerances; a pair without one must match exactly"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn tolerances(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
) -> Result<Data<Vec<FxTolerance>>, AppError> {
    Ok(Data(
        service::tolerances(&state, access.workspace_id).await?,
    ))
}

/// POST /group/fx-tolerances.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/fx-tolerances", tag = "group",
    operation_id = "group_fx_tolerances_update", summary = "Replace the exchange-rate tolerances",
    description = "Full replace by pair; pairs left out are removed. A tolerance is the highest spread allowed, in percent of the lowest rate (0 to 100). Kept in Sayla only; no rate is written to an ERP.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = FxTolerancesInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Invalid pairs or tolerances, or a pair listed twice"),
    ),
    security(("bearer" = []))
)]
pub async fn update_tolerances(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(rows): ValidatedJson<FxTolerancesInput>,
) -> Result<Message, AppError> {
    service::replace(&state, &access, rows).await?;
    Ok(Message("ok"))
}

/// POST /workflows/fx-rates/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/fx-rates/runs", tag = "workflows",
    operation_id = "workflows_fx_rates_runs_create",
    summary = "Do our ERPs use the same exchange rates? Start a rate check for one date",
    description = "Reads each entity's exchange rates dated that day (reads only, one read per entity). The server turns every rate into \"1 base = rate quote\", compares the entities per pair against the group tolerance, and opens one review case per pair beyond it. A missing rate is listed, not cased. Sayla never picks or writes a rate. A second request for the same question while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = FxRatesRunRequest,
    responses(
        (status = 202, body = Envelope<FxRatesRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Invalid date or pairs"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<FxRatesRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/fx-rates/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/fx-rates/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_fx_rates_runs_get",
    summary = "One rate check: each entity's data age and its rate per currency pair",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("group_run" = Uuid, Path, description = "Group run id"),
    ),
    responses(
        (status = 200, body = Envelope<FxRatesRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<FxRatesRun>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/fx-rates/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/fx-rates/runs", tag = "workflows",
    operation_id = "workflows_fx_rates_runs_list", summary = "Exchange-rate checks, newest first",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PageQuery),
    responses(
        (status = 200, body = Paginated<FxRatesRunSummary>, description = "One page of runs"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Paginated<FxRatesRunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    Ok(Json(
        service::list(&state, access.workspace_id, page).await?,
    ))
}
