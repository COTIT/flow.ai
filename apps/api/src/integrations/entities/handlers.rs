//! HTTP edge for /v1/workspace/{workspace}/group/entities (contracts §16.11).

use axum::extract::{Path, State};

use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        json::ValidatedJson,
        response::{Data, Envelope, Message, MessageBody},
        workspace::Can,
    },
    integrations::{
        connections::handlers::{IntegrationManage, IntegrationView},
        entities::{
            dto::{CounterpartiesInput, Counterparty, EntitiesInput, Entity},
            service,
        },
    },
};

/// `{workspace}` + `{entity}`; the id stays raw so a malformed one is a 404.
type EntityPath = Path<(String, String)>;

/// GET /group/entities.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/entities", tag = "group",
    operation_id = "group_entities_list", summary = "List the group's legal entities",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, body = Envelope<Vec<Entity>>, description = "Every entity, by legal name"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
) -> Result<Data<Vec<Entity>>, AppError> {
    Ok(Data(service::list(&state, access.workspace_id).await?))
}

/// POST /group/entities.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/entities", tag = "group",
    operation_id = "group_entities_update", summary = "Replace the group's legal entities",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = EntitiesInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace"),
        (status = 409, body = MessageBody, description = "`entity_in_use`: a removed entity has history"),
        (status = 422, body = UnprocessableBody, description = "Invalid input"),
    ),
    security(("bearer" = []))
)]
pub async fn update(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    ValidatedJson(input): ValidatedJson<EntitiesInput>,
) -> Result<Message, AppError> {
    service::replace(&state, access.workspace_id, access.user_id, input).await?;
    Ok(Message("ok"))
}

/// GET /group/entities/{entity}/counterparties.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/entities/{entity}/counterparties", tag = "group",
    operation_id = "group_counterparties_get", summary = "How other entities appear in this entity's books",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Entity id")),
    responses(
        (status = 200, body = Envelope<Vec<Counterparty>>, description = "The counterparties"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace or entity"),
    ),
    security(("bearer" = []))
)]
pub async fn counterparties(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): EntityPath,
) -> Result<Data<Vec<Counterparty>>, AppError> {
    Ok(Data(
        service::counterparties(&state, access.workspace_id, &id).await?,
    ))
}

/// POST /group/entities/{entity}/counterparties.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/entities/{entity}/counterparties", tag = "group",
    operation_id = "group_counterparties_update", summary = "Replace this entity's counterparties",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Entity id")),
    request_body = CounterpartiesInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing integration permission"),
        (status = 404, body = MessageBody, description = "Unknown workspace or entity"),
        (status = 422, body = UnprocessableBody, description = "Invalid input"),
    ),
    security(("bearer" = []))
)]
pub async fn update_counterparties(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, id)): EntityPath,
    ValidatedJson(input): ValidatedJson<CounterpartiesInput>,
) -> Result<Message, AppError> {
    service::replace_counterparties(&state, access.workspace_id, access.user_id, &id, input)
        .await?;
    Ok(Message("ok"))
}
