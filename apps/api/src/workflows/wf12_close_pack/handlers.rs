//! HTTP edge for /v1/workspace/{workspace}/workflows/close-packs (contracts §16.11).

use axum::{
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
};

use super::{
    dto::{ClosePack, ClosePackCreated, ClosePackRequest},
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

/// POST /workflows/close-packs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/close-packs", tag = "workflows",
    operation_id = "workflows_close_packs_create",
    summary = "Is the group pack ready for a period end? Prepare it",
    description = "Reads every active entity's posted ledger up to the period end (reads only, one read per entity) and builds a management pack: each entity's trial balance, unmapped accounts, a group trial balance per group account and currency (no conversion) and the intercompany eliminations from WF-09 as a list. Sayla posts nothing. A second request for the same period while one is collecting answers with that pack.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = ClosePackRequest,
    responses(
        (status = 202, body = Envelope<ClosePackCreated>, description = "The pack started (or the one already collecting)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Fields, or `entity_not_active` (no active entity)"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Keyed { input, key }: Keyed<ClosePackRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/close-packs/{close_pack}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/close-packs/{close_pack}", tag = "workflows",
    operation_id = "workflows_close_packs_get",
    summary = "One group close pack: each entity's data age, unmapped accounts, group totals per currency",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("close_pack" = Uuid, Path, description = "Close pack id"),
    ),
    responses(
        (status = 200, body = Envelope<ClosePack>, description = "The pack (also while collecting)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign pack"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<ClosePack>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/close-packs/{close_pack}/csv.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/close-packs/{close_pack}/csv", tag = "workflows",
    operation_id = "workflows_close_packs_csv",
    summary = "The pack's group trial balance as CSV (the screen's rows)",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("close_pack" = Uuid, Path, description = "Close pack id"),
    ),
    responses(
        (status = 200, content_type = "text/csv", body = String, description = "group_account_code,group_account_name,currency,debit,credit"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign pack"),
    ),
    security(("bearer" = []))
)]
pub async fn csv(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let (end, body) = service::csv(&state, access.workspace_id, &id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"group-close-pack-{end}.csv\""),
            ),
        ],
        body,
    )
        .into_response())
}
