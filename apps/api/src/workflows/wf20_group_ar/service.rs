//! WF-20 rules at the edge: party checks (customer only), idempotent run create, the run view and
//! one group customer's statement.

use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use super::{
    begin,
    dto::{GroupArMatch, GroupArRun, GroupArStatement, RunInput, UNAPPLIED_LABEL},
    repo,
};
use crate::{
    AppState,
    error::AppError,
    http::workspace::WorkspaceAccess,
    idempotency::{self, Actor, Answer, Key},
    integrations::{group_runs, parties::repo as parties},
};

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id.trim()).map_err(|_| AppError::NotFound)
}

/// 404 unless `party` is a group customer of `ws`.
async fn customer(db: impl sqlx::PgExecutor<'_>, ws: Uuid, party: Uuid) -> Result<(), AppError> {
    match parties::kind(db, ws, party).await?.as_deref() {
        Some("customer") => Ok(()),
        _ => Err(AppError::NotFound),
    }
}

/// POST a run: 202 with the group run id (the running one when asked twice).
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
    if let Some(p) = input.party_id {
        customer(&mut *tx, ws, p).await?;
    }
    let run = begin(
        &mut tx,
        ws,
        input.party_id,
        input.as_of,
        Some(access.user_id),
    )
    .await?;
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": run } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run (also while running); 404 for unknown or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<GroupArRun, AppError> {
    let r = repo::run(&state.db, ws, parse(id)?)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut matches = vec![];
    for m in repo::matches(&state.db, ws, r.id).await? {
        let (payment, invoices) = repo::match_docs(&m)?;
        matches.push(GroupArMatch {
            party_id: m.party_id,
            party_label: m.party_label,
            payment,
            invoices,
            state: m.state,
            case_id: m.case_id,
        });
    }
    Ok(GroupArRun {
        group_run_id: r.id,
        sources: group_runs::sources(&state.db, ws, r.id).await?,
        status: r.status,
        party_id: r.party_id,
        as_of: r.as_of,
        unapplied_label: r.unproven.then(|| UNAPPLIED_LABEL.to_owned()),
        matches,
    })
}

/// GET one group customer's statement from the latest finished run covering it; no run yet =
/// an empty statement with `group_run_id` null. 404 for an unknown, foreign or non-customer party.
pub async fn statement(
    state: &AppState,
    ws: Uuid,
    party: &str,
    as_of: Option<NaiveDate>,
) -> Result<GroupArStatement, AppError> {
    let id = parse(party)?;
    customer(&state.db, ws, id).await?;
    let party = parties::load(&state.db, ws, &[id])
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let last = repo::latest_finished(&state.db, ws, id).await?;
    let today = chrono::Utc::now().date_naive();
    let Some((run, run_as_of)) = last else {
        return Ok(GroupArStatement {
            party,
            as_of: as_of.unwrap_or(today),
            group_run_id: None,
            sources: vec![],
            per_currency: vec![],
        });
    };
    let d = as_of.or(run_as_of).unwrap_or(today);
    Ok(GroupArStatement {
        per_currency: repo::statement(&state.db, ws, run, id, d).await?,
        sources: group_runs::sources(&state.db, ws, run).await?,
        party,
        as_of: d,
        group_run_id: Some(run),
    })
}
