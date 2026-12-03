//! HTTP edge for /v1/workspace/{workspace}/workflows/matches*, /review-cases*, pair tolerances.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    dto::{
        CaseDecideRequest, CaseListQuery, MatchDetail, MatchListQuery, MatchSummary, ReviewCase,
        Tolerance, TolerancesRequest,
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
    IntegrationReconcile => "integration.reconcile",
    IntegrationManage => "integration.manage",
}

/// GET /workflows/matches.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/matches", tag = "workflows",
    operation_id = "workflows_matches_list", summary = "List PO, receipt and bill matches",
    description = "Latest comparison per purchase order; read-only. A failed read shows `unverifiable`.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), MatchListQuery),
    responses(
        (status = 200, body = Paginated<MatchSummary>, description = "One page, newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown result or bad pair id"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<MatchListQuery>,
) -> Result<Json<Paginated<MatchSummary>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/matches/{po_ref}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/matches/{po_ref}", tag = "workflows",
    operation_id = "workflows_matches_get", summary = "Get one PO's match",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("po_ref" = String, Path, description = "Percent-encoded `odoo:<connection>:purchase.order:<id>`"),
    ),
    responses(
        (status = 200, body = Envelope<MatchDetail>, description = "Latest run with its lines"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign PO"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, po_ref)): Path<(String, String)>,
) -> Result<Data<MatchDetail>, AppError> {
    Ok(Data(
        service::get(&state, access.workspace_id, &po_ref).await?,
    ))
}

/// POST /workflows/matches/{po_ref}/rerun.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/matches/{po_ref}/rerun", tag = "workflows",
    operation_id = "workflows_matches_rerun", summary = "Read and compare a PO again",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("po_ref" = String, Path, description = "Percent-encoded `odoo:<connection>:purchase.order:<id>`"),
    ),
    responses(
        (status = 202, body = MessageBody, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign PO"),
    ),
    security(("bearer" = []))
)]
pub async fn rerun(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, po_ref)): Path<(String, String)>,
) -> Result<(StatusCode, Message), AppError> {
    service::rerun(&state, access.workspace_id, &po_ref).await?;
    Ok((StatusCode::ACCEPTED, Message("ok")))
}

/// GET /review-cases.
#[utoipa::path(
    get, path = "/workspace/{workspace}/review-cases", tag = "review_cases",
    operation_id = "review_cases_list", summary = "List review cases",
    params(("workspace" = Uuid, Path, description = "Workspace id"), CaseListQuery),
    responses(
        (status = 200, body = Paginated<ReviewCase>, description = "One page, newest first"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`, or `integration.reconcile` for a `wf18_bank_change` filter"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown workflow key or status"),
    ),
    security(("bearer" = []))
)]
pub async fn cases(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<CaseListQuery>,
) -> Result<Json<Paginated<ReviewCase>>, AppError> {
    let bank = access.allows("integration.reconcile");
    Ok(Json(
        service::cases(&state, access.workspace_id, q, bank).await?,
    ))
}

/// GET /review-cases/{case}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/review-cases/{case}", tag = "review_cases",
    operation_id = "review_cases_get", summary = "Get one review case",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("case" = Uuid, Path, description = "Case id")),
    responses(
        (status = 200, body = Envelope<ReviewCase>, description = "The case"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign case"),
    ),
    security(("bearer" = []))
)]
pub async fn case_one(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<ReviewCase>, AppError> {
    Ok(Data(
        service::case_one(
            &state,
            access.workspace_id,
            &id,
            access.allows("integration.reconcile"),
        )
        .await?,
    ))
}

/// POST /review-cases/{case}/decide.
#[utoipa::path(
    post, path = "/workspace/{workspace}/review-cases/{case}/decide", tag = "review_cases",
    operation_id = "review_cases_decide", summary = "Accept a variance or request a correction",
    description = "Refused with `snapshot_stale` when the source record changed after the check the person saw, or cannot be read now.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("case" = Uuid, Path, description = "Case id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = CaseDecideRequest,
    responses(
        (status = 200, body = Envelope<ReviewCase>, description = "Decided"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`, or `four_eyes_required` (WF-18: the only confirming call-back is the decider's own)"),
        (status = 404, body = MessageBody, description = "Unknown or foreign case"),
        (status = 409, body = MessageBody, description = "`snapshot_stale`, `review_case_already_decided`, or `callback_required` (WF-18 accept without a confirming call-back)"),
        (status = 422, body = ValidationErrorBody, description = "Bad decision, reason or snapshot"),
    ),
    security(("bearer" = []))
)]
pub async fn decide(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<CaseDecideRequest>,
) -> Result<Answer, AppError> {
    service::decide(&state, &access, &id, input, key).await
}

/// GET /integrations/pairs/{pair}/tolerances.
#[utoipa::path(
    get, path = "/workspace/{workspace}/integrations/pairs/{pair}/tolerances", tag = "integrations",
    operation_id = "integrations_tolerances_get", summary = "Get a matching pair's tolerances",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("pair" = Uuid, Path, description = "Pair id")),
    responses(
        (status = 200, body = Envelope<Vec<Tolerance>>, description = "Per currency; none = exact"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-matching pair"),
    ),
    security(("bearer" = []))
)]
pub async fn tolerances(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, pair)): Path<(String, String)>,
) -> Result<Data<Vec<Tolerance>>, AppError> {
    Ok(Data(
        service::tolerances(&state, access.workspace_id, &pair).await?,
    ))
}

/// POST /integrations/pairs/{pair}/tolerances.
#[utoipa::path(
    post, path = "/workspace/{workspace}/integrations/pairs/{pair}/tolerances", tag = "integrations",
    operation_id = "integrations_tolerances_update", summary = "Replace a matching pair's tolerances",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("pair" = Uuid, Path, description = "Pair id")),
    request_body = TolerancesRequest,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown, foreign or non-matching pair"),
        (status = 422, body = ValidationErrorBody, description = "Negative or unreadable numbers, repeated currency"),
    ),
    security(("bearer" = []))
)]
pub async fn save_tolerances(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, pair)): Path<(String, String)>,
    ValidatedJson(list): ValidatedJson<TolerancesRequest>,
) -> Result<Message, AppError> {
    service::save_tolerances(&state, access.workspace_id, &pair, list).await?;
    Ok(Message("ok"))
}
