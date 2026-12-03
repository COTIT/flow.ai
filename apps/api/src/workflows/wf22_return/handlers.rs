//! HTTP edge for /v1/workspace/{workspace}/workflows/returns (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    dto::{ReturnListQuery, ReturnProposal, ReturnProposalInput, ReturnSubmitInput},
    service,
};
use crate::{
    AppState,
    error::{AppError, UnprocessableBody, ValidationErrorBody},
    http::{
        list::Paginated,
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
    integrations::connections::handlers::IntegrationView,
};

permissions! {
    IntegrationApprove => "integration.approve",
}

/// POST /workflows/returns.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/returns", tag = "workflows",
    operation_id = "workflows_returns_create",
    summary = "Propose a customer return: return receipt in the stock ERP, credit note in the selling ERP",
    description = "Saves a Sayla draft only; nothing is written to an ERP. Sayla reads the posted invoice from the selling entity's ERP and computes, in SQL, each line's credit (returned quantity times the invoiced unit price, rounded to the currency's decimals) and the total. A quantity above what was invoiced and not yet returned is refused. A missing item link, counterparty or usable connection blocks the draft. A draft or blocked return of the same invoice is superseded.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = ReturnProposalInput,
    responses(
        (status = 201, body = Envelope<ReturnProposal>, description = "The draft with its two steps"),
        (status = 403, body = MessageBody, description = "Missing `integration.approve`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign entity"),
        (status = 422, body = UnprocessableBody, description = "Fields (unknown invoice or line, quantity above what is left to return), or `entity_not_active`"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationApprove>,
    Keyed { input, key }: Keyed<ReturnProposalInput>,
) -> Result<Answer, AppError> {
    service::create(&state, &access, input, key).await
}

/// GET /workflows/returns.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/returns", tag = "workflows",
    operation_id = "workflows_returns_list", summary = "List customer return proposals",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ReturnListQuery),
    responses(
        (status = 200, body = Paginated<ReturnProposal>, description = "One page, newest first, with steps"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller not a member"),
        (status = 422, body = ValidationErrorBody, description = "Unknown status"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<ReturnListQuery>,
) -> Result<Json<Paginated<ReturnProposal>>, AppError> {
    Ok(Json(service::list(&state, access.workspace_id, q).await?))
}

/// GET /workflows/returns/{proposal}.
#[utoipa::path(
    get, path = "/workspace/{workspace}/workflows/returns/{proposal}", tag = "workflows",
    operation_id = "workflows_returns_get",
    summary = "One customer return: lines, credit total, and each step's gate, execution and document",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id")),
    responses(
        (status = 200, body = Envelope<ReturnProposal>, description = "The proposal"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign proposal"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<ReturnProposal>, AppError> {
    Ok(Data(service::get(&state, access.workspace_id, &id).await?))
}

/// POST /workflows/returns/{proposal}/submit.
#[utoipa::path(
    post, path = "/workspace/{workspace}/workflows/returns/{proposal}/submit", tag = "workflows",
    operation_id = "workflows_returns_submit",
    summary = "Send a customer return for another person's approval",
    description = "The body repeats the two entities the caller saw. One approval request covers both writes. After another person approves, the stock ERP gets the return receipt (at most once); the selling ERP gets the credit note (at most once) only after that receipt is read back as received. A failed receipt means no credit note.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"), ("proposal" = Uuid, Path, description = "Proposal id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = ReturnSubmitInput,
    responses(
        (status = 200, body = Envelope<ReturnProposal>, description = "Waiting for approval"),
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
    Keyed { input, key }: Keyed<ReturnSubmitInput>,
) -> Result<Answer, AppError> {
    service::submit(&state, &access, &id, input, key).await
}
