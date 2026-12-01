//! Cross-report SQL. Every query filters `workspace_id`; totals and counts are summed here.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{Counts, LeftRef, RightRef, RowOut, Total};
use crate::workflows::wf05_report::WORKFLOW_KEY;

/// An active WF-05 pair of this workspace.
pub async fn pair_ok(db: impl PgExecutor<'_>, ws: Uuid, pair: Uuid) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        "SELECT 1 FROM integration_pairs
         WHERE workspace_id = $1 AND id = $2 AND workflow_key = $3 AND status = 'active'",
        ws,
        pair,
        WORKFLOW_KEY,
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

/// Whether `template` reads the pair's systems: `shipped_not_invoiced` needs a Zoho Inventory or
/// Sayla Office source (§12.9, §15.10), the others neither.
pub async fn template_fits(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    template: &str,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        r#"SELECT ($3 = 'shipped_not_invoiced') = (c.provider IN ('zoho_inventory', 'office'))
                  AS "fits!"
           FROM integration_pairs p
           JOIN integration_connections c ON c.workspace_id = p.workspace_id
                AND c.id = p.source_connection_id
           WHERE p.workspace_id = $1 AND p.id = $2"#,
        ws,
        pair,
        template,
    )
    .fetch_optional(db)
    .await?
    .unwrap_or(false))
}

/// A queued run. `params` is `{"date_from","date_to"}`.
#[allow(clippy::too_many_arguments)]
pub async fn insert_run(
    conn: &mut PgConnection,
    ws: Uuid,
    definition: Option<Uuid>,
    pair: Uuid,
    template: &str,
    tz: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO report_runs (workspace_id, definition_id, pair_id, template_key, params, tz,
             date_from, date_to)
         VALUES ($1, $2, $3, $4,
                 jsonb_build_object('date_from', $6::date::text, 'date_to', $7::date::text),
                 $5, $6, $7)
         RETURNING id",
        ws,
        definition,
        pair,
        template,
        tz,
        from,
        to,
    )
    .fetch_one(conn)
    .await
}

/// Run head.
pub struct RunHead {
    pub id: Uuid,
    pub template_key: String,
    pub pair_id: Uuid,
    pub status: String,
    pub partial_reason: Option<String>,
    pub error_class: Option<String>,
    pub tz: String,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub as_of: Option<DateTime<Utc>>,
}

