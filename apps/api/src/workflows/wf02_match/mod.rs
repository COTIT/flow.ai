//! WF-02 PO, receipt and vendor bill matching (PLAN-WF02-07 §3, contracts §11.6): read-only.
//! `wf02_match_scan` finds changed Odoo POs per pair; `wf02_match_po` reads one PO's triad into
//! the snapshot, compares it in SQL and moves review cases. NetSuite triad waits on L7 + L10.

#[cfg(test)]
pub mod fake_odoo;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;

use chrono::NaiveDateTime;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{Cursor, ErrorClass, ProviderError},
        connections, cursors,
        providers::{SourceClient, odoo},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF02_MATCH_PO, WF02_MATCH_SCAN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::{
            LIMITS, Limits,
            read::{ReadError, Tally},
        },
    },
};

/// `workflow_key` of WF-02 pairs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf02_match";

fn not_live() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "Matching needs a live Odoo connection.".into(),
        code: None,
        http_status: None,
    }
}

fn pair_of(job: &Claimed) -> Result<(Uuid, Uuid), AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf02 job without workspace".into()))?;
    let pair = job
        .payload
        .get("pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf02 job without pair_id".into()))?;
    Ok((ws, pair))
}

/// The per-PO job (scan, rerun route).
pub fn po_job(ws: Uuid, pair: Uuid, po_id: i64, po_ref: &str) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"pair_id": pair, "po_id": po_id}),
        dedupe_key: Some(format!("{pair}:{po_ref}")),
        concurrency_key: Some(format!("wf02:{pair}")),
        ..NewJob::new(WF02_MATCH_PO)
    }
}

async fn client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Result<odoo::Client, ProviderError>, AppError> {
    let cc = conn_ctx(ctx)?;
    let src = connections::load(&ctx.db, ws, connection).await?;
    Ok(match SourceClient::for_connection(&cc, &src) {
        Ok(SourceClient::Odoo(c)) => Ok(c),
        Ok(_) => Err(not_live()),
        Err(e) => Err(e),
    })
}

/// `wf02_match_scan`: as a system job, one workspace job per active Odoo-triad pair; as a pair job,
/// enqueue `wf02_match_po` for each PO changed since the cursor (stream `wf02_match:<pair>`).
pub async fn scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    if job.workspace_id.is_none() {
        fan_out(&ctx.db).await?;
        return Ok(Step::Done);
    }
    let (ws, pair_id) = pair_of(job)?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id).await? else {
        return Ok(Step::Done);
    };
    if !pair.active || pair.triad_owner != "odoo" {
        return Ok(Step::Done);
    }
    let c = match client(ctx, ws, pair.source_connection_id).await? {
        Ok(c) => c,
        Err(e) => return Err(AppError::Internal(format!("wf02 scan: {e}"))),
    };
    scan_pair(&ctx.db, ws, &pair, &c, &LIMITS).await
}

/// System part of the scan (R-20): fan out per pair.
pub async fn fan_out(db: &PgPool) -> Result<usize, AppError> {
    let pairs = repo::odoo_pairs(db).await?;
    let mut tx = db.begin().await?;
    for (ws, pair) in &pairs {
        let job = NewJob {
            workspace_id: Some(*ws),
            payload: json!({"pair_id": pair}),
            dedupe_key: Some(format!("wf02_match_scan:{pair}")),
            concurrency_key: Some(format!("wf02:{pair}")),
            ..NewJob::new(WF02_MATCH_SCAN)
        };
        jobs::enqueue(&mut tx, &job).await?;
    }
    tx.commit().await?;
    Ok(pairs.len())
}

/// Pair part of the scan; the client is passed in (tests use the fake).
pub async fn scan_pair(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    c: &odoo::Client,
    lim: &Limits,
) -> Result<Step, AppError> {
    let stream = format!("{WORKFLOW_KEY}:{}", pair.id);
    let conn = pair.source_connection_id;
    let after = cursors::get(db, ws, conn, &stream)
        .await?
        .map(|c| c.ts.naive_utc().format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    let pos = read::changed_pos(c, &after, lim)
        .await
        .map_err(|e| AppError::Internal(format!("wf02 scan: {e:?}")))?;
    let mut tx = db.begin().await?;
    let mut last: Option<Cursor> = None;
    for (id, write_date) in &pos {
        let po_ref = repo::po_ref(conn, *id);
        jobs::enqueue(&mut tx, &po_job(ws, pair.id, *id, &po_ref)).await?;
        if let Ok(ts) = NaiveDateTime::parse_from_str(write_date, "%Y-%m-%d %H:%M:%S") {
            last = Some(Cursor {
                ts: ts.and_utc(),
                id: id.to_string(),
            });
        }
    }
    if let Some(cur) = last {
        cursors::advance(&mut tx, ws, conn, &stream, &cur).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// `wf02_match_po`: payload `{"pair_id","po_id"}`.
pub async fn match_po(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let (ws, pair_id) = pair_of(job)?;
    let po_id = job
        .payload
        .get("po_id")
        .and_then(Value::as_i64)
        .ok_or_else(|| AppError::Internal("wf02 job without po_id".into()))?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id).await? else {
        return Ok(Step::Done);
    };
    if pair.triad_owner != "odoo" {
        return Ok(Step::Done);
    }
    let c = client(ctx, ws, pair.source_connection_id).await?;
    execute(
        &ctx.db,
        ws,
        &pair,
        c.as_ref(),
        po_id,
        &LIMITS,
        (job.attempts, job.max_attempts),
    )
    .await
}

/// Read, compare and move cases for one PO. `Err` = transient with attempts left (rail retries).
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    c: Result<&odoo::Client, &ProviderError>,
    po_id: i64,
    lim: &Limits,
    (attempt, max): (i32, i32),
) -> Result<Step, AppError> {
    let conn = pair.source_connection_id;
    let po_ref = repo::po_ref(conn, po_id);
    let read_run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let res: Result<Tally, ReadError> = match c {
        Ok(c) => read::odoo_po(db, ws, read_run, c, po_id, lim).await,
        Err(e) => Err(ReadError::Provider(e.clone())),
    };
    let e = match res {
        Ok(t) => {
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, read_run, t.pages, t.rows, end).await?;
            let mut tx = db.begin().await?;
            if let Some(run) = repo::start(&mut tx, ws, pair.id, &po_ref, read_run).await? {
                repo::fill_lines(&mut tx, ws, run, read_run, pair.id, conn).await?;
                repo::close(&mut tx, ws, pair.id, run, read_run, &po_ref).await?;
            }
            tx.commit().await?;
            return Ok(Step::Done);
        }
        Err(ReadError::Db(e)) => {
            snapshot::finish(db, ws, read_run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(e.into());
        }
        Err(ReadError::Provider(e)) => e,
    };
    snapshot::finish(db, ws, read_run, 0, 0, End::Failed(e.class)).await?;
    if e.class == ErrorClass::Transient && attempt < max {
        return Err(AppError::Internal(format!("wf02 read failed: {e}")));
    }
    // Q8: a permanent read failure is a failed run with its class; the screen says why.
    let class = crate::workflows::recovery::category::code(e.class);
    repo::failed(db, ws, pair.id, &po_ref, read_run, class).await?;
    Ok(Step::Done)
}
