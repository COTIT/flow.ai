//! WF-07 run SQL: published definitions to poll, run and step rows, CAS moves, approval rows.
//! Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::error::AppError;

/// A published definition whose trigger pair is active.
#[derive(Debug, Clone)]
pub struct Published {
    pub workspace_id: Uuid,
    pub definition_id: Uuid,
    pub version_id: Uuid,
    pub spec: Value,
    pub published_at: DateTime<Utc>,
    pub pair_id: Uuid,
}

/// Published, not retired definitions with their newest published version (new runs pin it).
pub async fn published(db: impl PgExecutor<'_>, limit: i64) -> Result<Vec<Published>, AppError> {
    Ok(sqlx::query_as!(
        Published,
        r#"SELECT d.workspace_id, d.id AS definition_id, v.id AS version_id, v.spec,
                  v.published_at AS "published_at!", p.id AS pair_id
           FROM workflow_definitions d
           JOIN LATERAL (SELECT x.id, x.spec, x.published_at FROM workflow_definition_versions x
                         WHERE x.workspace_id = d.workspace_id AND x.definition_id = d.id
                           AND x.published_at IS NOT NULL
                         ORDER BY x.version DESC LIMIT 1) v ON true
           JOIN integration_pairs p ON p.workspace_id = d.workspace_id
            AND p.id::text = lower(v.spec #>> '{steps,0,params,pair_id}')
           WHERE d.status = 'published' AND p.status = 'active' AND p.workflow_key = 'wf07_custom'
           ORDER BY d.id LIMIT $1"#,
        limit,
    )
    .fetch_all(db)
    .await?)
}

/// Capability keys any of the pair's connections failed on its last probe.
pub async fn failed_capabilities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Vec<String>, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT coalesce(array_agg(DISTINCT c->>'key'), '{}') AS "keys!"
           FROM integration_pairs p
           JOIN integration_connections k ON k.workspace_id = p.workspace_id
            AND k.id IN (p.source_connection_id, p.target_connection_id)
           CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(k.last_probe) = 'array'
                                                        THEN k.last_probe ELSE '[]' END) c
           WHERE p.workspace_id = $1 AND p.id = $2 AND c->>'ok' = 'false'"#,
        ws,
        pair,
    )
    .fetch_one(db)
    .await?)
}

/// Start a run on `version` for one trigger record: steps all `pending`, step 0 `done` with
/// `output`, `current_step` 1. The correlation id derives from definition + trigger, so a
/// second poll of the same order starts nothing. Returns the new run id.
#[allow(clippy::too_many_arguments)]
pub async fn start_run(
    tx: &mut PgConnection,
    ws: Uuid,
    definition: Uuid,
    version: Uuid,
    trigger_ref: &str,
    steps: &[(String, Option<String>)],
    output: &Value,
) -> Result<Option<Uuid>, AppError> {
    let Some(run) = sqlx::query_scalar!(
        "INSERT INTO workflow_runs (workspace_id, version_id, trigger_ref, correlation_id, current_step)
         VALUES ($1, $2, $3, 'vz-' || md5($4::text || ':' || $3), 1)
         ON CONFLICT (workspace_id, correlation_id) DO NOTHING RETURNING id",
        ws,
        version,
        trigger_ref,
        definition.to_string(),
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };
    let keys: Vec<String> = steps.iter().map(|s| s.0.clone()).collect();
    let caps: Vec<Option<String>> = steps.iter().map(|s| s.1.clone()).collect();
    sqlx::query!(
        "INSERT INTO workflow_run_steps (workspace_id, run_id, step_no, step_key, capability_key,
             status, output)
         SELECT $1, $2, (n - 1)::int, k, c, CASE WHEN n = 1 THEN 'done' ELSE 'pending' END,
                CASE WHEN n = 1 THEN $5::jsonb END
         FROM unnest($3::text[], $4::text[]) WITH ORDINALITY AS s(k, c, n)",
        ws,
        run,
        &keys,
        &caps as &[Option<String>],
        output,
    )
    .execute(&mut *tx)
    .await?;
    Ok(Some(run))
}

/// A live run with its pinned spec.
#[derive(Debug, Clone)]
pub struct Run {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub status: String,
    pub current_step: i32,
    pub trigger_ref: String,
    pub spec: Value,
    pub definition_id: Uuid,
    pub version: i32,
    pub published_by: Option<Uuid>,
}

