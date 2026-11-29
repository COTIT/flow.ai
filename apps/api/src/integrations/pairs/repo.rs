//! SQL for `integration_pairs`. Every workspace query filters by `workspace_id`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// One pair row.
#[derive(Debug, Clone)]
pub struct PairRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_key: String,
    pub source_connection_id: Uuid,
    pub target_connection_id: Uuid,
    pub status: String,
    pub paused_reason: Option<String>,
    pub config: Value,
    pub activated_at: Option<DateTime<Utc>>,
    pub last_polled_at: Option<DateTime<Utc>>,
    pub last_swept_at: Option<DateTime<Utc>>,
    pub last_full_scan_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One page, newest first, plus the total.
pub async fn list(
    db: impl PgExecutor<'_> + Copy,
    ws: Uuid,
    limit: i64,
    offset: i64,
) -> Result<(Vec<PairRow>, i64), sqlx::Error> {
    let rows = sqlx::query_as!(
        PairRow,
        "SELECT id, workspace_id, workflow_key, source_connection_id, target_connection_id,
                status, paused_reason, config, activated_at, last_polled_at, last_swept_at,
                last_full_scan_at, created_at, updated_at
         FROM integration_pairs WHERE workspace_id = $1 ORDER BY id DESC LIMIT $2 OFFSET $3",
        ws,
        limit,
        offset
    )
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_pairs WHERE workspace_id = $1"#,
        ws
    )
    .fetch_one(db)
    .await?;
    Ok((rows, total))
}

/// Every active pair, all workspaces (scheduler fan-out).
pub async fn active(db: impl PgExecutor<'_>) -> Result<Vec<PairRow>, sqlx::Error> {
    sqlx::query_as!(
        PairRow,
        "SELECT id, workspace_id, workflow_key, source_connection_id, target_connection_id,
                status, paused_reason, config, activated_at, last_polled_at, last_swept_at,
                last_full_scan_at, created_at, updated_at
         FROM integration_pairs WHERE status = 'active' ORDER BY id"
    )
    .fetch_all(db)
    .await
}

/// The pair, locked FOR UPDATE, or None.
pub async fn find(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<PairRow>, sqlx::Error> {
    sqlx::query_as!(
        PairRow,
        "SELECT id, workspace_id, workflow_key, source_connection_id, target_connection_id,
                status, paused_reason, config, activated_at, last_polled_at, last_swept_at,
                last_full_scan_at, created_at, updated_at
         FROM integration_pairs WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// New draft pair.
pub async fn insert(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    workflow_key: &str,
    source: Uuid,
    target: Uuid,
    config: &Value,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO integration_pairs
           (workspace_id, workflow_key, source_connection_id, target_connection_id, config, created_by)
         VALUES ($1, $6, $2, $3, $4, $5) RETURNING id",
        ws,
        source,
        target,
        config,
        user,
        workflow_key,
    )
    .fetch_one(db)
    .await
}

/// Replace the config.
pub async fn set_config(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    config: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE integration_pairs SET config = $3, updated_at = now() WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
        config
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Status + paused reason; `active` stamps `activated_at` once. True when the row exists.
pub async fn set_status(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE integration_pairs
         SET status = $3, paused_reason = $4, updated_at = now(),
             activated_at = CASE WHEN $3 = 'active' THEN coalesce(activated_at, now()) ELSE activated_at END
         WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
        status,
        reason
    )
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The `so_external_id_template` of a WF-05 pair; outer None when the pair is not a report
/// pair of this workspace.
pub async fn join_template(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Option<String>>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT r.template AS \"template?\" FROM integration_pairs p
         LEFT JOIN report_join_rules r ON r.workspace_id = p.workspace_id AND r.pair_id = p.id
              AND r.rule_key = 'so_external_id_template'
         WHERE p.workspace_id = $1 AND p.id = $2 AND p.workflow_key = 'wf05_report'",
        ws,
        pair,
    )
    .fetch_optional(db)
    .await?
    .map(|r| r.template))
}

/// Upsert the `so_external_id_template` of a WF-05 pair; None when the pair is not a report
/// pair of this workspace.
pub async fn save_join_template(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    template: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO report_join_rules (workspace_id, pair_id, rule_key, template)
         SELECT p.workspace_id, p.id, 'so_external_id_template', $3 FROM integration_pairs p
         WHERE p.workspace_id = $1 AND p.id = $2 AND p.workflow_key = 'wf05_report'
         ON CONFLICT (workspace_id, pair_id, rule_key)
             DO UPDATE SET template = EXCLUDED.template, updated_at = now()
         RETURNING template",
        ws,
        pair,
        template,
    )
    .fetch_optional(db)
    .await
}
