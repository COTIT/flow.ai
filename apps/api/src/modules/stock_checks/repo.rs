//! WF-04 HTTP SQL: scopes, checks with their counts (SQL `GROUP BY result`), lines. Every query
//! filters `workspace_id`; one indexed query per lookup.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{ScopeIn, StockScope};

/// The NetSuite connection of a WF-04 pair of `ws`; None: unknown, foreign or another workflow.
pub async fn pair_target(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT target_connection_id FROM integration_pairs
         WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf04_stock'",
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// The pair's scopes, by NetSuite location.
pub async fn scopes(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Vec<StockScope>, sqlx::Error> {
    sqlx::query_as!(
        StockScope,
        "SELECT id, odoo_location_ids, netsuite_location_id, expected_equal, label
         FROM stock_location_scopes WHERE workspace_id = $1 AND pair_id = $2
         ORDER BY netsuite_location_id",
        ws,
        pair,
    )
    .fetch_all(db)
    .await
}

/// Upsert by NetSuite location; scopes not sent are deleted (a scope with history raises the FK).
pub async fn replace_scopes(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    list: &[ScopeIn],
) -> Result<(), sqlx::Error> {
    let keep: Vec<String> = list
        .iter()
        .map(|s| s.netsuite_location_id.clone())
        .collect();
    sqlx::query!(
        "DELETE FROM stock_location_scopes
         WHERE workspace_id = $1 AND pair_id = $2 AND NOT (netsuite_location_id = ANY ($3))",
        ws,
        pair,
        &keep,
    )
    .execute(&mut *tx)
    .await?;
    for s in list {
        sqlx::query!(
            "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
                 netsuite_location_id, expected_equal, label)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (workspace_id, pair_id, netsuite_location_id) DO UPDATE
             SET odoo_location_ids = EXCLUDED.odoo_location_ids,
                 expected_equal = EXCLUDED.expected_equal, label = EXCLUDED.label, updated_at = now()",
            ws,
            pair,
            &s.odoo_location_ids,
            s.netsuite_location_id,
            s.expected_equal,
            s.label,
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// One check with its counts and the counted list total.
#[derive(Debug)]
pub struct CheckRow {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub definition: String,
    pub status: String,
    pub error_category: Option<String>,
    pub freshness_minutes: i32,
    pub counts: Value,
    pub created_at: DateTime<Utc>,
    pub total: i64,
}

/// Checks newest first (or the one check `id`). `error_category` per the §11.3 category map.
pub async fn checks(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    pair: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<CheckRow>, sqlx::Error> {
    sqlx::query_as!(
        CheckRow,
        r#"SELECT c.id, c.pair_id, c.definition, c.status,
                  CASE c.error_class WHEN 'transient' THEN 'transient'
                       WHEN 'auth' THEN 'authorization' WHEN 'permission' THEN 'authorization'
                       WHEN 'validation' THEN 'data' WHEN 'conflict' THEN 'conflict'
                       WHEN 'not_found' THEN 'missing'
                       WHEN 'ambiguous' THEN 'unknown_outcome' WHEN 'unknown' THEN 'unknown_outcome'
                  END AS error_category,
                  c.freshness_minutes,
                  coalesce((SELECT jsonb_object_agg(g.result, g.n) FROM (
                      SELECT l.result, count(*) AS n FROM stock_check_lines l
                      WHERE l.workspace_id = $1 AND l.check_id = c.id GROUP BY l.result) g),
                      '{}') AS "counts!",
                  c.created_at, count(*) OVER () AS "total!"
           FROM stock_checks c
           WHERE c.workspace_id = $1 AND ($2::uuid IS NULL OR c.id = $2)
             AND ($3::uuid IS NULL OR c.pair_id = $3)
           ORDER BY c.created_at DESC, c.id DESC
           LIMIT $4 OFFSET $5"#,
        ws,
        id,
        pair,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// One check line with its labels and the latest case of its subject.
#[derive(Debug)]
pub struct LineRow {
    pub item_label: String,
    pub scope_label: String,
    pub odoo_qty: Option<String>,
    pub netsuite_qty: Option<String>,
    pub diff: Option<String>,
    pub odoo_fetched_at: Option<DateTime<Utc>>,
    pub netsuite_fetched_at: Option<DateTime<Utc>>,
    pub result: String,
    pub reasons: Vec<String>,
    pub case_id: Option<Uuid>,
}

/// Lines of `check`, optionally one result only. Bounded by the pair's mappings × scopes.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    check: Uuid,
    result: Option<&str>,
) -> Result<Vec<LineRow>, sqlx::Error> {
    sqlx::query_as!(
        LineRow,
        r#"SELECT coalesce(m.source_label, 'Odoo product ' || m.source_id) AS "item_label!",
                  s.label AS scope_label, l.odoo_qty::text, l.netsuite_qty::text, l.diff::text,
                  l.odoo_fetched_at, l.netsuite_fetched_at, l.result, l.reasons,
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf04_stock'
                     AND rc.pair_id = c.pair_id
                     AND rc.subject_ref = 'stock:' || l.scope_id || ':' || l.item_map_id
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM stock_check_lines l
           JOIN stock_checks c ON c.workspace_id = l.workspace_id AND c.id = l.check_id
           JOIN integration_mappings m ON m.workspace_id = l.workspace_id AND m.id = l.item_map_id
           JOIN stock_location_scopes s ON s.workspace_id = l.workspace_id AND s.id = l.scope_id
           WHERE l.workspace_id = $1 AND l.check_id = $2 AND ($3::text IS NULL OR l.result = $3)
           ORDER BY s.label, m.source_id"#,
        ws,
        check,
        result,
    )
    .fetch_all(db)
    .await
}
