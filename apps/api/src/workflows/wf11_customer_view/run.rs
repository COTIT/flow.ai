//! WF-11 runs (contracts §16.4, §16.11, §16.12): create a group run for one party and window,
//! read each entity with confirmed records in a `wf11_run` job, answer the view from SQL.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    dto::{CustomerView, NewRun, RunSummary},
    repo, sources,
};
use crate::{
    AppState,
    error::AppError,
    http::{list::Page, workspace::WorkspaceAccess},
    idempotency::{self, Actor, Answer, Key},
    integrations::{
        capability::ProviderError,
        fetch::Partial,
        group_runs,
        parties::repo as parties,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF11_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
};

/// Timeline rows one answer carries.
pub const TIMELINE_CAP: i64 = 500;

fn job(ws: Uuid, run: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": run }),
        dedupe_key: Some(run.to_string()),
        ..NewJob::new(WF11_RUN)
    }
}

/// Start (or join) the run for this question; 202 with its id.
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    q: NewRun,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    parties::kind(&mut *tx, ws, q.party_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let params = json!({
        "party_id": q.party_id, "date_from": q.from.to_string(), "date_to": q.to.to_string(),
    });
    let (run, new) = group_runs::start(
        &mut *tx,
        ws,
        WORKFLOW_KEY,
        None,
        &params,
        Some(access.user_id),
    )
    .await?;
    if new {
        let targets = repo::targets(&mut *tx, ws, q.party_id).await?;
        for t in &targets {
            group_runs::add_source(&mut *tx, ws, run, t.entity_id, t.skipped.as_deref()).await?;
        }
        if targets.iter().all(|t| t.skipped.is_some()) {
            // nothing to read: finish now (failed when no entity, as §16.4)
            group_runs::finish(&mut *tx, ws, run).await?;
        } else {
            jobs::enqueue(&mut tx, &job(ws, run)).await?;
        }
    }
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": run } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let answer = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// The view; while running, sources say which entities are still being read.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<CustomerView, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let party = parties::load(&state.db, ws, &[run.party_id])
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    Ok(CustomerView {
        group_run_id: run.id,
        status: run.status.clone(),
        party,
        date_from: run.from,
        date_to: run.to,
        sources: group_runs::sources(&state.db, ws, run.id).await?,
        totals: repo::totals(&state.db, ws, &run).await?,
        timeline: repo::timeline(&state.db, ws, &run, TIMELINE_CAP).await?,
    })
}

/// Past views (Office history).
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: &Page,
) -> Result<(Vec<RunSummary>, i64), AppError> {
    Ok(repo::list(&state.db, ws, page.size, page.offset()).await?)
}

/// `wf11_run`: read every running source, then finish the run in SQL.
pub async fn execute(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf11 job without workspace".into()))?;
    let run = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf11 job without group_run_id".into()))?;
    let Some(r) = repo::run(&ctx.db, ws, run).await? else {
        return Ok(Step::Done);
    };
    for p in repo::pending(&ctx.db, ws, run, r.party_id).await? {
        let erp = sources::client(ctx, ws, p.connection_id).await?;
        read_source(&ctx.db, ws, &r, &p, erp.as_ref()).await?;
    }
    group_runs::finish(&ctx.db, ws, run).await?;
    Ok(Step::Done)
}

/// Read one entity's documents into a read run and close its source. Clients passed in so tests
/// can use Office or a fake.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    r: &repo::Run,
    p: &repo::Pending,
    erp: Result<&sources::Source, &ProviderError>,
) -> Result<(), AppError> {
    let read = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    let got = match erp {
        Ok(erp) => {
            sources::documents(
                db,
                ws,
                p.connection_id,
                erp,
                &p.scope_ref,
                &p.customers,
                (r.from, r.to),
            )
            .await?
        }
        Err(e) => Err(e.clone()),
    };
    let (status, reason) = match got {
        Ok(f) => {
            snapshot::insert_records(db, ws, read, chrono::Utc::now(), &f.records).await?;
            let end = f.tally.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, read, f.tally.pages, f.tally.rows, end).await?;
            match f.tally.partial {
                None => ("succeeded", None),
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(_) => ("partial", Some("page_limit")),
            }
        }
        Err(e) => {
            snapshot::finish(db, ws, read, 0, 0, End::Failed(e.class)).await?;
            ("failed", Some("read_failed"))
        }
    };
    group_runs::finish_source(db, ws, r.id, p.entity_id, Some(read), status, reason).await?;
    Ok(())
}
