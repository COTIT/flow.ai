//! WF-16 rules at the HTTP edge: list, get, scan now, submit (checks, then CAS `draft →
//! pending_approval` + approval request + event, one transaction). Money is never computed here.
//! Body mapping and readable refusals are WF-13's.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{WORKFLOW_KEY, gate_of, repo, scan_job};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    jobs::repo::enqueue,
    modules::approvals::requests::eligible_approver_exists,
    workflows::{
        events::{self, Actor as EventActor, EventRef},
        wf13_ic_bill::{
            dto::{Confirmation, IcProposal, ListQuery, STATUSES},
            repo::pair_routed,
            service::{erp_name, parse, proposal, reason},
        },
    },
};

const MAX_PAGE: i64 = 200;

/// GET proposals.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ListQuery,
) -> Result<Paginated<IcProposal>, AppError> {
    let status = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if status.is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(AppError::field("status", "The selected status is invalid."));
    }
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = repo::list(
        &state.db,
        ws,
        None,
        status,
        page.size.min(MAX_PAGE),
        page.offset(),
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter().map(|r| proposal(r, gate_of)).collect(),
        total,
        page,
    ))
}

/// GET one proposal.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<IcProposal, AppError> {
    let id = parse(id)?;
    repo::list(&state.db, ws, Some(id), None, 1, 0)
        .await?
        .pop()
        .map(|r| proposal(r, gate_of))
        .ok_or(AppError::NotFound)
}

/// POST scan: queue the pair's scan (deduped while one is queued).
pub async fn scan(state: &AppState, ws: Uuid, pair: Uuid) -> Result<(), AppError> {
    match pair_routed(&state.db, ws, pair, WORKFLOW_KEY).await? {
        None => return Err(AppError::NotFound),
        Some(false) => {
            return Err(reason(
                StatusCode::UNPROCESSABLE_ENTITY,
                "counterparty_not_set",
                "Set up how these two entities appear in each other's books first.".into(),
            ));
        }
        Some(true) => {}
    }
    let mut tx = state.db.begin().await?;
    enqueue(&mut tx, &scan_job(ws, pair)).await?;
    tx.commit().await?;
    Ok(())
}

/// POST submit: one approval request for a draft proposal whose seller ERP may be written.
pub async fn submit(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    c: Confirmation,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    let user = access.user_id;
    let mut tx = state.db.begin().await?;
    if let Some(answer) = idempotency::replay(&mut tx, ws, Actor::User(user), key.as_ref()).await? {
        return Ok(answer);
    }
    let row = repo::lock(&mut tx, ws, id, c.target_entity_id, &c.amount)
        .await?
        .ok_or(AppError::NotFound)?;
    let changed = || {
        reason(
            StatusCode::CONFLICT,
            "proposal_state_changed",
            "This proposal changed. Reload and check it again.".into(),
        )
    };
    if row.status != "draft" || !row.same {
        return Err(changed());
    }
    if !gate_of(&row.target_provider).1 {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gate_not_passed",
            format!(
                "Writing to {} for this workflow is not verified yet.",
                erp_name(&row.target_provider)
            ),
        ));
    }
    if !eligible_approver_exists(&mut tx, ws, "integration.approve", Some(user)).await? {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_eligible_approver",
            "Nobody else in this workspace can approve this. Give a second person approval rights first."
                .into(),
        ));
    }
    let request = repo::submit(&mut tx, ws, id, user)
        .await?
        .ok_or_else(changed)?;
    let at = EventRef {
        approval_request_id: Some(request),
        ..Default::default()
    };
    events::record(
        &mut *tx,
        ws,
        at,
        "proposal",
        json!({"proposal_id": id}),
        EventActor::User(user),
    )
    .await?;
    let res = repo::list(&mut *tx, ws, Some(id), None, 1, 0)
        .await?
        .pop()
        .map(|r| proposal(r, gate_of))
        .ok_or(AppError::NotFound)?;
    let answer = Answer {
        status: 200,
        body: serde_json::to_vec(&json!({ "data": res }))
            .map_err(|e| AppError::Internal(e.to_string()))?,
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}
