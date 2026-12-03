//! WF-22 customer return when sale and stock sit apart (WAVE2-PLAN §4.14, contracts §16.9-§16.15):
//! one proposal = a return receipt in the stock entity's ERP + a credit note in the selling
//! entity's ERP. Quantities and the credit amount come from the invoice as read, computed in SQL.
//! One approval (four eyes), two executions (Y6): on approve only the receipt gets an execution;
//! the credit note's execution is inserted in the transaction that verifies the receipt (document
//! read back, quantity equal, goods booked in). A failed or blocked receipt skips the credit note
//! for good (D-W20: no credit without goods). Each write is at most once (W1) with its own X4
//! expectation. All ERP writes wait for gate W2-L13.

pub mod dto;
pub mod erp;
pub mod execute;
mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
mod service;
#[cfg(test)]
mod tests;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    error::AppError,
    jobs::repo as jobs,
    workflows::{fanout, wf07_custom::library},
};

/// `workflow_key` of WF-22 requests, executions, expectations and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf22_return";
/// Live gate every ERP write of a return waits for (README W2-L13).
pub const GATE: &str = "W2-L13";

/// Whether return documents may be written (gate W2-L13 passed).
pub fn gate_passed() -> bool {
    library::passed(Some(GATE))
}

/// Dispatch arm (contracts §16.9): on approve the decide's execution becomes the return receipt
/// in the stock entity, the only execution a return starts with. A retried execution re-opens
/// only its own step. The credit note's execution is made by the receipt's verify, never here.
pub async fn enqueue(tx: &mut PgConnection, ws: Uuid, execution: Uuid) -> Result<(), AppError> {
    let e = sqlx::query!(
        "SELECT approval_request_id, target_entity_id FROM workflow_executions
         WHERE workspace_id = $1 AND id = $2",
        ws,
        execution
    )
    .fetch_one(&mut *tx)
    .await?;
    if e.target_entity_id.is_none() {
        let Some(stock) = repo::receipt_entity(&mut *tx, ws, e.approval_request_id).await? else {
            return Err(AppError::Internal(
                "wf22 approve without a pending receipt".into(),
            ));
        };
        fanout::assign(tx, ws, execution, &[stock], erp::RECEIPT).await?;
        repo::start_receipt(&mut *tx, ws, e.approval_request_id, execution).await?;
    } else {
        repo::restart_step(&mut *tx, ws, execution).await?;
    }
    jobs::enqueue(tx, &execute::job(ws, execution)).await?;
    Ok(())
}

/// Reject or return of the request: its proposal is `rejected`.
pub async fn declined(tx: &mut PgConnection, ws: Uuid, request: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE return_proposals SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
