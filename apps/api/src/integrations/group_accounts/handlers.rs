//! HTTP edge for /v1/workspace/{workspace}/group/accounts and …/entities/{entity}/account-map
//! (contracts §16.11).

use axum::extract::{Path, State};

use super::{
    dto::{AccountMap, AccountMapsInput, GroupAccount, GroupAccountsInput},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        json::ValidatedJson,
        response::{Data, Envelope, Message, MessageBody},
        workspace::Can,
    },
    integrations::connections::handlers::{IntegrationManage, IntegrationView},
};

/// GET /group/accounts.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/accounts", tag = "group",
    operation_id = "group_accounts_get", summary = "The group chart of accounts",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<GroupAccount>>, description = "Every group account, by code"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
) -> Result<Data<Vec<GroupAccount>>, AppError> {
    Ok(Data(service::list(&state, access.workspace_id).await?))
}

/// POST /group/accounts.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/accounts", tag = "group",
    operation_id = "group_accounts_update", summary = "Replace the group chart of accounts",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = GroupAccountsInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 409, body = MessageBody, description = "`entity_in_use`: a removed account is mapped or in a pack"),
        (status = 422, body = UnprocessableBody, description = "Invalid input"),
    ),
    security(("bearer" = []))
)]
pub async fn update(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(input): ValidatedJson<GroupAccountsInput>,
) -> Result<Message, AppError> {
    service::replace(&state, access.workspace_id, input).await?;
    Ok(Message("ok"))
}

/// GET /group/entities/{entity}/account-map.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/entities/{entity}/account-map", tag = "group",
    operation_id = "group_account_map_get", summary = "Which group account each of this entity's accounts rolls into",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Entity id")),
    responses(
        (status = 200, body = Envelope<Vec<AccountMap>>, description = "The map, by account"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace or entity"),
    ),
    security(("bearer" = []))
)]
pub async fn maps(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<Vec<AccountMap>>, AppError> {
    Ok(Data(service::maps(&state, access.workspace_id, &id).await?))
}

/// POST /group/entities/{entity}/account-map.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/entities/{entity}/account-map", tag = "group",
    operation_id = "group_account_map_update", summary = "Replace this entity's account map",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Entity id")),
    request_body = AccountMapsInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace or entity"),
        (status = 422, body = UnprocessableBody, description = "Invalid input or unknown group account"),
    ),
    security(("bearer" = []))
)]
pub async fn update_maps(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): Path<(String, String)>,
    ValidatedJson(input): ValidatedJson<AccountMapsInput>,
) -> Result<Message, AppError> {
    service::replace_maps(&state, access.workspace_id, &id, input).await?;
    Ok(Message("ok"))
}
