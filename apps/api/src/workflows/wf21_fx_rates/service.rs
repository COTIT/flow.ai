//! WF-21 rules at the edge: tolerances full replace, one live run per question (Y4 dedupe) with its
//! job queued in the same transaction, the run view (pairs assembled from SQL rows, no maths).

use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        FxEntityRate, FxRatePair, FxRatesRun, FxRatesRunSummary, FxTolerance, RunInput, TolInput,
    },
    repo, run_job, start,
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

/// GET tolerances.
pub async fn tolerances(state: &AppState, ws: Uuid) -> Result<Vec<FxTolerance>, AppError> {
    Ok(repo::tolerances(&state.db, ws).await?)
}

/// POST tolerances (full replace).
pub async fn replace(
    state: &AppState,
    access: &WorkspaceAccess,
    rows: Vec<TolInput>,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    repo::replace(&mut tx, access.workspace_id, &rows, access.user_id).await?;
    tx.commit().await?;
    Ok(())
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
    let (gr, new, any) = start(
        &mut tx,
        ws,
        input.rate_date,
        input.pairs.as_deref(),
        Some(access.user_id),
    )
    .await?;
    if new && any {
        enqueue(&mut tx, &run_job(ws, gr)).await?;
    }
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": gr } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run with sources and pairs; 404 for unknown or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<FxRatesRun, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut rates = repo::rates(&state.db, ws, id).await?;
    let pairs = repo::pairs(&state.db, ws, id)
        .await?
        .into_iter()
        .map(|p| {
            let (mine, rest) = std::mem::take(&mut rates)
                .into_iter()
                .partition(|r| r.base_ref == p.base_ref && r.quote_ref == p.quote_ref);
            rates = rest;
            FxRatePair {
                rates: mine
                    .into_iter()
                    .map(|r: repo::RateRow| FxEntityRate {
                        entity_id: r.entity_id,
                        rate: r.rate,
                        state: r.state,
                    })
                    .collect(),
                base_ref: p.base_ref,
                quote_ref: p.quote_ref,
                spread_pct: p.spread_pct,
                state: p.state,
                case_id: p.case_id,
            }
        })
        .collect();
    Ok(FxRatesRun {
        group_run_id: run.id,
        status: run.status,
        rate_date: run.rate_date,
        sources: group_runs::sources(&state.db, ws, id).await?,
        pairs,
    })
}

/// GET runs, newest first.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: Page,
) -> Result<Paginated<FxRatesRunSummary>, AppError> {
    let rows = repo::list(&state.db, ws, page.size.min(100), page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter()
            .map(|r| FxRatesRunSummary {
                group_run_id: r.group_run_id,
                status: r.status,
                rate_date: r.rate_date,
                differs: r.differs,
                created_at: r.created_at,
            })
            .collect(),
        total,
        page,
    ))
}
