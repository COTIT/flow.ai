//! Enqueue the execute job for an execution (contracts §4.6, §6); WF-01 arm by C4b, WF-07 by B4.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{error::AppError, jobs::repo as jobs, workflows::wf01_purchase::execute};

/// Called in the approve / retry / allow_retry transaction. A live job for the execution is
/// reused (dedupe on the execution id), never stacked. An id outside `ws` is an error.
pub async fn enqueue_execution(
    tx: &mut PgConnection,
    ws: Uuid,
    workflow_key: &str,
    execution_id: Uuid,
) -> Result<(), AppError> {
    match workflow_key {
        "wf01_purchase" => {
            sqlx::query_scalar!(
                "SELECT id FROM workflow_executions WHERE workspace_id = $1 AND id = $2",
                ws,
                execution_id
            )
            .fetch_one(&mut *tx)
            .await?;
            jobs::enqueue(tx, &execute::job(ws, execution_id)).await?;
            Ok(())
        }
        // The engine attaches an approve's execution when its run reaches the write step.
        "wf07_custom" => Ok(()),
        other => Err(AppError::Internal(format!("unknown workflow_key {other}"))),
    }
}