/// Head of one run; the failed read's class when it failed.
pub async fn head(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<RunHead>, sqlx::Error> {
    sqlx::query_as!(
        RunHead,
        r#"SELECT r.id, r.template_key, r.pair_id, r.status,
                  (SELECT x.partial_reason FROM ext_read_runs x WHERE x.workspace_id = r.workspace_id
                     AND x.id IN (r.odoo_read_run_id, r.netsuite_read_run_id)
                     AND x.status = 'partial' ORDER BY x.started_at LIMIT 1) AS partial_reason,
                  (SELECT x.error_class FROM ext_read_runs x WHERE x.workspace_id = r.workspace_id
                     AND x.id IN (r.odoo_read_run_id, r.netsuite_read_run_id)
                     AND x.status = 'failed' ORDER BY x.started_at DESC LIMIT 1) AS error_class,
                  r.tz, r.date_from, r.date_to, r.as_of
           FROM report_runs r WHERE r.workspace_id = $1 AND r.id = $2"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Sum and count per currency and match state.
pub async fn totals(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<Total>, sqlx::Error> {
    sqlx::query_as!(
        Total,
        r#"SELECT currency_ref, match_state AS "match_state!", sum(amount)::text AS amount,
                  count(*) AS "count!"
           FROM report_rows WHERE workspace_id = $1 AND run_id = $2
           GROUP BY currency_ref, match_state ORDER BY currency_ref NULLS LAST, match_state"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await
}

/// Rows per match state.
pub async fn counts(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<Counts, sqlx::Error> {
    sqlx::query_as!(
        Counts,
        r#"SELECT count(*) FILTER (WHERE match_state = 'matched') AS "matched!",
                  count(*) FILTER (WHERE match_state = 'unmatched') AS "unmatched!",
                  count(*) FILTER (WHERE match_state = 'ambiguous') AS "ambiguous!"
           FROM report_rows WHERE workspace_id = $1 AND run_id = $2"#,
        ws,
        run,
    )
    .fetch_one(db)
    .await
}

/// One page of rows with their source records; `state` filters by match state.
pub async fn rows(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    state: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<RowOut>, sqlx::Error> {
    let found = sqlx::query!(
        r#"SELECT l.id AS left_id, l.kind, l.ext_id, l.doc_date, l.event_at,
                  coalesce((SELECT o.raw->>'salesorder_number' || ' · ' || coalesce(l.raw->>'name', l.ext_id)
                            FROM ext_records o
                            WHERE l.kind = 'sales_order_line' AND o.workspace_id = l.workspace_id
                              AND o.read_run_id = l.read_run_id AND o.kind = 'sales_order'
                              AND o.ext_id = l.parent_ext_id),
                           l.raw->>'name', l.raw->>'tranId', l.ext_id) AS "label!",
                  r.match_state, r.currency_ref, r.amount::text AS amount,
                  coalesce((SELECT jsonb_agg(jsonb_build_object('record_id', x.id, 'kind', x.kind,
                                'ext_id', x.ext_id,
                                'label', coalesce(x.raw->>'tranId', x.raw->>'name', x.ext_id))
                                ORDER BY x.ext_id)
                            FROM ext_records x
                            WHERE x.workspace_id = r.workspace_id AND x.id = ANY (r.right_record_ids)),
                           '[]') AS "right!"
           FROM report_rows r
           JOIN ext_records l ON l.workspace_id = r.workspace_id AND l.id = r.left_record_id
           WHERE r.workspace_id = $1 AND r.run_id = $2 AND ($3::text IS NULL OR r.match_state = $3)
           ORDER BY r.match_state DESC, r.id LIMIT $4 OFFSET $5"#,
        ws,
        run,
        state,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?;
    found
        .into_iter()
        .map(|r| {
            Ok(RowOut {
                left: LeftRef {
                    record_id: r.left_id,
                    kind: r.kind,
                    ext_id: r.ext_id,
                    label: r.label,
                    doc_date: r.doc_date,
                    event_at: r.event_at,
                },
                right: serde_json::from_value::<Vec<RightRef>>(r.right)
                    .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
                match_state: r.match_state,
                currency_ref: r.currency_ref,
                amount: r.amount,
            })
        })
        .collect()
}

/// A definition.
pub async fn insert_definition(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    template: &str,
    params: &Value,
    saved: bool,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO report_definitions (workspace_id, pair_id, template_key, params, saved, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        ws,
        pair,
        template,
        params,
        saved,
        user,
    )
    .fetch_one(db)
    .await
}

/// Definition row.
pub struct DefinitionRow {
    pub id: Uuid,
    pub template_key: String,
    pub pair_id: Uuid,
    pub params: Value,
    pub saved: bool,
    pub user_id: Option<Uuid>,
    pub name: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// The workspace's definitions, newest first (at most 200).
pub async fn definitions(
    db: impl PgExecutor<'_>,
    ws: Uuid,
) -> Result<Vec<DefinitionRow>, sqlx::Error> {
    sqlx::query_as!(
        DefinitionRow,
        r#"SELECT d.id, d.template_key, d.pair_id, d.params, d.saved, d.created_by AS user_id,
                  nullif(trim(concat_ws(' ', u.first_name, u.last_name)), '') AS name, d.created_at
           FROM report_definitions d LEFT JOIN users u ON u.id = d.created_by
           WHERE d.workspace_id = $1 ORDER BY d.created_at DESC, d.id DESC LIMIT 200"#,
        ws,
    )
    .fetch_all(db)
    .await
}

/// A member's saved definition whose pair is still an active WF-05 pair.
pub struct Saved {
    pub id: Uuid,
    pub template_key: String,
    pub pair_id: Uuid,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    /// Provider of the pair's source connection.
    pub provider: String,
}

/// `user`'s saved definitions on active WF-05 pairs, oldest first.
pub async fn saved(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    user: Uuid,
) -> Result<Vec<Saved>, sqlx::Error> {
    sqlx::query_as!(
        Saved,
        r#"SELECT d.id, d.template_key, d.pair_id,
                  (d.params->>'date_from')::date AS "date_from!",
                  (d.params->>'date_to')::date AS "date_to!", c.provider
           FROM report_definitions d
           JOIN integration_pairs p ON p.workspace_id = d.workspace_id AND p.id = d.pair_id
           JOIN integration_connections c ON c.workspace_id = p.workspace_id
                AND c.id = p.source_connection_id
           WHERE d.workspace_id = $1 AND d.created_by = $2 AND d.saved
             AND p.workflow_key = $3 AND p.status = 'active'
           ORDER BY d.created_at, d.id"#,
        ws,
        user,
        WORKFLOW_KEY,
    )
    .fetch_all(db)
    .await
}

/// Latest finished run of a definition with its exception counts.
pub struct Latest {
    pub run_id: Uuid,
    pub tz: String,
    pub as_of: Option<DateTime<Utc>>,
    pub status: String,
    pub unmatched: i64,
    pub ambiguous: i64,
}

/// The newest `succeeded` or `partial` run of `definition`.
pub async fn latest(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    definition: Uuid,
) -> Result<Option<Latest>, sqlx::Error> {
    sqlx::query_as!(
        Latest,
        r#"SELECT r.id AS run_id, r.tz, r.as_of, r.status,
                  (SELECT count(*) FROM report_rows x WHERE x.workspace_id = r.workspace_id
                     AND x.run_id = r.id AND x.match_state = 'unmatched') AS "unmatched!",
                  (SELECT count(*) FROM report_rows x WHERE x.workspace_id = r.workspace_id
                     AND x.run_id = r.id AND x.match_state = 'ambiguous') AS "ambiguous!"
           FROM report_runs r
           WHERE r.workspace_id = $1 AND r.definition_id = $2 AND r.status IN ('succeeded', 'partial')
           ORDER BY r.created_at DESC, r.id DESC LIMIT 1"#,
        ws,
        definition,
    )
    .fetch_optional(db)
    .await
}

/// A queued or running run of the same pair, template and dates, if any.
pub async fn open_run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    template: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM report_runs
         WHERE workspace_id = $1 AND pair_id = $2 AND template_key = $3 AND date_from = $4
           AND date_to = $5 AND status IN ('queued', 'running')
         ORDER BY created_at DESC LIMIT 1",
        ws,
        pair,
        template,
        from,
        to,
    )
    .fetch_optional(db)
    .await
}

/// `user`'s saved definitions in this workspace.
pub async fn saved_count(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    user: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM report_definitions
           WHERE workspace_id = $1 AND created_by = $2 AND saved"#,
        ws,
        user,
    )
    .fetch_one(db)
    .await
}
