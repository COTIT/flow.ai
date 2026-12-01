//! HTTP edge for /v1/workspace/{workspace}/workflows/vendor-dedupe/runs (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        VendorDedupeRun, VendorDedupeRunCreated, VendorDedupeRunRequest, VendorDedupeRunSummary,
    },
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

/// POST /workflows/vendor-dedupe/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/vendor-dedupe/runs", tag = "workflows",
    operation_id = "workflows_vendor_dedupe_runs_create",
    summary = "Is the same supplier bill in two entities? Start a group vendor check",
    description = "Reads every entity's suppliers, supplier bank records and bills (reads only, one read per entity). Suggests supplier links by equal tax id or bank details for a person to confirm, and opens a review case for each bill of a confirmed supplier that has the same supplier invoice number, currency and amount in another entity. Bank numbers are kept only as the last 4 characters and a salted hash. Nothing is blocked or paid. A second request while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = VendorDedupeRunRequest,
    responses(
        (status = 202, body = Envelope<VendorDedupeRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace"),
        (status = 422, body = UnprocessableBody, description = "Body is not an object"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input: (), key }: Keyed<VendorDedupeRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, key).await
}

/// GET /workflows/vendor-dedupe/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/vendor-dedupe/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_vendor_dedupe_runs_get",
    summary = "One group vendor check: each entity's data age, links to confirm, possible duplicate bills",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("group_run" = Uuid, Path, description = "Group run id"),
    ),
    responses(
        (status = 200, body = Envelope<VendorDedupeRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<VendorDedupeRun>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/vendor-dedupe/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/vendor-dedupe/runs", tag = "workflows",
    operation_id = "workflows_vendor_dedupe_runs_list", summary = "Group vendor checks, newest first",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PageQuery),
    responses(
        (status = 200, body = Paginated<VendorDedupeRunSummary>, description = "One page of runs"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Paginated<VendorDedupeRunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    Ok(Json(
        service::list(&state, access.workspace_id, page).await?,
    ))
}
