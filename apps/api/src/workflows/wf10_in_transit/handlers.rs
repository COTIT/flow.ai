//! HTTP edge for /v1/workspace/{workspace}/group/in-transit-rules and
//! /workflows/in-transit/runs (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        InTransitRule, InTransitRulesInput, InTransitRun, InTransitRunCreated, InTransitRunQuery,
        InTransitRunRequest, InTransitRunSummary,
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

/// GET /group/in-transit-rules.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/in-transit-rules", tag = "group",
    operation_id = "group_in_transit_rules_get",
    summary = "Which entity ships to which, and how the receipt names the shipment",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<InTransitRule>>, description = "The rules, one per direction"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn rules(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
) -> Result<Data<Vec<InTransitRule>>, AppError> {
    Ok(Data(service::rules(&state, access.workspace_id).await?))
}

/// POST /group/in-transit-rules.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/in-transit-rules", tag = "group",
    operation_id = "group_in_transit_rules_update", summary = "Replace the in-transit rules",
    description = "Full replace by direction (shipping entity, receiving entity); directions left out are removed with their past lines. Both entities must name each other as counterparties first. Kept in Sayla only; nothing is written to an ERP.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = InTransitRulesInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Invalid rules, an entity of another group, or counterparties not set up both ways"),
    ),
    security(("bearer" = []))
)]
pub async fn update_rules(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(rows): ValidatedJson<InTransitRulesInput>,
) -> Result<Message, AppError> {
    service::replace_rules(&state, &access, rows).await?;
    Ok(Message("ok"))
}

/// POST /workflows/in-transit/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/in-transit/runs", tag = "workflows",
    operation_id = "workflows_in_transit_runs_create",
    summary = "What is on the way between our entities? Start an in-transit check",
    description = "Reads each entity's shipments to and receipts from its group partners (reads only, one read per entity). The server links them by the rule, counts shipped, received and open quantities as of the cut-off date, and opens one review case per shipment that is late past the window or over-received, on the receiving entity. Nothing is booked in an ERP. A second request for the same question while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = InTransitRunRequest,
    responses(
        (status = 202, body = Envelope<InTransitRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Fields, no rule set up, or `entity_not_active`"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<InTransitRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/in-transit/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/in-transit/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_in_transit_runs_get",
    summary = "One in-transit check: each entity's data age, shipped, received and open per line",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("group_run" = Uuid, Path, description = "Group run id"),
        InTransitRunQuery,
    ),
    responses(
        (status = 200, body = Envelope<InTransitRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
        (status = 422, body = UnprocessableBody, description = "Unknown state filter"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
    Query(q): Query<InTransitRunQuery>,
) -> Result<Data<InTransitRun>, AppError> {
    Ok(Data(
        service::get(&state, access.workspace_id, &id, q.state.as_deref()).await?,
    ))
}

/// GET /workflows/in-transit/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/in-transit/runs", tag = "workflows",
    operation_id = "workflows_in_transit_runs_list", summary = "In-transit checks, newest first",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PageQuery),
    responses(
        (status = 200, body = Paginated<InTransitRunSummary>, description = "One page of runs"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Paginated<InTransitRunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    Ok(Json(
        service::list(&state, access.workspace_id, page).await?,
    ))
}
