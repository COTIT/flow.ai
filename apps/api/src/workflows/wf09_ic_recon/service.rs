//! WF-09 run rules: both entities active, counterparties declared both ways, one live run per
//! question (Y4 dedupe), job queued in the same transaction.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        IcReconCounts, IcReconLine, IcReconNet, IcReconRun, IcReconRunSummary, RESULTS, RunInput,
    },
    repo, run_job,
};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    integrations::group_runs,
    jobs::repo::enqueue,
};

fn reason(status: StatusCode, code: &'static str, message: &str) -> AppError {
    AppError::Reason {
        status,
        code,
        message: message.into(),
    }
}

/// 422 `entity_not_active`.
pub fn entity_not_active() -> AppError {
    reason(
        StatusCode::UNPROCESSABLE_ENTITY,
        "entity_not_active",
        "This entity is paused. Turn it on in group settings first.",
    )
}

/// 422 `counterparty_not_set`.
pub fn counterparty_not_set() -> AppError {
    reason(
        StatusCode::UNPROCESSABLE_ENTITY,
        "counterparty_not_set",
        "Set up how these two entities appear in each other's books first.",
    )
}

/// POST a run: 202 with the group run id (the running one when the same question is asked twice).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    input: RunInput,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let s = repo::setup(&mut *tx, ws, input.entity_id, input.counterparty_entity_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if s.a_status != "active" || s.b_status != "active" {
        return Err(entity_not_active());
    }
    // D4: both directions declared, each with at least one IC account.
    if s.a_partner.is_none()
        || s.b_partner.is_none()
        || s.a_accounts.is_empty()
        || s.b_accounts.is_empty()
    {
        return Err(counterparty_not_set());
    }
    let params = json!({
        "entity_id": input.entity_id,
        "counterparty_entity_id": input.counterparty_entity_id,
        "period_end": input.period_end,
    });
    let (gr, new) = group_runs::start(
        &mut *tx,
        ws,
        super::WORKFLOW_KEY,
        Some(input.period_end),
        &params,
        Some(access.user_id),
    )
    .await?;
    if new {
        repo::insert_run(
            &mut *tx,
            ws,
            gr,
            input.entity_id,
            input.counterparty_entity_id,
            input.period_end,
        )
        .await?;
        enqueue(&mut tx, &run_job(ws, gr)).await?;
    }
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": gr } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run with sources, net per currency, counts and lines; 404 for unknown or foreign ids.
pub async fn get(
    state: &AppState,
    ws: Uuid,
    id: &str,
    result: Option<&str>,
) -> Result<IcReconRun, AppError> {
    let result = result.map(str::trim).filter(|s| !s.is_empty());
    if result.is_some_and(|r| !RESULTS.contains(&r)) {
        return Err(AppError::field("result", "The selected result is invalid."));
    }
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let sources = group_runs::sources(&state.db, ws, id).await?;
    let net = repo::net(&state.db, ws, run.id)
        .await?
        .into_iter()
        .map(|n| IcReconNet {
            currency_ref: n.currency_ref,
            side_a: n.side_a,
            side_b: n.side_b,
            difference: n.difference,
        })
        .collect();
    let mut counts = IcReconCounts::default();
    for (r, n) in repo::counts(&state.db, ws, run.id).await? {
        match r.as_str() {
            "matched" => counts.matched = n,
            "timing" => counts.timing = n,
            "unmatched" => counts.unmatched = n,
            "currency_differs" => counts.currency_differs = n,
            _ => counts.unverifiable = n,
        }
    }
    let lines = repo::lines(&state.db, ws, &run, result)
        .await?
        .into_iter()
        .map(|l| IcReconLine {
            side: l.side,
            record_id: l.record_id,
            ext_id: l.ext_id,
            label: l.label,
            doc_date: l.doc_date,
            currency_ref: l.currency_ref,
            amount: l.amount,
            r#ref: l.r#ref,
            result: l.result,
            match_no: l.match_no,
            case_id: l.case_id,
        })
        .collect();
    Ok(IcReconRun {
        group_run_id: run.group_run_id,
        status: run.status,
        entity_id: run.entity_id,
        counterparty_entity_id: run.counterparty_entity_id,
        period_end: run.period_end,
        window_days: run.window_days,
        sources,
        net,
        counts,
        lines,
    })
}

/// GET runs, newest first.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: Page,
) -> Result<Paginated<IcReconRunSummary>, AppError> {
    let rows = repo::list(&state.db, ws, page.size.min(100), page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter()
            .map(|r| IcReconRunSummary {
                group_run_id: r.group_run_id,
                status: r.status,
                entity_id: r.entity_id,
                counterparty_entity_id: r.counterparty_entity_id,
                period_end: r.period_end,
                created_at: r.created_at,
            })
            .collect(),
        total,
        page,
    ))
}
