//! WF-07 definition and run SQL for the HTTP edge. Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::error::AppError;

/// Pair facts for the validator: workflow key, and keys the connections' last probes failed.
pub async fn pair_facts(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<(String, Vec<String>)>, AppError> {
    Ok(sqlx::query!(
        r#"SELECT p.workflow_key,
                  coalesce((SELECT array_agg(DISTINCT c->>'key')
                            FROM integration_connections k
                            CROSS JOIN LATERAL jsonb_array_elements(
                                CASE WHEN jsonb_typeof(k.last_probe) = 'array' THEN k.last_probe
                                     ELSE '[]' END) c
                            WHERE k.workspace_id = p.workspace_id
                              AND k.id IN (p.source_connection_id, p.target_connection_id)
                              AND c->>'ok' = 'false'), '{}') AS "failed!"
           FROM integration_pairs p WHERE p.workspace_id = $1 AND p.id = $2"#,
        ws,
        pair,
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.workflow_key, r.failed)))
}

/// The definition of `key`, created when new (locked for the next version number).
pub async fn definition_for_key(
    tx: &mut PgConnection,
    ws: Uuid,
    key: &str,
    title: &str,
    user: Uuid,
) -> Result<Uuid, AppError> {
    sqlx::query!(
        "INSERT INTO workflow_definitions (workspace_id, key, title, created_by)
         VALUES ($1, $2, $3, $4) ON CONFLICT (workspace_id, key) DO NOTHING",
        ws,
        key,
        title,
        user,
    )
    .execute(&mut *tx)
    .await?;
    Ok(sqlx::query_scalar!(
        "SELECT id FROM workflow_definitions WHERE workspace_id = $1 AND key = $2 FOR UPDATE",
        ws,
        key,
    )
    .fetch_one(&mut *tx)
    .await?)
}

/// Next version (spec hash in SQL). Title follows the newest draft.
pub async fn insert_version(
    tx: &mut PgConnection,
    ws: Uuid,
    definition: Uuid,
    title: &str,
    spec: &Value,
    validation: &Value,
    user: Uuid,
) -> Result<i32, AppError> {
    sqlx::query!(
        "UPDATE workflow_definitions SET title = $3, updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        definition,
        title,
    )
    .execute(&mut *tx)
    .await?;
    Ok(sqlx::query_scalar!(
        "INSERT INTO workflow_definition_versions (workspace_id, definition_id, version, spec,
             spec_hash, validation, created_by)
         SELECT $1, $2, coalesce(max(version), 0) + 1, $3,
                encode(sha256(convert_to($3::jsonb::text, 'UTF8')), 'hex'), $4, $5
         FROM workflow_definition_versions WHERE workspace_id = $1 AND definition_id = $2
         RETURNING version",
        ws,
        definition,
        spec,
        validation,
        user,
    )
    .fetch_one(&mut *tx)
    .await?)
}

/// Definition header row.
pub struct DefinitionRow {
    pub id: Uuid,
    pub key: String,
    pub title: String,
    pub status: String,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub total: i64,
}

