//! WF-10 intercompany in-transit tracker (WAVE2-PLAN §4.2, contracts §16): read-only on every ERP
//! (D-W06: no receipt write). Per-direction rules say which entity ships to which and how the
//! receipt names the shipment. `wf10_run` reads each entity's shipments to and receipts from its
//! intercompany partners (one read run per entity, Y4); SQL links them, computes shipped, received
//! and open quantities as of a cut-off date, and opens one case per shipment that is late past the
//! window (D-W07: 7 days) or over-received, on the receiving entity. Scheduled daily 05:00 UTC
//! (W-27).

pub mod dto;
pub mod fake_rows;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
#[cfg(test)]
mod tests;

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::ProviderError,
        fetch::Partial,
        group_runs,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF10_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::wf11_customer_view::{fetch::Fetched, sources},
};

/// `workflow_key` of WF-10 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf10_in_transit";

/// The run job: one group run (POST), or the scheduled run of a workspace (`None`).
pub fn run_job(ws: Uuid, gr: Option<Uuid>) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": gr }),
        dedupe_key: Some(gr.map_or_else(|| "wf10_run:daily".into(), |g| g.to_string())),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF10_RUN)
    }
}

/// Start (or join) the run for `entity` (none = every rule) as of `as_of`, one source per entity
/// on those rules. `(run, new, any to read)`; nothing to read finishes it now.
pub async fn start(
    db: &mut PgConnection,
    ws: Uuid,
    entity: Option<Uuid>,
    as_of: NaiveDate,
    user: Option<Uuid>,
) -> Result<(Uuid, bool, bool), sqlx::Error> {
    let params = json!({ "entity_id": entity, "as_of": as_of });
    let (gr, new) =
        group_runs::start(&mut *db, ws, WORKFLOW_KEY, Some(as_of), &params, user).await?;
    if !new {
        return Ok((gr, false, true));
    }
    let targets = repo::targets(&mut *db, ws, entity).await?;
    for (e, skip) in &targets {
        group_runs::add_source(&mut *db, ws, gr, *e, skip.as_deref()).await?;
    }
    let any = targets.iter().any(|(_, s)| s.is_none());
    if !any {
        // failed when no entity, as §16.4
        group_runs::finish(&mut *db, ws, gr).await?;
    }
    Ok((gr, true, any))
}

fn today() -> NaiveDate {
    chrono::Utc::now().date_naive()
}

/// `wf10_run`: system job = fan out one workspace job per group with rules; workspace job = read
/// every running source, then finish.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let all = repo::group_workspaces(&ctx.db).await?;
        let mut tx = ctx.db.begin().await?;
        for ws in all {
            jobs::enqueue(&mut tx, &run_job(ws, None)).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    };
    let gr = match job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(gr) => gr,
        None => {
            let mut c = ctx.db.acquire().await?;
            match start(&mut c, ws, None, today(), None).await? {
                (gr, true, true) => gr,
                // already running (that run's job reads it) or nothing to read
                _ => return Ok(Step::Done),
            }
        }
    };
    let Some(run) = repo::run(&ctx.db, ws, gr).await? else {
        return Ok(Step::Done);
    };
    for p in repo::pending(&ctx.db, ws, &run).await? {
        let want = read::Want {
            sayla_out: p.sayla_out,
            sayla_in: p.sayla_in,
            ..read::Want::new(p.out.clone(), p.inn.clone(), run.as_of)
        };
        let got = match sources::client(ctx, ws, p.connection_id).await? {
            Ok(erp) => read::fetch(&erp, &p.scope_ref, &want).await?,
            Err(e) => Err(e),
        };
        read_source(&ctx.db, ws, gr, &p, got).await?;
    }
    finish(&ctx.db, ws, gr).await?;
    Ok(Step::Done)
}

/// Store one entity's read in its own read run and close its source.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    p: &repo::Pending,
    got: Result<Fetched, ProviderError>,
) -> Result<(), AppError> {
    let rr = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    // shortcut: a failed read is final for this run (no rail retry); the next run reads again.
    let (status, reason) = match got {
        Ok(f) => {
            snapshot::insert_records(db, ws, rr, chrono::Utc::now(), &f.records).await?;
            let t = &f.tally;
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, rr, t.pages, t.rows, end).await?;
            match t.partial {
                None => ("succeeded", None),
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(_) => ("partial", Some("page_limit")),
            }
        }
        Err(e) => {
            snapshot::finish(db, ws, rr, 0, 0, End::Failed(e.class)).await?;
            ("failed", Some("read_failed"))
        }
    };
    group_runs::finish_source(db, ws, gr, p.entity_id, Some(rr), status, reason).await?;
    Ok(())
}

/// Fill the lines, open cases, finish the run; resolve cases a fully succeeded run no longer
/// shows. Returns the run status.
pub async fn finish(db: &PgPool, ws: Uuid, gr: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    let run = repo::run(&mut *tx, ws, gr)
        .await?
        .ok_or(AppError::NotFound)?;
    repo::fill_lines(&mut tx, ws, &run).await?;
    repo::open_cases(&mut tx, ws, gr).await?;
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    if status == "succeeded" {
        repo::resolve_gone(&mut tx, ws, &run).await?;
    }
    tx.commit().await?;
    Ok(status)
}
