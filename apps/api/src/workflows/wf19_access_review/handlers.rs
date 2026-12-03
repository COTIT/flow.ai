//! HTTP edge for /v1/workspace/{workspace}/group/access-rights and
//! /workflows/access-review/runs (contracts §16.11). All need `integration.manage` (D-W17).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        AccessReviewRun, AccessReviewRunCreated, AccessReviewRunRequest, AccessReviewRunSummary,
        AccessRights, AccessRightsInput,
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
    integrations::{PageQuery, connections::handlers::IntegrationManage},
};

/// GET /group/access-rights.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/access-rights", tag = "group",
    operation_id = "group_access_rights_get",
    summary = "Which ERP groups give which right, and which rights one person must not hold together",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<AccessRights>, description = "Rights and conflict rules"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn rights(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
) -> Result<Data<AccessRights>, AppError> {
    Ok(Data(service::rights(&state, access.workspace_id).await?))
}

/// POST /group/access-rights.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/access-rights", tag = "group",
    operation_id = "group_access_rights_update", summary = "Replace the rights and conflict rules",
    description = "Full replace. Rights are kept by label (a kept label keeps its id); rules name two rights of the same body by label. Rights and rules left out are removed, and open cases of a removed rule are closed as superseded. Kept in Sayla only; nothing is written to an ERP.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = AccessRightsInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Invalid rights or rules, or an entity of another group"),
    ),
    security(("bearer" = []))
)]
pub async fn update_rights(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(input): ValidatedJson<AccessRightsInput>,
) -> Result<Message, AppError> {
    service::replace(&state, access.workspace_id, input).await?;
    Ok(Message("ok"))
}

/// POST /workflows/access-review/runs.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/access-review/runs", tag = "workflows",
    operation_id = "workflows_access_review_runs_create",
    summary = "Who holds rights that must not go together? Start an access review",
    description = "Reads every entity's users and their groups or roles (reads only, one read per entity). Suggests person links by equal e-mail domain and name for a person to confirm, and opens a review case for each confirmed person who holds both rights of a conflict rule through active users, in one ERP or several. Nothing is changed in any ERP. A second request while one runs answers with that run.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = AccessReviewRunRequest,
    responses(
        (status = 202, body = Envelope<AccessReviewRunCreated>, description = "The run started (or the one already running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 422, body = UnprocessableBody, description = "Body is not an object"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Keyed { input: (), key }: Keyed<AccessReviewRunRequest>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, key).await
}

/// GET /workflows/access-review/runs/{group_run}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/access-review/runs/{group_run}", tag = "workflows",
    operation_id = "workflows_access_review_runs_get",
    summary = "One access review: each entity's data age, people to link, conflicting rights",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("group_run" = Uuid, Path, description = "Group run id"),
    ),
    responses(
        (status = 200, body = Envelope<AccessReviewRun>, description = "The run (also while running)"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign run"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<AccessReviewRun>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// GET /workflows/access-review/runs.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/access-review/runs", tag = "workflows",
    operation_id = "workflows_access_review_runs_list", summary = "Access reviews, newest first",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PageQuery),
    responses(
        (status = 200, body = Paginated<AccessReviewRunSummary>, description = "One page of runs"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Query(q): Query<PageQuery>,
) -> Result<Json<Paginated<AccessReviewRunSummary>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    Ok(Json(
        service::list(&state, access.workspace_id, page).await?,
    ))
}