/// One page of definitions (`id` = one), newest first.
pub async fn definitions(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<DefinitionRow>, AppError> {
    Ok(sqlx::query_as!(
        DefinitionRow,
        r#"SELECT d.id, d.key, d.title, d.status, d.created_by,
                  concat_ws(' ', u.first_name, u.last_name) AS "created_by_name!",
                  d.created_at, d.updated_at, count(*) OVER () AS "total!"
           FROM workflow_definitions d JOIN users u ON u.id = d.created_by
           WHERE d.workspace_id = $1 AND ($2::uuid IS NULL OR d.id = $2)
           ORDER BY d.id DESC LIMIT $3 OFFSET $4"#,
        ws,
        id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?)
}

/// Version row with author and publisher names.
pub struct VersionRow {
    pub definition_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub spec: Value,
    pub spec_hash: String,
    pub validation: Value,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub published_by: Option<Uuid>,
    pub published_by_name: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Versions of the given definitions, newest first.
pub async fn versions(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    definitions: &[Uuid],
) -> Result<Vec<VersionRow>, AppError> {
    Ok(sqlx::query_as!(
        VersionRow,
        r#"SELECT v.definition_id, v.id, v.version, v.spec, v.spec_hash, v.validation, v.created_by,
                  concat_ws(' ', a.first_name, a.last_name) AS "created_by_name!",
                  v.published_by, concat_ws(' ', p.first_name, p.last_name) AS published_by_name,
                  v.published_at, v.created_at
           FROM workflow_definition_versions v
           JOIN users a ON a.id = v.created_by
           LEFT JOIN users p ON p.id = v.published_by
           WHERE v.workspace_id = $1 AND v.definition_id = ANY($2)
           ORDER BY v.definition_id, v.version DESC"#,
        ws,
        definitions,
    )
    .fetch_all(db)
    .await?)
}

/// One version; locked when called in the publish transaction (`FOR UPDATE OF v`).
pub async fn version(
    tx: &mut PgConnection,
    ws: Uuid,
    definition: Uuid,
    version: i32,
) -> Result<Option<VersionRow>, AppError> {
    Ok(sqlx::query_as!(
        VersionRow,
        r#"SELECT v.definition_id, v.id, v.version, v.spec, v.spec_hash, v.validation, v.created_by,
                  concat_ws(' ', a.first_name, a.last_name) AS "created_by_name!",
                  v.published_by, concat_ws(' ', p.first_name, p.last_name) AS published_by_name,
                  v.published_at, v.created_at
           FROM workflow_definition_versions v
           JOIN users a ON a.id = v.created_by
           LEFT JOIN users p ON p.id = v.published_by
           WHERE v.workspace_id = $1 AND v.definition_id = $2 AND v.version = $3
           FOR UPDATE OF v"#,
        ws,
        definition,
        version,
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// Set published (four eyes is also a DB CHECK) and refresh the stored report.
pub async fn publish(
    tx: &mut PgConnection,
    ws: Uuid,
    version: Uuid,
    definition: Uuid,
    user: Uuid,
    validation: &Value,
) -> Result<bool, AppError> {
    let n = sqlx::query!(
        "UPDATE workflow_definition_versions SET published_by = $3, published_at = now(),
             validation = $4
         WHERE workspace_id = $1 AND id = $2 AND published_at IS NULL",
        ws,
        version,
        user,
        validation,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query!(
        "UPDATE workflow_definitions SET status = 'published', updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        definition,
    )
    .execute(&mut *tx)
    .await?;
    Ok(n == 1)
}

/// `retired`: no new runs. False for another workspace's id.
pub async fn retire(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<bool, AppError> {
    let n = sqlx::query!(
        "UPDATE workflow_definitions SET status = 'retired', updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
    )
    .execute(db)
    .await?
    .rows_affected();
    Ok(n == 1)
}

/// Run header row.
pub struct RunRow {
    pub id: Uuid,
    pub definition_id: Uuid,
    pub definition_title: String,
    pub version: i32,
    pub trigger_ref: String,
    pub correlation_id: String,
    pub status: String,
    pub current_step: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub total: i64,
}

/// One page of runs (`id` = one), newest first.
#[allow(clippy::too_many_arguments)]
pub async fn runs(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    definition: Option<Uuid>,
    statuses: Option<&[String]>,
    limit: i64,
    offset: i64,
) -> Result<Vec<RunRow>, AppError> {
    Ok(sqlx::query_as!(
        RunRow,
        r#"SELECT r.id, v.definition_id, d.title AS definition_title, v.version, r.trigger_ref,
                  r.correlation_id, r.status, r.current_step, r.created_at, r.updated_at,
                  count(*) OVER () AS "total!"
           FROM workflow_runs r
           JOIN workflow_definition_versions v ON v.workspace_id = r.workspace_id AND v.id = r.version_id
           JOIN workflow_definitions d ON d.workspace_id = v.workspace_id AND d.id = v.definition_id
           WHERE r.workspace_id = $1 AND ($2::uuid IS NULL OR r.id = $2)
             AND ($3::uuid IS NULL OR v.definition_id = $3)
             AND ($4::text[] IS NULL OR r.status = ANY($4))
           ORDER BY r.id DESC LIMIT $5 OFFSET $6"#,
        ws,
        id,
        definition,
        statuses as Option<&[String]>,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?)
}

/// Step row with its execution.
pub struct StepRow {
    pub step_no: i32,
    pub step_key: String,
    pub capability_key: Option<String>,
    pub status: String,
    pub output: Option<Value>,
    pub due_at: Option<DateTime<Utc>>,
    pub approval_request_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
    pub execution_id: Option<Uuid>,
    pub execution_status: Option<String>,
    pub execution_phase: Option<String>,
    pub execution_reason: Option<String>,
    pub execution_resolution: Option<String>,
    pub execution_error_class: Option<String>,
    pub execution_error_detail: Option<String>,
    pub execution_target_ref: Option<String>,
    pub execution_updated_at: Option<DateTime<Utc>>,
}

pub async fn run_steps(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<StepRow>, AppError> {
    Ok(sqlx::query_as!(
        StepRow,
        r#"SELECT s.step_no, s.step_key, s.capability_key, s.status, s.output, s.due_at,
                  s.approval_request_id, s.updated_at, e.id AS "execution_id?",
                  e.status AS "execution_status?", e.phase AS "execution_phase?",
                  e.reason AS execution_reason, e.resolution AS execution_resolution,
                  e.error_class AS execution_error_class, e.error_detail AS execution_error_detail,
                  e.target_ref AS execution_target_ref, e.updated_at AS "execution_updated_at?"
           FROM workflow_run_steps s
           LEFT JOIN workflow_executions e ON e.workspace_id = s.workspace_id AND e.id = s.execution_id
           WHERE s.workspace_id = $1 AND s.run_id = $2 ORDER BY s.step_no"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await?)
}

/// A run's state, locked for resume / cancel.
pub struct RunLock {
    pub status: String,
    pub current_step: i32,
    pub step_key: Option<String>,
}

pub async fn lock_run(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
) -> Result<Option<RunLock>, AppError> {
    Ok(sqlx::query_as!(
        RunLock,
        r#"SELECT r.status, r.current_step, s.step_key AS "step_key?"
           FROM workflow_runs r
           LEFT JOIN workflow_run_steps s ON s.workspace_id = r.workspace_id AND s.run_id = r.id
            AND s.step_no = r.current_step
           WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE OF r"#,
        ws,
        run,
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// A cancelled run's open approvals and executions.
pub struct Linked {
    pub approval_request_id: Option<Uuid>,
    pub execution_id: Option<Uuid>,
    pub execution_status: Option<String>,
}

/// Every approval of the run's steps and the execution its approve created.
pub async fn linked(tx: &mut PgConnection, ws: Uuid, run: Uuid) -> Result<Vec<Linked>, AppError> {
    Ok(sqlx::query_as!(
        Linked,
        r#"SELECT r.id AS "approval_request_id?",
                  e.id AS "execution_id?", e.status AS "execution_status?"
           FROM workflow_run_steps s
           JOIN approval_requests r ON r.workspace_id = s.workspace_id AND r.id = s.approval_request_id
           LEFT JOIN workflow_executions e ON e.workspace_id = r.workspace_id
            AND e.approval_request_id = r.id
           WHERE s.workspace_id = $1 AND s.run_id = $2"#,
        ws,
        run,
    )
    .fetch_all(&mut *tx)
    .await?)
}

/// Pairs of one workflow in the workspace (`check_stock` → WF-04, `request_purchasing` → WF-06).
pub async fn pairs_of(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    workflow_key: &str,
) -> Result<Vec<Uuid>, AppError> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM integration_pairs WHERE workspace_id = $1 AND workflow_key = $2
         ORDER BY id LIMIT 200",
        ws,
        workflow_key,
    )
    .fetch_all(db)
    .await?)
}
