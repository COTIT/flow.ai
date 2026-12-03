//! HTTP edge for /v1/workspace/{workspace}/workflows/item-onboarding and
//! /group/entities/{entity}/item-template (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{
        ItemProposal, ItemProposalInput, ItemSubmitInput, ItemTemplate, ItemTemplateInput,
        ListQuery,
    },
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::Paginated,
        response::{Data, Envelope, Message, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
    integrations::connections::handlers::{IntegrationManage, IntegrationView},
};

permissions! {
    IntegrationApprove => "integration.approve",
}

/// POST /workflows/item-onboarding.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/item-onboarding", tag = "workflows",
    operation_id = "workflows_item_onboarding_create",
    summary = "Propose one new item for several ERPs",
    description = "Saves a Sayla draft only; nothing is written to an ERP. Fields are resolved per entity from its item template, then each target gets a dry-run read: a missing required field or an unusable connection blocks that target, and an item code already in the ERP is shown and will be linked, not created. Prices are never set.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = ItemProposalInput,
    responses(
        (status = 201, body = Envelope<ItemProposal>, description = "The draft with one target per entity"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign entity"),
        (status = 422, body = UnprocessableBody, description = "Fields, or `entity_not_active`"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Keyed { input, key }: Keyed<ItemProposalInput>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/item-onboarding.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/item-onboarding", tag = "workflows",
    operation_id = "workflows_item_onboarding_list", summary = "List item onboarding proposals",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<ItemProposal>, description = "One page, newest first, with targets"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown status"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<ItemProposal>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/item-onboarding/{proposal}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/item-onboarding/{proposal}", tag = "workflows",
    operation_id = "workflows_item_onboarding_get",
    summary = "One item proposal: each entity's target, gate, execution and record",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id")),
    responses(
        (status = 200, body = Envelope<ItemProposal>, description = "The proposal"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<ItemProposal>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/item-onboarding/{proposal}/submit.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/item-onboarding/{proposal}/submit", tag = "workflows",
    operation_id = "workflows_item_onboarding_submit",
    summary = "Send an item proposal for another person's approval",
    description = "The body repeats the entities the caller saw (every target not blocked). One approval request covers all of them; after another person approves, each entity's ERP gets one create, at most once.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = ItemSubmitInput,
    responses(
        (status = 200, body = Envelope<ItemProposal>, description = "Waiting for approval"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
        (status = 409, body = MessageBody, description = "`proposal_state_changed`: not a draft, or the entities differ"),
        (status = 422, body = UnprocessableBody, description = "Fields, `gate_not_passed` or `no_eligible_approver`"),
    ),
    security(("bearer" = []))
)]
pub async fn submit(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Path((_, id)): Path<(String, String)>,
    Keyed { input, key }: Keyed<ItemSubmitInput>,
) -> Result<Answer, AppError> {
    service::submit(&state, &access, &id, input, key).await
}

/// GET /group/entities/{entity}/item-template.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/entities/{entity}/item-template", tag = "group",
    operation_id = "group_item_template_get", summary = "An entity's item defaults",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Group entity id")),
    responses(
        (status = 200, body = Envelope<ItemTemplate>, description = "The defaults (empty until saved)"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign entity"),
    ),
    security(("bearer" = []))
)]
pub async fn template(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, entity)): Path<(String, String)>,
) -> Result<Data<ItemTemplate>, AppError> {
    Ok(Data(
        service::template(&state, access.workspace_id, &entity).await?,
    ))
}

/// POST /group/entities/{entity}/item-template.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/entities/{entity}/item-template", tag = "group",
    operation_id = "group_item_template_update", summary = "Replace an entity's item defaults",
    description = "`code_rule` (with `{code}`), `uom`, `category`, `tax`, as that ERP takes them. No prices.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("entity" = Uuid, Path, description = "Group entity id")),
    request_body = ItemTemplateInput,
    responses(
        (status = 200, body = MessageBody, description = "Saved"),
        (status = 403, body = MessageBody, description = "Missing `integration.manage`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign entity"),
        (status = 422, body = UnprocessableBody, description = "Unknown key, not text, or a code rule without `{code}`"),
    ),
    security(("bearer" = []))
)]
pub async fn save_template(
    State(state): State<AppState>,
    access: Can<IntegrationManage>,
    Path((_, entity)): Path<(String, String)>,
    ValidatedJson(defaults): ValidatedJson<ItemTemplateInput>,
) -> Result<Message, AppError> {
    service::save_template(&state, &access, &entity, defaults).await?;
    Ok(Message("ok"))
}
