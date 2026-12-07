//! HTTP edge for /v1/workspace/{workspace}/me/nav: the caller's own sidebar pins and recent pages.

use axum::extract::State;

use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        response::{Data, Envelope, MessageBody},
        workspace::WorkspaceAccess,
    },
    modules::nav_prefs::{
        dto::{NavPrefs, PinsBody, VisitBody},
        repo,
    },
};

/// GET /me/nav.
#[utoipa::path(
    get, path = "/workspace/{workspace}/me/nav", tag = "nav_prefs",
    operation_id = "nav_prefs_get",
    summary = "My sidebar: pinned pages and recent pages in this workspace",
    description = "The caller's own pins (max 3, their order) and recent pages (max 8, newest first). Empty lists before the first write. Any active member.",
    params(("workspace" = uuid::Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<NavPrefs>, description = "The prefs"),
        (status = 403, body = MessageBody, description = "Inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: WorkspaceAccess,
) -> Result<Data<NavPrefs>, AppError> {
    let prefs = repo::get(&state.db, access.workspace_id, access.user_id).await?;
    Ok(Data(prefs.unwrap_or_else(NavPrefs::empty)))
}

/// PUT /me/nav/pins.
#[utoipa::path(
    put, path = "/workspace/{workspace}/me/nav/pins", tag = "nav_prefs",
    operation_id = "nav_prefs_pins_set",
    summary = "Set my pinned sidebar pages (pin, unpin, reorder)",
    description = "Replaces the caller's pins with 0-3 distinct app paths (`^/[a-z0-9/_-]{0,80}$`, no leading `//`). Recent pages stay.",
    params(("workspace" = uuid::Uuid, Path, description = "Workspace id")),
    request_body = PinsBody,
    responses(
        (status = 200, body = Envelope<NavPrefs>, description = "The prefs after the change"),
        (status = 403, body = MessageBody, description = "Inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "More than 3 pins, a duplicate, or a bad path"),
    ),
    security(("bearer" = []))
)]
pub async fn set_pins(
    State(state): State<AppState>,
    access: WorkspaceAccess,
    ValidatedJson(pins): ValidatedJson<PinsBody>,
) -> Result<Data<NavPrefs>, AppError> {
    Ok(Data(
        repo::set_pins(&state.db, access.workspace_id, access.user_id, &pins).await?,
    ))
}

/// POST /me/nav/visits.
#[utoipa::path(
    post, path = "/workspace/{workspace}/me/nav/visits", tag = "nav_prefs",
    operation_id = "nav_prefs_visits_record",
    summary = "Record a page I opened (recent pages)",
    description = "Puts `href` first in the caller's recent pages, drops its older copy, keeps the 8 newest.",
    params(("workspace" = uuid::Uuid, Path, description = "Workspace id")),
    request_body = VisitBody,
    responses(
        (status = 200, body = Envelope<NavPrefs>, description = "The prefs after the visit"),
        (status = 403, body = MessageBody, description = "Inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Missing or bad path"),
    ),
    security(("bearer" = []))
)]
pub async fn record_visit(
    State(state): State<AppState>,
    access: WorkspaceAccess,
    ValidatedJson(href): ValidatedJson<VisitBody>,
) -> Result<Data<NavPrefs>, AppError> {
    Ok(Data(
        repo::record_visit(&state.db, access.workspace_id, access.user_id, &href).await?,
    ))
}
