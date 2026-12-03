//! WF-13 intercompany invoice → draft mirror bill (WAVE2-PLAN §4.5, contracts §16.10). `wf13_scan`
//! reads posted customer invoices of each source entity to its declared IC partner (Y1) and
//! proposes one draft bill in the other entity; after another person approves, `wf13_execute`
//! creates exactly one draft bill carrying the correlation id (W1, X4) and reads it back;
//! `wf13_reconcile` only reads. Credit notes are listed, never mirrored (D-W11); the bill stays a
//! draft (D-W12). Odoo and Sayla Office targets are hand-off only (W2-L5, payables port).

pub mod dto;
pub mod execute;
pub mod fake_rows;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
pub mod target;
#[cfg(test)]
mod tests;

use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::ProviderError,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF13_SCAN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::wf11_customer_view::sources::{self, Source},
};

/// `workflow_key` of WF-13 pairs, requests, executions, expectations and read runs.
pub const WORKFLOW_KEY: &str = "wf13_ic_bill";

/// Live gate of a target provider (README W2-L rows); None = hand-off only, never written.
pub fn gate_of(provider: &str) -> (&'static str, bool) {
    let (gate, writable) = match provider {
        "netsuite" => ("W2-L6", true),
        "erpnext" => ("W2-L7", true),
        "zoho_inventory" => ("W2-L8", true),
        "odoo" => ("W2-L5", false),
        // Sayla Office payables port for draft bills is not built (PLAN-OFFICE-NATIVE gap 2).
        _ => ("office_native", false),
    };
    (
        gate,
        writable && crate::workflows::wf07_custom::library::passed(Some(gate)),
    )
}

/// Pair job (system fan-out and `POST …/ic-bills/scan`).
pub fn scan_job(ws: Uuid, pair: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"pair_id": pair}),
        dedupe_key: Some(format!("wf13_scan:{pair}")),
        concurrency_key: Some(format!("wf13:{pair}")),
        ..NewJob::new(WF13_SCAN)
    }
}

/// `wf13_scan`: as a system job, one workspace job per active pair; as a pair job, read and propose.
pub async fn scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let pairs = repo::active_pairs(&ctx.db, WORKFLOW_KEY).await?;
        let mut tx = ctx.db.begin().await?;
        for (ws, pair) in &pairs {
            jobs::enqueue(&mut tx, &scan_job(*ws, *pair)).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    };
    let pair_id = job
        .payload
        .get("pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf13 job without pair_id".into()))?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id, WORKFLOW_KEY).await? else {
        return Ok(Step::Done);
    };
    if !pair.active {
        return Ok(Step::Done);
    }
    let erp = sources::client(ctx, ws, pair.source_connection_id).await?;
    scan_pair(&ctx.db, &pair, erp.as_ref()).await?;
    Ok(Step::Done)
}

/// Read every route of `pair` and propose. One read run per route; a failed read leaves that
/// route's proposals as they are. The client is passed in (tests use fakes).
pub async fn scan_pair(
    db: &PgPool,
    pair: &repo::Pair,
    erp: Result<&Source, &ProviderError>,
) -> Result<(), AppError> {
    let ws = pair.workspace_id;
    let conn = pair.source_connection_id;
    for r in repo::routes(db, ws, pair.id).await? {
        let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
        let got = match erp {
            Ok(erp) => read::invoices(db, ws, conn, erp, &r.source_scope, &r.partner).await?,
            Err(e) => Err(e.clone()),
        };
        let f = match got {
            Ok(f) => f,
            Err(e) => {
                snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?;
                continue;
            }
        };
        snapshot::insert_records(db, ws, run, chrono::Utc::now(), &f.records).await?;
        let end = f.tally.partial.map_or(End::Succeeded, End::Partial);
        snapshot::finish(db, ws, run, f.tally.pages, f.tally.rows, end).await?;
        let mut tx = db.begin().await?;
        repo::propose(&mut tx, ws, pair.id, &r, run, f.tally.partial.is_none()).await?;
        tx.commit().await?;
    }
    Ok(())
}

/// Approval decided `approve` (dispatch, same tx): `pending_approval → executing` with the
/// execution. An id outside `ws` is an error.
pub async fn approved(tx: &mut PgConnection, ws: Uuid, execution: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_bill_proposals p SET status = 'executing', execution_id = e.id, updated_at = now()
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
pub async fn declined(tx: &mut PgConnection, ws: Uuid, request: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_bill_proposals SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// A person closed the execution by hand: the proposal is `failed` (terminal; the bill, if any,
/// is a person's to key or link).
pub async fn closed_by_hand(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_bill_proposals SET status = 'failed', updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 AND status = 'executing'",
        ws,
        execution,
    )
    .execute(db)
    .await?;
    Ok(())
}
