//! HTTP edge for /v1/workspace/{workspace}/workflows/customer-view (contracts §16.11, W-13).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{CustomerView, RunCreated, RunInput, RunSummary, RunsQuery},
    run,
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        list::{Page, Paginated},
        response::{Data, Envelope, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
    integrations::connections::handlers::IntegrationView,
};

/// POST /workflows/customer-view/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/customer-view/runs", tag = "workflows",
    operation_id = "workflows_customer_view_runs_create", summary = "Ask what we shipped and billed to a group customer",
    description = "Reads orders, deliveries and invoices of the customer's confirmed records in every entity (read-only). A second ask with the same question while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = RunInput,
    responses(
        (status = 202, body = Envelope<RunCreated>, description = "Running (or already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace or party"),
        (status = 422, body = ValidationErrorBody, description = "Bad dates (at most 366 days)"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<RunInput>,
) -> Result<Answer, AppError> {
    run::create(&state, &access, input, key).await
}

/// GET /workflows/customer-view/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/customer-view/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_customer_view_runs_get", summary = "One group customer's documents across entities",
    description = "Totals and timeline are computed in SQL from each entity's read; each source says when its data was read. Only confirmed links count.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("group_run" = Uuid, Path, description = "Group run id")),
    responses(
        (status = 200, body = Envelope<CustomerView>, description = "The view (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<CustomerView>, AppError> {
    Ok(Data(run::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/customer-view/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/customer-view/runs", tag = "workflows",
    operation_id = "workflows_customer_view_runs_list", summary = "Past customer views",
    params(("workspace" = Uuid, Path, description = "Workspace id"), RunsQuery),
    responses(
        (status = 200, body = Paginated<RunSummary>, description = "Newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace"),
        (status = 422, body = ValidationErrorBody, description = "Bad paging"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<RunsQuery>,
) -> Result<Json<Paginated<RunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (rows, total) = run::list(&state, access.workspace_id, &page).await?;
    Ok(Json(Paginated::new(rows, total, page)))
}
