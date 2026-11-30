//! WF-02 PO, receipt and vendor bill matching (PLAN-WF02-07 §3, contracts §11.6): read-only.
//! `wf02_match_scan` finds changed Odoo POs per pair; `wf02_match_po` reads one PO's triad into
//! the snapshot, compares it in SQL and moves review cases. NetSuite triad waits on L7 + L10.

#[cfg(test)]
pub mod fake_odoo;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;
pub mod zoho_read;
#[cfg(test)]
mod zoho_tests;

use chrono::NaiveDateTime;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{Cursor, ErrorClass, ProviderError},
        connections, cursors,
        providers::{Mode, SourceClient, odoo, zoho},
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

/// Calls one Zoho PO read may make (1 PO + its bills), for the budget check (§12.8).
const ZOHO_PO_CAP: i64 = 20;

/// A Zoho client for a live `zoho_inventory` connection and its daily call budget.
async fn zoho_client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Result<(zoho::Client, i64), ProviderError>, AppError> {
    let cc = conn_ctx(ctx)?;
    let row = connections::load(&ctx.db, ws, connection).await?;
    if matches!(cc.mode, Mode::Fake(_)) || row.provider != "zoho_inventory" {
        return Ok(Err(not_live()));
    }
    let budget = row.config["daily_call_budget"]
        .as_i64()
        .unwrap_or(zoho::budget::DEFAULT_DAILY);
    Ok(zoho::Client::for_connection(&cc, &row).map(|c| (c, budget)))
}

/// `wf02_match_scan`: as a system job, one workspace job per active Odoo- or Zoho-triad pair; as
/// a pair job, enqueue `wf02_match_po` for each PO changed since the cursor (`wf02_match:<pair>`).
pub async fn scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    if job.workspace_id.is_none() {
        fan_out(&ctx.db).await?;
        return Ok(Step::Done);
    }
    let (ws, pair_id) = pair_of(job)?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id).await? else {
        return Ok(Step::Done);
    };
    if pair.active && pair.triad_owner == "zoho_inventory" {
        let (c, budget) = match zoho_client(ctx, ws, pair.source_connection_id).await? {
            Ok(c) => c,
            Err(e) => return Err(AppError::Internal(format!("wf02 scan: {e}"))),
        };
        return scan_zoho(&ctx.db, ws, &pair, &c, budget).await;
    }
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

/// Zoho pair part of the scan (§12.8, D-Z5): list POs (a read run, so the budget counts it),
/// enqueue rows changed since the cursor and open POs not matched in the last 24 hours.
pub async fn scan_zoho(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    c: &zoho::Client,
    budget: i64,
) -> Result<Step, AppError> {
    let conn = pair.source_connection_id;
    let cap = zoho::RUN_CALL_CAP as i64;
    if !zoho::budget::allows(db, ws, conn, cap, budget).await? {
        return Ok(Step::Done);
    }
    let stream = format!("{WORKFLOW_KEY}:{}", pair.id);
    let after = cursors::get(db, ws, conn, &stream).await?.map(|c| c.ts);
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let (rows, pages) = match zoho_read::list_pos(c, zoho::RUN_CALL_CAP).await {
        Ok(r) => r,
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Err(AppError::Internal(format!("wf02 zoho scan: {e}")));
        }
        Err(ReadError::Db(e)) => return Err(e.into()),
    };
    let end = if pages as usize >= zoho::RUN_CALL_CAP {
        End::Partial(crate::integrations::fetch::Partial::PageLimit)
    } else {
        End::Succeeded
    };
    snapshot::finish(db, ws, run, pages, 0, end).await?;
    let recent = repo::recent_po_refs(db, ws, pair.id).await?;
    let mut tx = db.begin().await?;
    let mut last: Option<Cursor> = None;
    for r in &rows {
        let po_ref = repo::zoho_po_ref(conn, &r.id);
        let changed = r.modified.is_some_and(|m| after.is_none_or(|a| m > a));
        let closed = matches!(
            r.status.to_ascii_lowercase().as_str(),
            "closed" | "cancelled" | "billed" | "draft"
        );
        // shortcut: Zoho ids ride in the i64 job payload; a 20-digit id would be skipped.
        let Ok(num) = r.id.parse::<i64>() else {
            continue;
        };
        if changed || (!closed && !recent.contains(&po_ref)) {
            jobs::enqueue(&mut tx, &po_job(ws, pair.id, num, &po_ref)).await?;
        }
        if let Some(m) = r.modified
            && last.as_ref().is_none_or(|l| m > l.ts)
        {
            last = Some(Cursor {
                ts: m,
                id: r.id.clone(),
            });
        }
    }
    if let Some(cur) = last.filter(|l| after.is_none_or(|a| l.ts > a)) {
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
    if pair.triad_owner == "zoho_inventory" {
        let c = zoho_client(ctx, ws, pair.source_connection_id).await?;
        return execute_zoho(
            &ctx.db,
            ws,
            &pair,
            c.as_ref().map(|(c, b)| (c, *b)),
            &po_id.to_string(),
            (job.attempts, job.max_attempts),
        )
        .await;
    }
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
    settle(db, ws, pair, &po_ref, read_run, res, (attempt, max)).await
}

/// Zoho twin of [`execute`] (§12.8): budget check, triad read, then the same compare and cases.
pub async fn execute_zoho(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    c: Result<(&zoho::Client, i64), &ProviderError>,
    po_id: &str,
    attempts: (i32, i32),
) -> Result<Step, AppError> {
    let conn = pair.source_connection_id;
    let po_ref = repo::zoho_po_ref(conn, po_id);
    let read_run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let res: Result<Tally, ReadError> = match c {
        Ok((c, budget)) => {
            if zoho::budget::allows(db, ws, conn, ZOHO_PO_CAP, budget).await? {
                zoho_read::po(db, ws, read_run, c, po_id).await
            } else {
                Err(ReadError::Provider(zoho::budget::exhausted()))
            }
        }
        Err(e) => Err(ReadError::Provider(e.clone())),
    };
    settle(db, ws, pair, &po_ref, read_run, res, attempts).await
}

/// After a read: compare and move cases, or record the failure (retry while transient).
async fn settle(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    po_ref: &str,
    read_run: Uuid,
    res: Result<Tally, ReadError>,
    (attempt, max): (i32, i32),
) -> Result<Step, AppError> {
    let conn = pair.source_connection_id;
    let po_ref = po_ref.to_owned();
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