pub async fn run(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Run>, AppError> {
    Ok(sqlx::query_as!(
        Run,
        "SELECT r.id, r.workspace_id, r.status, r.current_step, r.trigger_ref, v.spec,
                v.definition_id, v.version, v.published_by
         FROM workflow_runs r
         JOIN workflow_definition_versions v ON v.workspace_id = r.workspace_id AND v.id = r.version_id
         WHERE r.workspace_id = $1 AND r.id = $2",
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

/// Runs the tick advances (never `waiting_handoff`: a person moves those), least recently
/// touched first.
pub async fn live_runs(db: impl PgExecutor<'_>, limit: i64) -> Result<Vec<(Uuid, Uuid)>, AppError> {
    Ok(sqlx::query!(
        "SELECT workspace_id, id FROM workflow_runs
         WHERE status IN ('running', 'waiting_approval', 'waiting_data')
         ORDER BY updated_at, id LIMIT $1",
        limit,
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.workspace_id, r.id))
    .collect())
}

/// One step row.
#[derive(Debug, Clone)]
pub struct StepRow {
    pub status: String,
    pub output: Option<Value>,
    pub due_at: Option<DateTime<Utc>>,
    pub approval_request_id: Option<Uuid>,
    pub execution_id: Option<Uuid>,
}

pub async fn steps(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<Vec<StepRow>, AppError> {
    Ok(sqlx::query_as!(
        StepRow,
        "SELECT status, output, due_at, approval_request_id, execution_id
         FROM workflow_run_steps WHERE workspace_id = $1 AND run_id = $2 ORDER BY step_no",
        ws,
        run,
    )
    .fetch_all(db)
    .await?)
}

/// CAS on the run: `(step, status)` → `(to_step, to_status)`. False when another worker moved it.
pub async fn move_run(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    from: (i32, &str),
    to: (i32, &str),
) -> Result<bool, AppError> {
    let n = sqlx::query!(
        "UPDATE workflow_runs SET current_step = $5, status = $6, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND current_step = $3 AND status = $4",
        ws,
        run,
        from.0,
        from.1,
        to.0,
        to.1,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    Ok(n == 1)
}

/// Columns a step change sets; `None` keeps the stored value.
#[derive(Debug, Default)]
pub struct StepPatch {
    pub output: Option<Value>,
    pub due_at: Option<DateTime<Utc>>,
    pub approval_request_id: Option<Uuid>,
    pub execution_id: Option<Uuid>,
}

pub async fn set_step(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    step_no: i32,
    status: &str,
    p: StepPatch,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE workflow_run_steps
         SET status = $4, output = coalesce($5, output), due_at = coalesce($6, due_at),
             approval_request_id = coalesce($7, approval_request_id),
             execution_id = coalesce($8, execution_id), updated_at = now()
         WHERE workspace_id = $1 AND run_id = $2 AND step_no = $3",
        ws,
        run,
        step_no,
        status,
        p.output,
        p.due_at,
        p.approval_request_id,
        p.execution_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Every `pending` step from `from` on → `skipped`.
pub async fn skip_rest(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    from: i32,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE workflow_run_steps SET status = 'skipped', updated_at = now()
         WHERE workspace_id = $1 AND run_id = $2 AND step_no >= $3 AND status = 'pending'",
        ws,
        run,
        from,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Nothing moved: send the run to the back of the tick's queue.
pub async fn touch(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE workflow_runs SET updated_at = now() WHERE workspace_id = $1 AND id = $2",
        ws,
        run,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// `left op right` over two decimal texts, in SQL `numeric` (R-26). A missing left is false,
/// except `exists`.
pub async fn compare(
    db: impl PgExecutor<'_>,
    left: Option<&str>,
    op: &str,
    right: Option<&str>,
) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT coalesce(CASE $2
             WHEN 'exists' THEN ($1::text) IS NOT NULL
             WHEN 'eq' THEN ($1::text)::numeric = ($3::text)::numeric
             WHEN 'ne' THEN ($1::text)::numeric <> ($3::text)::numeric
             WHEN 'gt' THEN ($1::text)::numeric > ($3::text)::numeric
             WHEN 'gte' THEN ($1::text)::numeric >= ($3::text)::numeric
             WHEN 'lt' THEN ($1::text)::numeric < ($3::text)::numeric
             WHEN 'lte' THEN ($1::text)::numeric <= ($3::text)::numeric
           END, false) AS "x!""#,
        left,
        op,
        right,
    )
    .fetch_one(db)
    .await?)
}

/// What a WF-07 approval request asks (R-27).
pub struct NewApproval<'a> {
    pub pair_id: Uuid,
    pub subject_ref: &'a str,
    pub snapshot: &'a Value,
    pub permission: &'a str,
    pub requester: Option<Uuid>,
    /// Some member other than the requester may decide.
    pub eligible: bool,
}

/// Insert the step's approval request (revision 1; `pending`, or `blocked` with its reason).
/// A repeat for the same subject returns the existing row.
pub async fn approval(
    tx: &mut PgConnection,
    ws: Uuid,
    a: &NewApproval<'_>,
) -> Result<Uuid, AppError> {
    let mut reasons: Vec<String> = vec![];
    if a.requester.is_none() {
        reasons.push("no_requester".into());
    } else if !a.eligible {
        reasons.push("no_eligible_approver".into());
    }
    let status = if reasons.is_empty() {
        "pending"
    } else {
        "blocked"
    };
    sqlx::query!(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status, blocked_reasons)
         VALUES ($1, 'wf07_custom', $2, $3, 1, encode(sha256(convert_to($4::jsonb::text, 'UTF8')), 'hex'),
                 $4, 0, 'XXX', 0, $5, $6, $7, $8)
         ON CONFLICT (workspace_id, workflow_key, subject_ref, revision) DO NOTHING",
        ws,
        a.pair_id,
        a.subject_ref,
        a.snapshot,
        a.permission,
        a.requester,
        status,
        &reasons,
    )
    .execute(&mut *tx)
    .await?;
    Ok(sqlx::query_scalar!(
        "SELECT id FROM approval_requests
         WHERE workspace_id = $1 AND workflow_key = 'wf07_custom' AND subject_ref = $2 AND revision = 1",
        ws,
        a.subject_ref,
    )
    .fetch_one(&mut *tx)
    .await?)
}

/// An approval request's state and the execution an approve created.
pub struct ApprovalState {
    pub status: String,
    pub requester_user_id: Option<Uuid>,
    pub required_permission: Option<String>,
    pub execution_id: Option<Uuid>,
}

pub async fn approval_state(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<ApprovalState>, AppError> {
    Ok(sqlx::query_as!(
        ApprovalState,
        r#"SELECT r.status, r.requester_user_id, r.required_permission, e.id AS "execution_id?"
           FROM approval_requests r
           LEFT JOIN workflow_executions e ON e.workspace_id = r.workspace_id
            AND e.approval_request_id = r.id
           WHERE r.workspace_id = $1 AND r.id = $2"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

/// `blocked` `no_eligible_approver` → `pending` once someone else may decide.
pub async fn unblock_approval(tx: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE approval_requests SET status = 'pending', blocked_reasons = '{}', updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'blocked'
           AND blocked_reasons = '{no_eligible_approver}'",
        ws,
        id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// `pending` → `running` with the step's execution; false when another worker did it first.
pub async fn claim_step(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    step_no: i32,
    execution: Uuid,
) -> Result<bool, AppError> {
    let n = sqlx::query!(
        "UPDATE workflow_run_steps SET status = 'running', execution_id = $4, updated_at = now()
         WHERE workspace_id = $1 AND run_id = $2 AND step_no = $3 AND status = 'pending'",
        ws,
        run,
        step_no,
        execution,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    Ok(n == 1)
}

/// An execution's status, reason and target.
pub struct ExecutionState {
    pub status: String,
    pub reason: Option<String>,
    pub target_ref: Option<String>,
}

pub async fn execution_state(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<ExecutionState>, AppError> {
    Ok(sqlx::query_as!(
        ExecutionState,
        "SELECT status, reason, target_ref FROM workflow_executions WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

/// Trigger refs of `refs` with no run of this definition yet (same correlation id rule as
/// `start_run`).
pub async fn without_run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    definition: Uuid,
    refs: &[String],
) -> Result<Vec<String>, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT t AS "t!" FROM unnest($3::text[]) t
           WHERE NOT EXISTS (SELECT 1 FROM workflow_runs r WHERE r.workspace_id = $1
                               AND r.correlation_id = 'vz-' || md5($2::text || ':' || t))"#,
        ws,
        definition.to_string(),
        refs,
    )
    .fetch_all(db)
    .await?)
}

/// True when `pair` is a pair of `workflow_key` in the workspace.
pub async fn is_pair(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    workflow_key: &str,
) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM integration_pairs
                          WHERE workspace_id = $1 AND id = $2 AND workflow_key = $3) AS "x!""#,
        ws,
        pair,
        workflow_key,
    )
    .fetch_one(db)
    .await?)
}
