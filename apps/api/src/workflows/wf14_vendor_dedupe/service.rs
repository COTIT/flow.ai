//! WF-14 run rules: one live run per workspace (Y4 dedupe), job queued in the same transaction.

use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{VendorDedupeBill, VendorDedupeCandidate, VendorDedupeRun, VendorDedupeRunSummary},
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

/// Start (or join) the workspace's run and queue its job; the 202 answer body.
pub async fn begin(
    db: &mut sqlx::PgConnection,
    ws: Uuid,
    user: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let (gr, new, any) = start(&mut *db, ws, user).await?;
    if new && any {
        enqueue(&mut *db, &run_job(ws, Some(gr))).await?;
    }
    Ok(gr)
}

/// POST a run: 202 with the group run id (the running one when asked twice).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let gr = begin(&mut tx, ws, Some(access.user_id)).await?;
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": gr } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run; 404 for unknown or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<VendorDedupeRun, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let candidates = repo::candidates(&state.db, ws, id)
        .await?
        .into_iter()
        .map(|c| {
            let bills: Vec<repo::BillRow> = serde_json::from_value(c.bills)
                .map_err(|e| AppError::Internal(format!("wf14 bills: {e}")))?;
            Ok(VendorDedupeCandidate {
                vendor_party_id: c.vendor_party_id,
                vendor_label: c.vendor_label,
                normalized_ref: c.normalized_ref,
                currency_ref: c.currency_ref,
                amount: c.amount,
                bills: bills
                    .into_iter()
                    .map(|b| VendorDedupeBill {
                        entity_id: b.entity_id,
                        record_id: b.record_id,
                        label: b.label.unwrap_or_else(|| b.ext_id.clone()),
                        ext_id: b.ext_id,
                        state: b.state,
                    })
                    .collect(),
                case_id: c.case_id,
            })
        })
        .collect::<Result<_, AppError>>()?;
    Ok(VendorDedupeRun {
        group_run_id: run.id,
        status: run.status,
        sources: group_runs::sources(&state.db, ws, id).await?,
        suggested_links: repo::suggested_links(&state.db, ws).await?,
        candidates,
    })
}

/// GET runs, newest first.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: Page,
) -> Result<Paginated<VendorDedupeRunSummary>, AppError> {
    let rows = repo::list(&state.db, ws, page.size.min(100), page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter()
            .map(|r| VendorDedupeRunSummary {
                group_run_id: r.group_run_id,
                status: r.status,
                candidates: r.candidates,
                created_at: r.created_at,
            })
            .collect(),
        total,
        page,
    ))
}
