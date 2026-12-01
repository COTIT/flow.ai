//! HTTP edge for /v1/workspace/{workspace}/workflows/definitions* and /workflows/runs* (WF-07).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    dto::{
        ListQuery, RunListQuery, ValidationReport, WorkflowCreateRequest, WorkflowCreated,
        WorkflowDefinition, WorkflowReasonRequest, WorkflowRun, WorkflowTestRun,
        WorkflowValidateRequest,
    },
    service::{self, Move},
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::Paginated,
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, KeyOnly, Keyed},
};

permissions! {
    IntegrationView => "integration.view",
    IntegrationManage => "integration.manage",
}

/// POST /workflows/definitions/validate.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/definitions/validate", tag = "workflows",
    operation_id = "workflows_definitions_validate", summary = "Check a workflow draft",
    description = "Read-only. Reports unknown steps, missing fields, the system that owns each step, steps that change data and live checks not passed yet.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = WorkflowValidateRequest,
    responses(
        (status = 200, body = Envelope<ValidationReport>, description = "The report"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "The spec is not an object"),
    ),
    security(("bearer" = []))
)]
pub async fn validate(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(spec): ValidatedJson<WorkflowValidateRequest>,
) -> Result<Data<ValidationReport>, AppError> {
    Ok(Data(
        service::report(&state, access.workspace_id, &spec).await?,
    ))
}

/// POST /workflows/definitions.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/definitions", tag = "workflows",
    operation_id = "workflows_definitions_create", summary = "Save a workflow draft",
    description = "A new key creates the workflow and version 1; an existing key adds the next draft version. Nothing runs until another person publishes it.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = WorkflowCreateRequest,
    responses(
        (status = 201, body = Envelope<WorkflowCreated>, description = "Saved as a draft"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Bad key, title or steps"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(input): ValidatedJson<WorkflowCreateRequest>,
) -> Result<(StatusCode, Data<WorkflowCreated>), AppError> {
    Ok((
        StatusCode::CREATED,
        Data(service::create(&state, &access, input).await?),
    ))
}

/// GET /workflows/definitions.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/definitions", tag = "workflows",
    operation_id = "workflows_definitions_list", summary = "List workflows",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<WorkflowDefinition>, description = "One page, newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<WorkflowDefinition>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/definitions/{definition}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/definitions/{definition}", tag = "workflows",
    operation_id = "workflows_definitions_get", summary = "Get a workflow with its versions",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("definition" = Uuid, Path, description = "Workflow id")),
    responses(
        (status = 200, body = Envelope<WorkflowDefinition>, description = "Versions newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workflow"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<WorkflowDefinition>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/definitions/{definition}/versions/{version}/test.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/test", tag = "workflows",
    operation_id = "workflows_definitions_test", summary = "Test a workflow version",
    description = "Dry run: reads at most the newest order and its delivery state; never writes to Odoo or NetSuite (`writes` is always 0).",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("definition" = Uuid, Path, description = "Workflow id"),
        ("version" = i32, Path, description = "Version number"),
    ),
    responses(
        (status = 200, body = Envelope<WorkflowTestRun>, description = "What each step would do now"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workflow or version"),
        (status = 422, body = MessageBody, description = "`definition_invalid`"),
    ),
    security(("bearer" = []))
)]
pub async fn test(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, def, ver)): Path<(String, String, String)>,
) -> Result<Data<WorkflowTestRun>, AppError> {
    Ok(Data(
        service::test(&state, access.workspace_id, &def, &ver).await?,
    ))
}

/// POST /workflows/definitions/{definition}/versions/{version}/publish.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/publish", tag = "workflows",
    operation_id = "workflows_definitions_publish", summary = "Publish a workflow version",
    description = "Another person than the author publishes (four eyes). Steps that change data need their live check passed. A published version never changes; new orders run on the newest published version.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("definition" = Uuid, Path, description = "Workflow id"),
        ("version" = i32, Path, description = "Version number"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    responses(
        (status = 200, body = Envelope<WorkflowDefinition>, description = "Published"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`, or `four_eyes_required`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workflow or version"),
        (status = 409, body = MessageBody, description = "`version_already_published`"),
        (status = 422, body = MessageBody, description = "`definition_invalid` or `gate_not_passed`"),
    ),
    security(("bearer" = []))
)]
pub async fn publish(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, def, ver)): Path<(String, String, String)>,
    KeyOnly(key): KeyOnly,
) -> Result<Answer, AppError> {
    service::publish(&state, &access, &def, &ver, key).await
}

/// POST /workflows/definitions/{definition}/retire.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/definitions/{definition}/retire", tag = "workflows",
    operation_id = "workflows_definitions_retire", summary = "Retire a workflow",
    description = "No new runs start; runs in progress finish on their version.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("definition" = Uuid, Path, description = "Workflow id")),
    responses(
        (status = 200, body = Envelope<WorkflowDefinition>, description = "Retired"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workflow"),
    ),
    security(("bearer" = []))
)]
pub async fn retire(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<WorkflowDefinition>, AppError> {
    Ok(Data(
        service::retire(&state, access.workspace_id, &id).await?,
    ))
}

/// GET /workflows/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/runs", tag = "workflows",
    operation_id = "workflows_runs_list", summary = "List workflow runs",
    description = "`status` takes one status or a comma-separated list.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), RunListQuery),
    responses(
        (status = 200, body = Paginated<WorkflowRun>, description = "One page, newest first; no steps"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown status or bad workflow id"),
    ),
    security(("bearer" = []))
)]
pub async fn runs(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<RunListQuery>,
) -> Result<Json<Paginated<WorkflowRun>>, AppError> {
    Ok(Json(service::runs(&state, access.workspace_id, q).await?))
}

/// GET /workflows/runs/{run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/runs/{run}", tag = "workflows",
    operation_id = "workflows_runs_get", summary = "Get a workflow run with its steps",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("run" = Uuid, Path, description = "Run id")),
    responses(
        (status = 200, body = Envelope<WorkflowRun>, description = "Run with its step timeline"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn run(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<WorkflowRun>, AppError> {
    Ok(Data(service::run(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/runs/{run}/resume.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/runs/{run}/resume", tag = "workflows",
    operation_id = "workflows_runs_resume", summary = "Mark a hand-off or a wait done",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("run" = Uuid, Path, description = "Run id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = WorkflowReasonRequest,
    responses(
        (status = 200, body = Envelope<WorkflowRun>, description = "Resumed"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
        (status = 409, body = MessageBody, description = "`run_state_changed`"),
        (status = 422, body = ValidationErrorBody, description = "Missing or long reason"),
    ),
    security(("bearer" = []))
)]
pub async fn resume(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<WorkflowReasonRequest>,
) -> Result<Answer, AppError> {
    service::move_run(&state, &access, &id, Move::Resume, input, key).await
}

/// POST /workflows/runs/{run}/cancel.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/runs/{run}/cancel", tag = "workflows",
    operation_id = "workflows_runs_cancel", summary = "Cancel a workflow run",
    description = "Stops the run. Never undoes what a step already changed in another system.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("run" = Uuid, Path, description = "Run id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = WorkflowReasonRequest,
    responses(
        (status = 200, body = Envelope<WorkflowRun>, description = "Cancelled"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
        (status = 409, body = MessageBody, description = "`run_state_changed`"),
        (status = 422, body = ValidationErrorBody, description = "Missing or long reason"),
    ),
    security(("bearer" = []))
)]
pub async fn cancel(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<WorkflowReasonRequest>,
) -> Result<Answer, AppError> {
    service::move_run(&state, &access, &id, Move::Cancel, input, key).await
}
