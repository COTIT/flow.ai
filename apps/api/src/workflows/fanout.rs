//! Y6 one approval → N executions (contracts §16.9): the approve decide inserts one execution
//! without a target; the workflow's dispatch arm hands it the first target and inserts one more
//! per other target in the same transaction, each with its own correlation id (own W1 attempt and
//! X4 expectation). Wave-1 rows keep both target columns NULL.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppError;

/// Give `execution` (no target yet) the first of `targets` and insert one `queued` execution per
/// other target, all with `step`. Returns every execution id in `targets` order. Nothing changes
/// when the execution already has a target (a retry), and then only its own id comes back.
pub async fn assign(
    tx: &mut PgConnection,
    ws: Uuid,
    execution: Uuid,
    targets: &[Uuid],
    step: &str,
) -> Result<Vec<Uuid>, AppError> {
    let Some((first, rest)) = targets.split_first() else {
        return Err(AppError::Internal("fan-out without targets".into()));
    };
    let n = sqlx::query!(
        "UPDATE workflow_executions SET target_entity_id = $3, target_step = $4, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND target_entity_id IS NULL",
        ws,
        execution,
        first,
        step,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return Ok(vec![execution]);
    }
    let mut ids = vec![execution];
    ids.extend(
        sqlx::query_scalar!(
            "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
                 correlation_id, status, target_entity_id, target_step)
             SELECT e.workspace_id, e.approval_request_id, e.workflow_key,
                 'vz-' || replace(gen_random_uuid()::text, '-', ''), 'queued', t.id, $4
             FROM workflow_executions e
             CROSS JOIN unnest($3::uuid[]) WITH ORDINALITY AS t (id, n)
             WHERE e.workspace_id = $1 AND e.id = $2
             ORDER BY t.n
             RETURNING id",
            ws,
            execution,
            rest,
            step,
        )
        .fetch_all(&mut *tx)
        .await?,
    );
    Ok(ids)
}

/// One more `queued` execution on the request of execution `from`, for `entity` and `step`: a
/// step that may only start once another has finished (WF-22 credit note after its receipt).
/// None when the request already has that execution, so it is made at most once.
pub async fn add(
    tx: &mut PgConnection,
    ws: Uuid,
    from: Uuid,
    entity: Uuid,
    step: &str,
) -> Result<Option<Uuid>, AppError> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
             correlation_id, status, target_entity_id, target_step)
         SELECT e.workspace_id, e.approval_request_id, e.workflow_key,
             'vz-' || replace(gen_random_uuid()::text, '-', ''), 'queued', $3, $4
         FROM workflow_executions e
         WHERE e.workspace_id = $1 AND e.id = $2
         ON CONFLICT DO NOTHING
         RETURNING id",
        ws,
        from,
        entity,
        step,
    )
    .fetch_optional(&mut *tx)
    .await?)
}
