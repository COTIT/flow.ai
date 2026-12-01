//! WF-11 SQL. Every query filters `workspace_id`. The view is computed at read time from the
//! run's read runs, filtered by the party's links confirmed now (contracts §16.7: no own table).

use chrono::NaiveDate;
use sqlx::PgExecutor;
use uuid::Uuid;

use super::dto::{Line, RunSummary, Total};

/// A WF-11 group run and its question.
pub struct Run {
    pub id: Uuid,
    pub status: String,
    pub party_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

pub async fn run(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as!(
        Run,
        r#"SELECT id, status, (params->>'party_id')::uuid AS "party_id!",
                  (params->>'date_from')::date AS "from!", (params->>'date_to')::date AS "to!"
           FROM group_runs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf11_customer_view'"#,
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// An entity the party has confirmed records in, and why it cannot be read (if so).
pub struct Target {
    pub entity_id: Uuid,
    pub skipped: Option<String>,
}

pub async fn targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Uuid,
) -> Result<Vec<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        r#"SELECT e.id AS entity_id,
                  CASE WHEN e.status <> 'active' THEN 'entity_paused'
                       WHEN c.status NOT IN ('active', 'degraded') THEN 'connection_inactive' END AS skipped
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           WHERE e.workspace_id = $1
             AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                         AND l.party_id = $2 AND l.entity_id = e.id AND l.status = 'confirmed')
           ORDER BY e.legal_name, e.id"#,
        ws,
        party
    )
    .fetch_all(db)
    .await
}

/// A running source to read: entity, connection, scope and the party's record ids there.
pub struct Pending {
    pub entity_id: Uuid,
    pub connection_id: Uuid,
    pub scope_ref: String,
    pub customers: Vec<String>,
}

pub async fn pending(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    party: Uuid,
) -> Result<Vec<Pending>, sqlx::Error> {
    sqlx::query_as!(
        Pending,
        r#"SELECT e.id AS entity_id, e.connection_id, e.scope_ref,
                  coalesce(array_agg(l.ext_id ORDER BY l.ext_id) FILTER (WHERE l.id IS NOT NULL), '{}')
                      AS "customers!"
           FROM group_run_sources s
           JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
           LEFT JOIN group_party_links l ON l.workspace_id = s.workspace_id AND l.party_id = $3
                AND l.entity_id = e.id AND l.status = 'confirmed'
           WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status = 'running'
           GROUP BY e.id, e.connection_id, e.scope_ref
           ORDER BY e.id"#,
        ws,
        run,
        party
    )
    .fetch_all(db)
    .await
}

/// Totals per entity, currency and kind (sums and counts in SQL, decimal text).
pub async fn totals(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: &Run,
) -> Result<Vec<Total>, sqlx::Error> {
    sqlx::query_as!(
        Total,
        r#"SELECT s.entity_id, r.currency_ref, r.kind AS "kind!", sum(r.amount)::text AS amount,
                  count(*) AS "count!"
           FROM group_run_sources s
           JOIN ext_records r ON r.workspace_id = s.workspace_id AND r.read_run_id = s.read_run_id
           WHERE s.workspace_id = $1 AND s.group_run_id = $2
             AND r.kind IN ('sales_order', 'delivery', 'invoice')
             AND r.doc_date BETWEEN $4 AND $5
             AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                         AND l.party_id = $3 AND l.entity_id = s.entity_id
                         AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id)
           GROUP BY s.entity_id, r.currency_ref, r.kind
           ORDER BY s.entity_id, r.kind, r.currency_ref"#,
        ws,
        run.id,
        run.party_id,
        run.from,
        run.to
    )
    .fetch_all(db)
    .await
}

/// Timeline rows, newest first; at most `limit`.
pub async fn timeline(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: &Run,
    limit: i64,
) -> Result<Vec<Line>, sqlx::Error> {
    sqlx::query_as!(
        Line,
        r#"SELECT s.entity_id, r.kind AS "kind!", r.id AS record_id, r.ext_id,
                  coalesce(r.raw->>'name', r.ext_id) AS "label!", r.doc_date, r.state,
                  r.currency_ref, r.amount::text AS amount, NULL::text AS link
           FROM group_run_sources s
           JOIN ext_records r ON r.workspace_id = s.workspace_id AND r.read_run_id = s.read_run_id
           WHERE s.workspace_id = $1 AND s.group_run_id = $2
             AND r.kind IN ('sales_order', 'delivery', 'invoice')
             AND r.doc_date BETWEEN $4 AND $5
             AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                         AND l.party_id = $3 AND l.entity_id = s.entity_id
                         AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id)
           ORDER BY r.doc_date DESC NULLS LAST, r.kind, r.ext_id
           LIMIT $6"#,
        ws,
        run.id,
        run.party_id,
        run.from,
        run.to,
        limit
    )
    .fetch_all(db)
    .await
}

/// Past views, newest first, and the total.
pub async fn list(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    limit: i64,
    offset: i64,
) -> Result<(Vec<RunSummary>, i64), sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT g.id, g.status, (g.params->>'party_id')::uuid AS "party_id!",
                  coalesce(p.label, '') AS "party_label!", (g.params->>'date_from')::date AS "date_from!",
                  (g.params->>'date_to')::date AS "date_to!", g.created_at, count(*) OVER () AS "total!"
           FROM group_runs g
           LEFT JOIN group_parties p ON p.workspace_id = g.workspace_id
                AND p.id = (g.params->>'party_id')::uuid
           WHERE g.workspace_id = $1 AND g.workflow_key = 'wf11_customer_view'
           ORDER BY g.created_at DESC, g.id
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset
    )
    .fetch_all(db)
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok((
        rows.into_iter()
            .map(|r| RunSummary {
                group_run_id: r.id,
                status: r.status,
                party_id: r.party_id,
                party_label: r.party_label,
                date_from: r.date_from,
                date_to: r.date_to,
                created_at: r.created_at,
            })
            .collect(),
        total,
    ))
}
