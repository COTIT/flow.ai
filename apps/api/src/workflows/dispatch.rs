//! Enqueue the execute job for an execution (contracts §4.6, §6); WF-01 arm by C4b, WF-06 arm
//! by B3 (its proposal moves to `executing` in the same transaction), WF-07 arm by B4.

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
        // An approve's execution waits until its run reaches the write step (the engine attaches
        // and enqueues it); an attached one (retry, allow_retry) gets its job here.
        "wf07_custom" => {
            let attached = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM workflow_run_steps
                                  WHERE workspace_id = $1 AND execution_id = $2) AS "x!""#,
                ws,
                execution_id
            )
            .fetch_one(&mut *tx)
            .await?;
            if attached {
                jobs::enqueue(
                    tx,
                    &crate::workflows::wf07_custom::execute::execute_job(ws, execution_id),
                )
                .await?;
            }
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
        "wf13_ic_bill" => {
            crate::workflows::wf13_ic_bill::approved(tx, ws, execution_id).await?;
            jobs::enqueue(
                tx,
                &crate::workflows::wf13_ic_bill::execute::job(ws, execution_id),
            )
            .await?;
            Ok(())
        }
        // Y6: approve fans out one execution per target; a retry re-opens its own target.
        "wf16_ic_order" => {
            crate::workflows::wf16_ic_order::approved(tx, ws, execution_id).await?;
            jobs::enqueue(
                tx,
                &crate::workflows::wf16_ic_order::execute::job(ws, execution_id),
            )
            .await?;
            Ok(())
        }
        "wf15_item_onboard" => {
            crate::workflows::wf15_item_onboard::enqueue(tx, ws, execution_id).await
        }
        // Y6 with a wait: approve starts the return receipt only; its verify starts the credit.
        "wf22_return" => crate::workflows::wf22_return::enqueue(tx, ws, execution_id).await,
        other => Err(AppError::Internal(format!("unknown workflow_key {other}"))),
    }
}
