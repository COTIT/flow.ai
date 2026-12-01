//! WF-06 rules at the HTTP edge: list proposals, scan now, submit (CAS `draft →
//! pending_approval` + approval request + event, one transaction), acknowledge the NetSuite
//! on-order hint. Money is never computed here: SQL does it.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{ListQuery, ProposalSubmitted, Rationale, ReplenishProposal, STATUSES},
    repo::{self, Row},
};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    jobs::repo::enqueue,
    modules::approvals::dto::ExecutionSummary,
    workflows::{
        events::{self, Actor as EventActor, EventRef},
        wf06_replenish,
    },
};

const MAX_PAGE: i64 = 200;

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

fn state_changed() -> AppError {
    AppError::Reason {
        status: StatusCode::CONFLICT,
        code: "proposal_state_changed",
        message: "This proposal changed state. Reload and try again.".into(),
    }
}

fn proposal(r: Row) -> ReplenishProposal {
    let execution = match (r.e_id, r.e_status, r.e_phase, r.e_updated_at) {
        (Some(id), Some(status), Some(phase), Some(updated_at)) => Some(ExecutionSummary {
            id,
            verified: matches!(status.as_str(), "succeeded" | "succeeded_with_variance"),
            status,
            phase,
            reason: r.e_reason,
            resolution: r.e_resolution,
            error_class: r.e_error_class,
            error_message: r.e_error_detail,
            target_ref: r.e_target_ref,
            updated_at,
        }),
        _ => None,
    };
    ReplenishProposal {
        id: r.id,
        pair_id: r.pair_id,
        status: r.status,
        blocked_reasons: r.blocked_reasons,
        source_provider: r.source_provider,
        product_label: r.product_label.unwrap_or_default(),
        location_label: r.location_label.unwrap_or_default(),
        supplier_label: r.supplier_label,
        qty: r.qty,
        uom_label: r.uom_label.unwrap_or_default(),
        unit_price: r.unit_price,
        currency_ref: r.currency_ref,
        est_cost: r.est_cost,
        rationale: Rationale {
            min: r.r_min,
            max: r.r_max,
            forecast: r.r_forecast,
            in_progress: r.r_in_progress,
            qty_to_order: r.r_qty_to_order,
        },
        netsuite_on_order: r.netsuite_on_order,
        acknowledged_reason: r.acknowledged_reason,
        as_of: r.as_of,
        approval_request_id: r.approval_request_id,
        execution,
        result_rfq_ref: r.result_rfq_ref,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}

/// GET proposals.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ListQuery,
) -> Result<Paginated<ReplenishProposal>, AppError> {
    let status = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if status.is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(AppError::field("status", "The selected status is invalid."));
    }
    let pair = match q.pair.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(p) => Some(
            Uuid::parse_str(p)
                .map_err(|_| AppError::field("pair", "The pair must be a valid id."))?,
        ),
    };
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = repo::list(
        &state.db,
        ws,
        None,
        pair,
        status,
        page.size.min(MAX_PAGE),
        page.offset(),
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter().map(proposal).collect(),
        total,
        page,
    ))
}

/// POST scan: queue the pair's scan (deduped while one is queued).
pub async fn scan(state: &AppState, ws: Uuid, pair: Uuid) -> Result<(), AppError> {
    if !repo::pair_exists(&state.db, ws, pair).await? {
        return Err(AppError::NotFound);
    }
    let mut tx = state.db.begin().await?;
    enqueue(&mut tx, &wf06_replenish::scan_job(ws, pair)).await?;
    tx.commit().await?;
    Ok(())
}

/// POST submit: one approval request per draft proposal (D-64).
pub async fn submit(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let status = repo::lock(&mut tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if status != "draft" {
        return Err(state_changed());
    }
    let request = repo::submit(&mut tx, ws, id, access.user_id)
        .await?
        .ok_or_else(state_changed)?;
    let at = EventRef {
        approval_request_id: Some(request),
        ..EventRef::default()
    };
    let payload = json!({"proposal_id": id});
    let actor = EventActor::User(access.user_id);
    events::record(&mut *tx, ws, at, "proposal_submitted", payload, actor).await?;
    let body = json!({"data": ProposalSubmitted { approval_request_id: request }});
    let answer = Answer {
        status: 201,
        body: serde_json::to_vec(&body).map_err(|e| AppError::Internal(e.to_string()))?,
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// POST acknowledge: the person saw NetSuite's on-order quantity and still wants to order.
pub async fn acknowledge(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    reason: String,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    repo::lock(&mut tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !repo::acknowledge(&mut tx, ws, id, access.user_id, &reason).await? {
        return Err(state_changed());
    }
    let row = repo::list(&mut *tx, ws, Some(id), None, None, 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let body = json!({"data": proposal(row)});
    let answer = Answer {
        status: 200,
        body: serde_json::to_vec(&body).map_err(|e| AppError::Internal(e.to_string()))?,
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}
