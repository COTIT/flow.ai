//! WF-16 intercompany order mirror (WAVE2-PLAN §4.8, contracts §16.10). `wf16_scan` reads the
//! confirmed purchase orders each buyer entity sends to its declared IC vendor (Y1) and proposes one
//! draft sales order in the seller entity at the buyer's PO price (D-W15); after another person
//! approves, `wf16_execute` creates exactly one draft sales order carrying the correlation id (W1,
//! X4), reads it back and records the PO → SO link (`external_links`, read by WF-10 / WF-13);
//! `wf16_reconcile` only reads. The order stays a draft (D-W12). Sayla Office targets are hand-off
//! only (orders port not built). Same shape as WF-13; pairs, routes and bodies are shared.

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
        kinds::{Ctx, WF16_SCAN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf11_customer_view::sources::{self, Source},
        wf13_ic_bill::repo::{self as ic, Pair},
    },
};

/// `workflow_key` of WF-16 pairs, requests, executions, expectations and read runs.
pub const WORKFLOW_KEY: &str = "wf16_ic_order";

/// Live gate of a target provider (README W2-L11); Sayla Office is hand-off only, never written.
pub fn gate_of(provider: &str) -> (&'static str, bool) {
    match provider {
        "netsuite" | "erpnext" | "zoho_inventory" | "odoo" => (
            "W2-L11",
            crate::workflows::wf07_custom::library::passed(Some("W2-L11")),
        ),
        // Sayla Office orders port for draft sales orders is not built (PLAN-OFFICE-NATIVE gap 2).
        _ => ("office_native", false),
    }
}

/// Pair job (system fan-out and `POST …/ic-orders/scan`).
pub fn scan_job(ws: Uuid, pair: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"pair_id": pair}),
        dedupe_key: Some(format!("wf16_scan:{pair}")),
        concurrency_key: Some(format!("wf16:{pair}")),
        ..NewJob::new(WF16_SCAN)
    }
}

/// `wf16_scan`: as a system job, one workspace job per active pair; as a pair job, read and propose.
pub async fn scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let pairs = ic::active_pairs(&ctx.db, WORKFLOW_KEY).await?;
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
        .ok_or_else(|| AppError::Internal("wf16 job without pair_id".into()))?;
    let Some(pair) = ic::pair(&ctx.db, ws, pair_id, WORKFLOW_KEY).await? else {
        return Ok(Step::Done);
    };
    if !pair.active {
        return Ok(Step::Done);
    }
    let erp = sources::client(ctx, ws, pair.source_connection_id).await?;
    scan_pair(&ctx.db, &pair, erp.as_ref()).await?;
    Ok(Step::Done)
}

/// Read every route of `pair` (buyer entity → seller entity) and propose. One read run per route;
/// a failed read leaves that route's proposals as they are. The client is passed in (tests use
/// fakes).
pub async fn scan_pair(
    db: &PgPool,
    pair: &Pair,
    erp: Result<&Source, &ProviderError>,
) -> Result<(), AppError> {
    let ws = pair.workspace_id;
    let conn = pair.source_connection_id;
    for r in ic::routes(db, ws, pair.id).await? {
        let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
        let got = match erp {
            Ok(erp) => read::orders(db, ws, conn, erp, &r.source_scope, &r.partner).await?,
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
        "UPDATE ic_order_proposals p SET status = 'executing', execution_id = e.id, updated_at = now()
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
        "UPDATE ic_order_proposals SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// A person closed the execution by hand: the proposal is `failed` (terminal; the order, if any,
/// is a person's to key or link).
pub async fn closed_by_hand(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_order_proposals SET status = 'failed', updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 AND status = 'executing'",
        ws,
        execution,
    )
    .execute(db)
    .await?;
    Ok(())
}
