//! HTTP edge for /v1/workspace/{workspace}/group/parties (contracts §16.11).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::ValidatedJson,
        list::{Page, Paginated, search as query_text},
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Keyed},
    integrations::{
        connections::handlers::IntegrationView,
        parties::{
            dto::{
                DecideInput, KINDS, LinkCreated, LinkInput, Party, PartyCreated, PartyInput,
                PartyQuery, ScanInput,
            },
            service::{self, Search},
        },
    },
    jobs::repo as jobs,
    workflows::wf11_customer_view::scan_job,
};

permissions! {
    IntegrationReconcile => "integration.reconcile",
}

const STATUSES: &[&str] = &["suggested", "confirmed", "rejected"];

/// GET /group/parties.
#[utoipa::path(
    get, path = "/workspace/{workspace}/group/parties", tag = "group",
    operation_id = "group_parties_search", summary = "Find group customers, vendors, items or people",
    description = "Each party lists its ERP records per entity: suggested (from equal tax id or e-mail domain and name), confirmed by a person, or rejected.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), PartyQuery),
    responses(
        (status = 200, body = Paginated<Party>, description = "One page of parties"),
        (status = 403, body = MessageBody, description = "Missing `integration.view`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace"),
        (status = 422, body = ValidationErrorBody, description = "Unknown kind or status"),
    ),
    security(("bearer" = []))
)]
pub async fn search(
    State(state): State<AppState>,
    access: Can<IntegrationView>,
    Query(q): Query<PartyQuery>,
) -> Result<Json<Paginated<Party>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let kind = q.kind.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if kind.is_some_and(|k| !KINDS.contains(&k)) {
        return Err(AppError::field("kind", "The selected kind is invalid."));
    }
    let status = q.status.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if status.is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(AppError::field("status", "The selected status is invalid."));
    }
    let text = query_text(q.q.as_deref())?;
    let (rows, total) = service::search(
        &state,
        access.workspace_id,
        Search {
            kind,
            q: text.as_deref(),
            status,
        },
        &page,
    )
    .await?;
    Ok(Json(Paginated::new(rows, total, page)))
}

/// POST /group/parties.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/parties", tag = "group",
    operation_id = "group_parties_create", summary = "Create a group party with confirmed links",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = PartyInput,
    responses(
        (status = 201, body = Envelope<PartyCreated>, description = "Created"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace"),
        (status = 409, body = MessageBody, description = "`party_link_taken`"),
        (status = 422, body = ValidationErrorBody, description = "Invalid fields or unknown entity"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    ValidatedJson(input): ValidatedJson<PartyInput>,
) -> Result<(StatusCode, Data<PartyCreated>), AppError> {
    let party_id = service::create(&state, &access, input).await?;
    Ok((StatusCode::CREATED, Data(PartyCreated { party_id })))
}

/// POST /group/parties/{party}/links.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/parties/{party}/links", tag = "group",
    operation_id = "group_party_links_create", summary = "Link an ERP record to a party (confirmed)",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("party" = Uuid, Path, description = "Party id")),
    request_body = LinkInput,
    responses(
        (status = 201, body = Envelope<LinkCreated>, description = "Linked"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party"),
        (status = 409, body = MessageBody, description = "`party_link_taken`"),
        (status = 422, body = ValidationErrorBody, description = "Invalid fields or unknown entity"),
    ),
    security(("bearer" = []))
)]
pub async fn add_link(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    Path((_, party)): Path<(String, String)>,
    ValidatedJson(input): ValidatedJson<LinkInput>,
) -> Result<(StatusCode, Data<LinkCreated>), AppError> {
    let link_id = service::add_link(&state, &access, &party, input).await?;
    Ok((StatusCode::CREATED, Data(LinkCreated { link_id })))
}

/// POST /group/parties/{party}/links/{link}/decide.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/parties/{party}/links/{link}/decide", tag = "group",
    operation_id = "group_party_links_decide", summary = "Confirm or reject a suggested link",
    description = "`ext_id` must repeat the link's record id. Rejecting a confirmed link unlinks it.",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("party" = Uuid, Path, description = "Party id"),
        ("link" = Uuid, Path, description = "Link id"),
        ("Idempotency-Key" = Option<String>, Header, description = "1 to 255 visible characters; a retry replays the first answer."),
    ),
    request_body = DecideInput,
    responses(
        (status = 200, body = Envelope<Party>, description = "Decided"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign party or link"),
        (status = 409, body = MessageBody, description = "`party_link_taken` or `party_link_already_decided`"),
        (status = 422, body = ValidationErrorBody, description = "Bad decision, reason or record id"),
    ),
    security(("bearer" = []))
)]
pub async fn decide(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    Path((_, party, link)): Path<(String, String, String)>,
    Keyed { input, key }: Keyed<DecideInput>,
) -> Result<Answer, AppError> {
    service::decide(&state, &access, &party, &link, input, key).await
}

/// POST /group/parties/scan.
#[utoipa::path(
    post, path = "/workspace/{workspace}/group/parties/scan", tag = "group",
    operation_id = "group_parties_scan", summary = "Read customer or vendor masters and suggest links now",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = ScanInput,
    responses(
        (status = 202, body = MessageBody, description = "Queued"),
        (status = 403, body = MessageBody, description = "Missing `integration.reconcile`"),
        (status = 404, body = MessageBody, description = "Unknown or foreign workspace"),
        (status = 422, body = ValidationErrorBody, description = "Unknown kind"),
    ),
    security(("bearer" = []))
)]
pub async fn scan(
    State(state): State<AppState>,
    access: Can<IntegrationReconcile>,
    ValidatedJson(kind): ValidatedJson<ScanInput>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    let mut c = state.db.begin().await?;
    if kind == "vendor" {
        // vendors are read and suggested by a WF-14 run (vendors, bank hashes, bills)
        crate::workflows::wf14_vendor_dedupe::service::begin(
            &mut c,
            access.workspace_id,
            Some(access.user_id),
        )
        .await?;
    } else {
        jobs::enqueue(&mut c, &scan_job(access.workspace_id, &kind)).await?;
    }
    c.commit().await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({"message": "ok"})),
    ))
}
