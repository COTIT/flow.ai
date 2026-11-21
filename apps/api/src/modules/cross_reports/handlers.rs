//! HTTP edge for /v1/workspace/{workspace}/reports/cross/*.

use axum::extract::{Path, Query, State};

use super::{
    dto::{
        DefinitionCreateRequest, DefinitionCreated, ReportDefinition, ReportRun, ReportTemplate,
        RunCreateRequest, RunCreated, RunQuery, templates as all_templates,
    },
    service,
};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
};

permissions! {
    IntegrationView => "integration.view",
}

/// GET /reports/cross/templates.
#[utoipa::path(
    get, path = "/workspace/{workspace}/reports/cross/templates", tag = "reports_cross",
    operation_id = "reports_cross_templates_list", summary = "List cross-ERP report templates",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<ReportTemplate>>, description = "Both templates"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn templates(_access: Can<IntegrationView>) -> Data<Vec<ReportTemplate>> {
    Data(all_templates())
}

/// POST /reports/cross/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/reports/cross/runs", tag = "reports_cross",
    operation_id = "reports_cross_runs_create", summary = "Start a cross-ERP report run",
    description = "Queues one read of Odoo and NetSuite and a join; read-only on both sides. Dates are days in the workspace time zone. Any key other than `template_key`, `pair_id`, `date_from`, `date_to` fails on `params`.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = RunCreateRequest,
    responses(
        (status = 202, body = Envelope<RunCreated>, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign, inactive or non-report pair"),
        (status = 422, body = ValidationErrorBody, description = "Unknown template, bad dates, extra keys (`params`)"),
    ),
    security(("bearer" = []))
)]
pub async fn create_run(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<RunCreateRequest>,
) -> Result<Answer, AppError> {
    service::create_run(&state, &access, input, key).await
}

/// GET /reports/cross/runs/{run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/reports/cross/runs/{run}", tag = "reports_cross",
    operation_id = "reports_cross_runs_get", summary = "Get a cross-ERP report run",
    description = "Totals are summed per currency and match state at read time. Odoo amounts are operational; NetSuite holds final accounting values.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("run" = Uuid, Path, description = "Report run id"),
        RunQuery,
    ),
    responses(
        (status = 200, body = Envelope<ReportRun>, description = "The run with one page of rows"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
        (status = 422, body = ValidationErrorBody, description = "Unknown match state"),
    ),
    security(("bearer" = []))
)]
pub async fn get_run(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
    Query(q): Query<RunQuery>,
) -> Result<Data<ReportRun>, AppError> {
    Ok(Data(
        service::get_run(&state, access.workspace_id, &id, q).await?,
    ))
}

/// POST /reports/cross/definitions.
#[utoipa::path(
    post, path = "/workspace/{workspace}/reports/cross/definitions", tag = "reports_cross",
    operation_id = "reports_cross_definitions_create", summary = "Save a cross-ERP report definition",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = DefinitionCreateRequest,
    responses(
        (status = 201, body = Envelope<DefinitionCreated>, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign, inactive or non-report pair"),
        (status = 422, body = ValidationErrorBody, description = "Unknown template, bad dates, extra keys (`params`)"),
    ),
    security(("bearer" = []))
)]
pub async fn create_definition(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    ValidatedJson(input): ValidatedJson<DefinitionCreateRequest>,
) -> Result<Answer, AppError> {
    service::create_definition(&state, &access, input).await
}

/// GET /reports/cross/definitions.
#[utoipa::path(
    get, path = "/workspace/{workspace}/reports/cross/definitions", tag = "reports_cross",
    operation_id = "reports_cross_definitions_list", summary = "List cross-ERP report definitions",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<ReportDefinition>>, description = "Newest first, at most 200"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn list_definitions(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
) -> Result<Data<Vec<ReportDefinition>>, AppError> {
    Ok(Data(
        service::list_definitions(&state, access.workspace_id).await?,
    ))
}
