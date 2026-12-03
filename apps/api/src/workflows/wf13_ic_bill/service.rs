//! WF-13 rules at the HTTP edge: list, get, scan now, submit (checks, then CAS `draft →
//! pending_approval` + approval request + event, one transaction). Money is never computed here.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{BlockedReason, Confirmation, Gate, IcLine, IcProposal, ListQuery, STATUSES},
    gate_of,
    repo::{self, Row},
    scan_job,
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
    modules::approvals::{dto::ExecutionSummary, requests::eligible_approver_exists},
    workflows::events::{self, Actor as EventActor, EventRef},
};

const MAX_PAGE: i64 = 200;

/// Path id; a bad one is 404.
pub fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

/// A readable refusal with a code.
pub fn reason(status: StatusCode, code: &'static str, message: String) -> AppError {
    AppError::Reason {
        status,
        code,
        message,
    }
}

/// Readable ERP name of a provider key.
pub fn erp_name(provider: &str) -> &'static str {
    match provider {
        "netsuite" => "NetSuite",
        "erpnext" => "ERPNext",
        "zoho_inventory" => "Zoho Inventory",
        "odoo" => "Odoo",
        _ => "Sayla Office",
    }
}

/// Listed row → body; `gate_of` names the live gate of the target (WF-13, WF-16).
pub fn proposal(r: Row, gate_of: fn(&str) -> (&'static str, bool)) -> IcProposal {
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
    let (gate, passed) = gate_of(&r.target_provider);
    IcProposal {
        id: r.id,
        pair_id: r.pair_id,
        source_entity_id: r.source_entity_id,
        target_entity_id: r.target_entity_id,
        source_record_ext_id: r.source_record_ext_id,
        source_label: r.source_label,
        target_provider: r.target_provider,
        status: r.status,
        blocked_reasons: r
            .blocked_reasons
            .iter()
            .map(|s| BlockedReason::parse(s))
            .collect(),
        lines: serde_json::from_value::<Vec<IcLine>>(r.lines).unwrap_or_default(),
        currency_ref: r.currency_ref,
        amount: r.amount,
        gate: Gate {
            id: gate.into(),
            passed,
        },
        approval_request_id: r.approval_request_id,
        execution,
        result_ext_id: r.result_ext_id,
        as_of: r.as_of,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}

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
    match repo::pair_routed(&state.db, ws, pair, super::WORKFLOW_KEY).await? {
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

/// POST submit: one approval request for a draft proposal whose target may be written.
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
    let approve = "integration.approve";
    if !eligible_approver_exists(&mut tx, ws, approve, Some(user)).await? {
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
