//! HTTP edge for /v1/workspace/{workspace}/workflows/group-ar/runs and
//! /workflows/group-ar/statements/{party} (contracts §16.11).

use axum::extract::{Path, Query, State};

use super::{
    dto::{GroupArRun, GroupArRunCreated, GroupArRunRequest, GroupArStatement, StatementQuery},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        response::{Data, Envelope, MessageBody},
        workspace::Can,
    },
    idempotency::{Answer, Keyed},
    integrations::connections::handlers::IntegrationView,
};

/// POST /workflows/group-ar/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/group-ar/runs", tag = "workflows",
    operation_id = "workflows_group_ar_runs_create",
    summary = "Did a customer pay one entity for another entity's invoice? Start a group receivables check",
    description = "Reads open invoices and unapplied customer payments of confirmed group customers in every entity (reads only, one read per entity). An unapplied payment whose amount equals an open invoice of the same group customer in another entity, same currency, opens a review case. Sayla books no journal. A second request while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = GroupArRunRequest,
    responses(
        (status = 202, body = Envelope<GroupArRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party, or not a customer"),
        (status = 422, body = UnprocessableBody, description = "Invalid party id or date"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<GroupArRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/group-ar/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/group-ar/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_group_ar_runs_get",
    summary = "One group receivables check: each entity's data age and payments that probably belong to another entity's invoice",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("group_run" = Uuid, Path, description = "Group run id")),
    responses(
        (status = 200, body = Envelope<GroupArRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<GroupArRun>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/group-ar/statements/{party}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/group-ar/statements/{party}", tag = "workflows",
    operation_id = "workflows_group_ar_statement_get",
    summary = "One group customer's statement: open invoices of every entity, aged per currency",
    description = "From the latest finished group receivables run that covers the customer. Ageing buckets 0-30, 31-60, 61-90 and 91+ days past the due date (the invoice date when there is none), summed in SQL per currency; never converted.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("party" = Uuid, Path, description = "Group customer id"),
        StatementQuery,
    ),
    responses(
        (status = 200, body = Envelope<GroupArStatement>, description = "The statement; empty with `group_run_id` null before the first finished run"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party, or not a customer"),
        (status = 422, body = UnprocessableBody, description = "Invalid `as_of` date"),
    ),
    security(("bearer" = []))
)]
pub async fn statement(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, party)): Path<(String, String)>,
    Query(q): Query<StatementQuery>,
) -> Result<Data<GroupArStatement>, AppError> {
    let as_of = q.parse()?;
    Ok(Data(
        service::statement(&state, access.workspace_id, &party, as_of).await?,
    ))
}
