//! HTTP edge for /v1/workspace/{workspace}/workflows/ic-recon/runs (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{IcReconRun, IcReconRunCreated, IcReconRunQuery, IcReconRunRequest, IcReconRunSummary},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        list::{Page, Paginated},
        response::{Data, Envelope, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
    integrations::{PageQuery, connections::handlers::IntegrationView},
};

/// POST /workflows/ic-recon/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/ic-recon/runs", tag = "workflows",
    operation_id = "workflows_ic_recon_runs_create",
    summary = "Do two entities agree on their intercompany balance? Start a check",
    description = "Reads both entities' intercompany ledger lines up to the period end (reads only, one read per entity), matches them and opens a review case per difference. Amounts are compared and totalled per currency by the server, never converted. A second request for the same question while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = IcReconRunRequest,
    responses(
        (status = 202, body = Envelope<IcReconRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign entity"),
        (status = 422, body = UnprocessableBody, description = "Fields, or `entity_not_active`, `counterparty_not_set`"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<IcReconRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/ic-recon/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/ic-recon/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_ic_recon_runs_get",
    summary = "One intercompany check: each entity's data age, net per currency, differences",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("group_run" = Uuid, Path, description = "Group run id"),
        IcReconRunQuery,
    ),
    responses(
        (status = 200, body = Envelope<IcReconRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
        (status = 422, body = UnprocessableBody, description = "Unknown result filter"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
    Query(q): Query<IcReconRunQuery>,
) -> Result<Data<IcReconRun>, AppError> {
    Ok(Data(
        service::get(&state, access.workspace_id, &id, q.result.as_deref()).await?,
    ))
}

/// GET /workflows/ic-recon/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/ic-recon/runs", tag = "workflows",
    operation_id = "workflows_ic_recon_runs_list", summary = "Intercompany checks, newest first",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PageQuery),
    responses(
        (status = 200, body = Paginated<IcReconRunSummary>, description = "One page of runs"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Paginated<IcReconRunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    Ok(Json(
        service::list(&state, access.workspace_id, page).await?,
    ))
}
