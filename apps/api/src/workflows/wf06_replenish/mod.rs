//! WF-06 low-stock replenishment (PLAN-WF02-07 §7, contracts §11.10). `wf06_scan` reads Odoo manual
//! orderpoints and the NetSuite on-order hint into proposals; after approval `wf06_execute` calls
//! `action_replenish` at most once (W1, WF-01 execution contract) and verifies the draft RFQ;
//! `wf06_reconcile` only reads. Scan jobs carry `{"pair_id"}`, execution jobs `{"execution_id"}`.

pub mod execute;
#[cfg(test)]
pub mod fake;
pub mod office;
#[cfg(test)]
mod office_tests;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;
pub mod zoho;
#[cfg(test)]
mod zoho_tests;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::{SinkClient, SourceClient, netsuite, odoo},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF06_SCAN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::{LIMITS, Limits, read::ReadError},
    },
};

/// `workflow_key` of WF-06 pairs, proposals' requests and executions, `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf06_replenish";

/// Readable reason when the Odoo side is the fake provider (e2e stack).
pub const NOT_LIVE: &str = "Replenishment needs a live Odoo connection.";

fn not_live() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: NOT_LIVE.into(),
        code: None,
        http_status: None,
    }
}

/// Pair job for one WF-06 pair (system fan-out and `POST …/replenishment/scan`).
pub fn scan_job(ws: Uuid, pair: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"pair_id": pair}),
        dedupe_key: Some(format!("wf06_scan:{pair}")),
        concurrency_key: Some(format!("wf06:{pair}")),
        ..NewJob::new(WF06_SCAN)
    }
}

/// Whether `connection` of `ws` is the workspace's Sayla Office (WF-06 Office path, §15.9).
pub async fn is_office(db: &PgPool, ws: Uuid, connection: Uuid) -> Result<bool, AppError> {
    Ok(connections::load(db, ws, connection).await?.provider == "office")
}

/// Odoo client of a connection; the fake provider cannot run WF-06.
pub async fn odoo_client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Result<odoo::Client, ProviderError>, AppError> {
    let cc = conn_ctx(ctx)?;
    let row = connections::load(&ctx.db, ws, connection).await?;
    Ok(match SourceClient::for_connection(&cc, &row) {
        Ok(SourceClient::Odoo(c)) => Ok(c),
        Ok(_) => Err(not_live()),
        Err(e) => Err(e),
    })
}

async fn netsuite_client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Option<netsuite::Client>, AppError> {
    let cc = conn_ctx(ctx)?;
    let row = connections::load(&ctx.db, ws, connection).await?;
    Ok(match SinkClient::for_connection(&cc, &row) {
        Ok(SinkClient::NetSuite(c)) => Some(c),
        _ => None,
    })
}

/// `wf06_scan`: as a system job, one workspace job per active pair (R-20); as a pair job, read
/// and propose.
pub async fn scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        fan_out(&ctx.db).await?;
        return Ok(Step::Done);
    };
    let pair_id = job
        .payload
        .get("pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf06 job without pair_id".into()))?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id).await? else {
        return Ok(Step::Done);
    };
    if !pair.active {
        return Ok(Step::Done);
    }
    if is_office(&ctx.db, ws, pair.source_connection_id).await? {
        return office::scan_pair(&ctx.db, &pair).await;
    }
    let attempts = (job.attempts, job.max_attempts);
    if let Some(c) = zoho::client(ctx, ws, pair.source_connection_id).await? {
        let (c, budget) = match &c {
            Ok((c, b)) => (Ok(c), *b),
            Err(e) => (Err(e), 0),
        };
        return zoho::scan_pair(&ctx.db, &pair, c, budget, attempts).await;
    }
    let odoo = odoo_client(ctx, ws, pair.source_connection_id).await?;
    let ns = netsuite_client(ctx, ws, pair.target_connection_id).await?;
    scan_pair(
        &ctx.db,
        &pair,
        odoo.as_ref(),
        ns.as_ref(),
        &LIMITS,
        attempts,
    )
    .await
}

