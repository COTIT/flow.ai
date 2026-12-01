//! WF-12 rules: at least one active entity, one live pack per period end (Y4 dedupe), job queued
//! in the same transaction; the pack view and its CSV come from the same SQL rows.

use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{ClosePack, ClosePackElimination, ClosePackEntity, ClosePackTotal, LABEL},
    repo, run_job,
};
use crate::{
    AppState,
    error::AppError,
    http::workspace::WorkspaceAccess,
    idempotency::{self, Actor, Answer, Key},
    integrations::group_runs,
    jobs::repo::enqueue,
    workflows::wf09_ic_recon::service::entity_not_active,
};

/// POST a pack: 202 with its id (the collecting one when the same period end is asked twice).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    period_end: NaiveDate,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    if repo::active_count(&mut *tx, ws).await? == 0 {
        return Err(entity_not_active());
    }
    let (gr, new) = group_runs::start(
        &mut *tx,
        ws,
        super::WORKFLOW_KEY,
        Some(period_end),
        &json!({ "period_end": period_end }),
        Some(access.user_id),
    )
    .await?;
    let id = repo::insert_pack(&mut *tx, ws, gr, period_end).await?;
    if new {
        enqueue(&mut tx, &run_job(ws, gr)).await?;
    }
    let body = serde_json::to_vec(&json!({ "data": { "close_pack_id": id } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one pack; 404 for unknown, malformed or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<ClosePack, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let p = repo::pack_by_id(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let db = &state.db;
    Ok(ClosePack {
        id: p.id,
        group_run_id: p.group_run_id,
        period_end: p.period_end,
        status: p.status,
        run_status: p.run_status,
        label: LABEL.into(),
        sources: group_runs::sources(db, ws, p.group_run_id).await?,
        entities: repo::entities(db, ws, p.id)
            .await?
            .into_iter()
            .map(|e| ClosePackEntity {
                entity_id: e.entity_id,
                entity_label: e.entity_label,
                status: e.status,
                as_of: e.as_of,
                unmapped_accounts: e.unmapped_accounts,
            })
            .collect(),
        totals: repo::totals(db, ws, p.id)
            .await?
            .into_iter()
            .map(|t| ClosePackTotal {
                group_account_id: t.group_account_id,
                code: t.code,
                name: t.name,
                currency_ref: t.currency_ref,
                debit: t.debit,
                credit: t.credit,
            })
            .collect(),
        eliminations: repo::eliminations(db, ws, p.period_end)
            .await?
            .into_iter()
            .map(|e| ClosePackElimination {
                ic_recon_run_id: e.ic_recon_run_id,
                entity_id: e.entity_id,
                counterparty_entity_id: e.counterparty_entity_id,
                currency_ref: e.currency_ref,
                amount: e.amount,
            })
            .collect(),
        open_ic_cases: repo::open_ic_cases(db, ws, p.period_end).await?,
    })
}

/// CSV of the pack's group trial balance: the screen's totals rows, in the same order.
pub async fn csv(state: &AppState, ws: Uuid, id: &str) -> Result<(NaiveDate, String), AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let p = repo::pack_by_id(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut out = String::from("group_account_code,group_account_name,currency,debit,credit\r\n");
    for t in repo::totals(&state.db, ws, p.id).await? {
        let cells = [
            t.code.unwrap_or_default(),
            t.name.unwrap_or_else(|| "Unmapped".into()),
            t.currency_ref,
            t.debit,
            t.credit,
        ];
        out.push_str(&cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    Ok((p.period_end, out))
}

/// Quoted cell; text that a spreadsheet would run as a formula gets a leading `'` (amounts here
/// are never negative, so no number is touched).
fn cell(v: &str) -> String {
    let guarded = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_owned()
    };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::cell;

    #[test]
    fn csv_cells_quoted_and_formula_guarded() {
        assert_eq!(cell("12.50"), "\"12.50\"");
        assert_eq!(cell("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(cell("Cash \"main\""), "\"Cash \"\"main\"\"\"");
    }
}
