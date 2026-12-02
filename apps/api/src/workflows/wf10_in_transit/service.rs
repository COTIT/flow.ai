//! WF-10 rules at the edge: rules full replace (both entities known, counterparties declared both
//! ways), idempotent run create (one live run per question), the run view.

use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        InTransitCounts, InTransitRule, InTransitRun, InTransitRunSummary, RuleInput, RunInput,
        STATES,
    },
    repo, run_job, start, today,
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
    workflows::wf09_ic_recon::service::entity_not_active,
};

/// GET rules.
pub async fn rules(state: &AppState, ws: Uuid) -> Result<Vec<InTransitRule>, AppError> {
    Ok(repo::rules(&state.db, ws).await?)
}

/// POST rules (full replace); 422 for another workspace's entity or a pair without counterparties.
pub async fn replace_rules(
    state: &AppState,
    access: &WorkspaceAccess,
    rows: Vec<RuleInput>,
) -> Result<(), AppError> {
    let ws = access.workspace_id;
    let a: Vec<Uuid> = rows.iter().map(|r| r.entity_id).collect();
    let b: Vec<Uuid> = rows.iter().map(|r| r.counterparty_entity_id).collect();
    let mut tx = state.db.begin().await?;
    for (i, c) in repo::check(&mut *tx, ws, &a, &b).await?.iter().enumerate() {
        if !c.known {
            return Err(AppError::field(
                &format!("rules.{i}.entity_id"),
                "Choose two entities of this group.",
            ));
        }
        if !c.declared {
            return Err(AppError::field(
                &format!("rules.{i}.counterparty_entity_id"),
                "Set up how these two entities appear in each other's books first.",
            ));
        }
    }
    repo::replace_rules(&mut tx, ws, &rows, access.user_id).await?;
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
    if let Some(e) = input.entity_id {
        match repo::entity_status(&mut *tx, ws, e).await?.as_deref() {
            None => {
                return Err(AppError::field(
                    "entity_id",
                    "Choose an entity of this group.",
                ));
            }
            Some("active") => {}
            Some(_) => return Err(entity_not_active()),
        }
    }
    if repo::targets(&mut *tx, ws, input.entity_id)
        .await?
        .is_empty()
    {
        return Err(AppError::field(
            "entity_id",
            "Set up which entity ships to which first.",
        ));
    }
    let as_of = input.as_of.unwrap_or_else(today);
    let (gr, new, any) = start(&mut tx, ws, input.entity_id, as_of, Some(access.user_id)).await?;
    if new && any {
        enqueue(&mut tx, &run_job(ws, Some(gr))).await?;
    }
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": gr } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run with sources, counts and lines; 404 for unknown or foreign ids.
pub async fn get(
    state: &AppState,
    ws: Uuid,
    id: &str,
    line_state: Option<&str>,
) -> Result<InTransitRun, AppError> {
    let line_state = line_state.map(str::trim).filter(|s| !s.is_empty());
    if line_state.is_some_and(|s| !STATES.contains(&s)) {
        return Err(AppError::field("state", "The selected state is invalid."));
    }
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut counts = InTransitCounts::default();
    for (s, n) in repo::counts(&state.db, ws, id).await? {
        match s.as_str() {
            "open" => counts.open = n,
            "partly_received" => counts.partly_received = n,
            "received" => counts.received = n,
            "over_received" => counts.over_received = n,
            "unlinked" => counts.unlinked = n,
            _ => counts.ambiguous = n,
        }
    }
    Ok(InTransitRun {
        group_run_id: run.id,
        status: run.status,
        as_of: run.as_of,
        sources: group_runs::sources(&state.db, ws, id).await?,
        counts,
        lines: repo::lines(&state.db, ws, id, line_state).await?,
    })
}

/// GET runs, newest first.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: Page,
) -> Result<Paginated<InTransitRunSummary>, AppError> {
    let rows = repo::list(&state.db, ws, page.size.min(100), page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter()
            .map(|r| InTransitRunSummary {
                group_run_id: r.group_run_id,
                status: r.status,
                as_of: r.as_of,
                late: r.late,
                created_at: r.created_at,
            })
            .collect(),
        total,
        page,
    ))
}