/// System part of the scan: fan out per active pair.
pub async fn fan_out(db: &PgPool) -> Result<usize, AppError> {
    let pairs = repo::active_pairs(db).await?;
    let mut tx = db.begin().await?;
    for (ws, pair) in &pairs {
        jobs::enqueue(&mut tx, &scan_job(*ws, *pair)).await?;
    }
    tx.commit().await?;
    Ok(pairs.len())
}

/// Pair part of the scan; clients passed in (tests use the fakes). `Err` = transient Odoo
/// failure with attempts left (the rail retries). A failed NetSuite hint read leaves the hint
/// "not checked" (Q5).
pub async fn scan_pair(
    db: &PgPool,
    pair: &repo::Pair,
    odoo: Result<&odoo::Client, &ProviderError>,
    ns: Option<&netsuite::Client>,
    lim: &Limits,
    (attempt, max): (i32, i32),
) -> Result<Step, AppError> {
    let ws = pair.workspace_id;
    let conn = pair.source_connection_id;
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let res = match odoo {
        Ok(c) => read::odoo_scan(db, ws, run, c, lim).await,
        Err(e) => Err(ReadError::Provider(e.clone())),
    };
    let (tally, products) = match res {
        Ok(ok) => ok,
        Err(ReadError::Db(e)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(e.into());
        }
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?;
            if e.class == ErrorClass::Transient && attempt < max {
                return Err(AppError::Internal(format!("wf06 scan: {e}")));
            }
            return Ok(Step::Done);
        }
    };
    let end = tally.partial.map_or(End::Succeeded, End::Partial);
    snapshot::finish(db, ws, run, tally.pages, tally.rows, end).await?;
    let items = repo::mapped_items(db, ws, pair.id, &products).await?;
    let ns_run = match ns {
        Some(c) if !items.is_empty() => {
            let r = snapshot::start_run(db, ws, pair.target_connection_id, WORKFLOW_KEY).await?;
            match read::netsuite_on_order(db, ws, r, c, &items).await {
                Ok(t) => {
                    let end = t.partial.map_or(End::Succeeded, End::Partial);
                    snapshot::finish(db, ws, r, t.pages, t.rows, end).await?;
                    Some(r)
                }
                Err(e) => {
                    let class = match e {
                        ReadError::Provider(p) => p.class,
                        ReadError::Db(_) => ErrorClass::Unknown,
                    };
                    snapshot::finish(db, ws, r, 0, 0, End::Failed(class)).await?;
                    None
                }
            }
        }
        _ => None,
    };
    let mut tx = db.begin().await?;
    repo::propose(&mut tx, ws, pair.id, conn, run, ns_run).await?;
    // A partial read cannot prove an orderpoint is gone.
    if tally.partial.is_none() {
        repo::supersede(&mut tx, ws, pair.id, conn, run).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Approval decided `approve` (dispatch, same tx): the proposal of the execution's request moves
/// `pending_approval → executing` and records the execution. An id outside `ws` is an error.
pub async fn approved(
    tx: &mut sqlx::PgConnection,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE replenish_proposals p SET status = 'executing', execution_id = e.id,
             updated_at = now()
         FROM workflow_executions e
         WHERE e.workspace_id = $1 AND e.id = $2 AND p.workspace_id = $1
           AND p.approval_request_id = e.approval_request_id
           AND p.status IN ('pending_approval', 'approved')",
        ws,
        execution,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query_scalar!(
        "SELECT id FROM workflow_executions WHERE workspace_id = $1 AND id = $2",
        ws,
        execution
    )
    .fetch_one(&mut *tx)
    .await?;
    Ok(())
}

/// Approval decided `reject` or `return` (R-34): the proposal is `rejected`.
pub async fn declined(
    tx: &mut sqlx::PgConnection,
    ws: Uuid,
    request: Uuid,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE replenish_proposals SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
