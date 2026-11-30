//! Enqueue the execute job for an execution (contracts §4.6, §6); WF-01 arm by C4b, WF-06 arm
//! by B3 (its proposal moves to `executing` in the same transaction).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    error::AppError,
    jobs::repo as jobs,
    workflows::{wf01_purchase::execute, wf06_replenish},
};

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
        "wf06_replenish" => {
            wf06_replenish::approved(tx, ws, execution_id).await?;
            jobs::enqueue(tx, &wf06_replenish::execute::job(ws, execution_id)).await?;
            Ok(())
        }
        "wf08_dispatch" => {
            // Approve: plan → executing. A granted retry finds it executing already.
            crate::workflows::wf08_dispatch::repo::start_executing(tx, ws, execution_id).await?;
            jobs::enqueue(
                tx,
                &crate::workflows::wf08_dispatch::execute::job(ws, execution_id),
            )
            .await?;
            Ok(())
        }
        other => Err(AppError::Internal(format!("unknown workflow_key {other}"))),
    }
}
