//! WF-17 rules at the edge: party checks (customer only), limits full replace, idempotent run
//! create, the exposure answer.

use serde_json::json;
use uuid::Uuid;

use super::{
    begin,
    dto::{CreditExposure, CreditLimit},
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

/// The party's kind, 404 when unknown here.
async fn kind(db: impl sqlx::PgExecutor<'_>, ws: Uuid, party: Uuid) -> Result<String, AppError> {
    parties::kind(db, ws, party)
        .await?
        .ok_or(AppError::NotFound)
}

/// GET limits; 404 for an unknown or foreign party.
pub async fn limits(state: &AppState, ws: Uuid, party: &str) -> Result<Vec<CreditLimit>, AppError> {
    let party = parse(party)?;
    kind(&state.db, ws, party).await?;
    Ok(repo::limits(&state.db, ws, party).await?)
}

/// POST limits (full replace); 422 when the party is not a customer.
pub async fn replace_limits(
    state: &AppState,
    access: &WorkspaceAccess,
    party: &str,
    rows: Vec<CreditLimit>,
) -> Result<(), AppError> {
    let (ws, party) = (access.workspace_id, parse(party)?);
    let mut tx = state.db.begin().await?;
    if kind(&mut *tx, ws, party).await? != "customer" {
        return Err(AppError::field(
            "party",
            "Credit limits are set on group customers only.",
        ));
    }
    repo::replace_limits(&mut tx, ws, party, &rows, access.user_id).await?;
    tx.commit().await?;
    Ok(())
}

/// POST a run: 202 with the group run id (the running one when asked twice).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    party: Uuid,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    if kind(&mut *tx, ws, party).await? != "customer" {
        return Err(AppError::NotFound);
    }
    let run = begin(&mut tx, ws, party, Some(access.user_id)).await?;
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": run } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run (also while running); 404 for unknown or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<CreditExposure, AppError> {
    let r = repo::run(&state.db, ws, parse(id)?)
        .await?
        .ok_or(AppError::NotFound)?;
    let per_currency = repo::per_currency(
        &state.db,
        ws,
        Some(r.id),
        r.party_id,
        r.status == "succeeded",
    )
    .await?;
    Ok(CreditExposure {
        group_run_id: r.id,
        sources: group_runs::sources(&state.db, ws, r.id).await?,
        status: r.status,
        party_id: r.party_id,
        per_currency,
    })
}
