//! WF-21 SQL: tolerances, the rate lines (pairs, normalisation, spread and state in one
//! `INSERT … SELECT`), cases, and the run view. Every query filters `workspace_id`.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{FxTolerance, TolInput};

/// The workspace's tolerances, by pair.
pub async fn tolerances(
    db: impl PgExecutor<'_>,
    ws: Uuid,
) -> Result<Vec<FxTolerance>, sqlx::Error> {
    sqlx::query_as!(
        FxTolerance,
        r#"SELECT base_ref, quote_ref, trim_scale(tolerance_pct)::text AS "tolerance_pct!"
           FROM fx_tolerances WHERE workspace_id = $1 ORDER BY base_ref, quote_ref"#,
        ws,
    )
    .fetch_all(db)
    .await
}

/// Full replace: pairs left out are removed, the rest upserted.
pub async fn replace(
    tx: &mut PgConnection,
    ws: Uuid,
    rows: &[TolInput],
    user: Uuid,
) -> Result<(), sqlx::Error> {
    let b: Vec<String> = rows.iter().map(|r| r.base_ref.clone()).collect();
    let q: Vec<String> = rows.iter().map(|r| r.quote_ref.clone()).collect();
    let p: Vec<Decimal> = rows.iter().map(|r| r.tolerance_pct).collect();
    sqlx::query!(
        "DELETE FROM fx_tolerances
         WHERE workspace_id = $1
           AND (base_ref, quote_ref) NOT IN (SELECT * FROM unnest($2::text[], $3::text[]))",
        ws,
        &b,
        &q,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO fx_tolerances (workspace_id, base_ref, quote_ref, tolerance_pct, created_by)
         SELECT $1, x.b, x.q, x.p, $5
         FROM unnest($2::text[], $3::text[], $4::numeric[]) AS x(b, q, p)
         ON CONFLICT (workspace_id, base_ref, quote_ref) DO UPDATE
         SET tolerance_pct = excluded.tolerance_pct, updated_at = now()",
        ws,
        &b,
        &q,
        &p,
        user,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// A WF-21 group run and its date.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub status: String,
    pub rate_date: NaiveDate,
}

/// The run, `None` for unknown, foreign or another workflow's id.
pub async fn run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        r#"SELECT id, status, as_of AS "rate_date!"
           FROM group_runs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf21_fx_rates'"#,
        ws,
        gr,
    )
    .fetch_optional(db)
    .await
}

/// The run's lines, one per pair × entity read. Pairs: the asked ones; none asked = the tolerance
/// pairs plus every other pair read (base = the code that is no entity's functional currency,
/// else the first alphabetically). Each entity's rate is its record of that pair on the date, the
/// pair's own orientation first, else 1 / the inverse record (G10); none = `missing`. State over
/// the rates present: all equal, spread within the tolerance (`(max − min) × 100 ≤ pct × min`,
/// either orientation's tolerance; none = exact), or `differs`. Entities not read get no line.
pub async fn fill_lines(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH g AS (
               SELECT as_of AS d, params->'pairs' AS pairs, coalesce(jsonb_typeof(params->'pairs') = 'array', false) AS "asked"
               FROM group_runs WHERE workspace_id = $1 AND id = $2),
           src AS (
               SELECT s.entity_id, s.read_run_id FROM group_run_sources s
               WHERE s.workspace_id = $1 AND s.group_run_id = $2
                 AND s.status IN ('succeeded', 'partial') AND s.read_run_id IS NOT NULL),
           recs AS (
               SELECT src.entity_id, r.id, r.ext_id, r.amount,
                      split_part(r.item_ref, '/', 1) AS f, split_part(r.item_ref, '/', 2) AS t
               FROM src
               JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = src.read_run_id
                    AND r.kind = 'currency_rate' AND r.amount > 0
               JOIN g ON r.doc_date = g.d),
           fn AS (
               SELECT e.functional_currency_ref AS c FROM group_run_sources s
               JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
               WHERE s.workspace_id = $1 AND s.group_run_id = $2),
           read_pairs AS (SELECT DISTINCT least(f, t) AS lo, greatest(f, t) AS hi FROM recs),
           want AS (
               SELECT x->>'base_ref' AS base_ref, x->>'quote_ref' AS quote_ref
               FROM g, jsonb_array_elements(g.pairs) x WHERE g.asked
               UNION
               SELECT t.base_ref, t.quote_ref FROM fx_tolerances t, g
               WHERE t.workspace_id = $1 AND NOT g.asked
               UNION
               SELECT CASE WHEN p.lo IN (SELECT c FROM fn) THEN p.hi ELSE p.lo END,
                      CASE WHEN p.lo IN (SELECT c FROM fn) THEN p.lo ELSE p.hi END
               FROM read_pairs p, g
               WHERE NOT g.asked
                 AND NOT EXISTS (SELECT 1 FROM fx_tolerances t
                                 WHERE t.workspace_id = $1 AND least(t.base_ref, t.quote_ref) = p.lo
                                   AND greatest(t.base_ref, t.quote_ref) = p.hi)),
           pick AS (
               SELECT DISTINCT ON (w.base_ref, w.quote_ref, src.entity_id)
                      w.base_ref, w.quote_ref, src.entity_id, r.id AS record_id,
                      CASE WHEN r.f = w.base_ref THEN r.amount ELSE 1 / r.amount END AS rate
               FROM want w CROSS JOIN src
               LEFT JOIN recs r ON r.entity_id = src.entity_id
                    AND ((r.f = w.base_ref AND r.t = w.quote_ref) OR (r.f = w.quote_ref AND r.t = w.base_ref))
               ORDER BY w.base_ref, w.quote_ref, src.entity_id, (r.f = w.base_ref) DESC NULLS LAST, r.ext_id),
           st AS (SELECT base_ref, quote_ref, min(rate) AS lo, max(rate) AS hi FROM pick GROUP BY 1, 2)
           INSERT INTO fx_rate_lines (workspace_id, group_run_id, entity_id, base_ref, quote_ref,
               rate_date, record_id, rate, state)
           SELECT $1, $2, p.entity_id, p.base_ref, p.quote_ref, g.d, p.record_id, p.rate,
                  CASE WHEN p.rate IS NULL THEN 'missing'
                       WHEN st.hi = st.lo THEN 'equal'
                       WHEN (st.hi - st.lo) * 100 <= coalesce(tol.pct, 0) * st.lo THEN 'within_tolerance'
                       ELSE 'differs' END
           FROM pick p
           JOIN st ON st.base_ref = p.base_ref AND st.quote_ref = p.quote_ref
           CROSS JOIN g
           LEFT JOIN LATERAL (
               SELECT t.tolerance_pct AS pct FROM fx_tolerances t
               WHERE t.workspace_id = $1
                 AND ((t.base_ref = p.base_ref AND t.quote_ref = p.quote_ref)
                      OR (t.base_ref = p.quote_ref AND t.quote_ref = p.base_ref))
               ORDER BY t.base_ref = p.base_ref DESC LIMIT 1) tol ON true
           ON CONFLICT (group_run_id, entity_id, base_ref, quote_ref, rate_date) DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One case per pair and date beyond tolerance, on the first differing entity by name, citing its
/// read run; evidence lists every entity's rate. Missing rates are listed, not cased.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT DISTINCT ON (l.base_ref, l.quote_ref, l.rate_date)
                  $1, 'wf21_fx_rates', $2, l.entity_id,
                  'fx:' || l.base_ref || '/' || l.quote_ref || ':' || l.rate_date, 'fx_rate_differs',
                  s.read_run_id,
                  jsonb_build_object(
                      'summary', l.base_ref || '/' || l.quote_ref || ' · ' || l.rate_date,
                      'record_ids', (SELECT jsonb_agg(x.record_id ORDER BY x.record_id) FROM fx_rate_lines x
                                     WHERE x.workspace_id = $1 AND x.group_run_id = $2
                                       AND x.base_ref = l.base_ref AND x.quote_ref = l.quote_ref
                                       AND x.record_id IS NOT NULL),
                      'rates', (SELECT jsonb_agg(jsonb_build_object('entity_id', x.entity_id,
                                    'rate', trim_scale(x.rate)::text) ORDER BY x.entity_id)
                                FROM fx_rate_lines x
                                WHERE x.workspace_id = $1 AND x.group_run_id = $2
                                  AND x.base_ref = l.base_ref AND x.quote_ref = l.quote_ref))
           FROM fx_rate_lines l
           JOIN group_run_sources s ON s.workspace_id = l.workspace_id AND s.group_run_id = l.group_run_id
                AND s.entity_id = l.entity_id
           JOIN group_entities e ON e.workspace_id = l.workspace_id AND e.id = l.entity_id
           WHERE l.workspace_id = $1 AND l.group_run_id = $2 AND l.state = 'differs'
             AND s.read_run_id IS NOT NULL
           ORDER BY l.base_ref, l.quote_ref, l.rate_date, e.legal_name, e.id
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for open WF-21 cases of a pair and date this run compared
/// (two or more rates present) and no longer finds beyond tolerance. Call only after a fully
/// succeeded run.
pub async fn resolve_gone(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH seen AS (
               SELECT 'fx:' || base_ref || '/' || quote_ref || ':' || rate_date AS subject
               FROM fx_rate_lines
               WHERE workspace_id = $1 AND group_run_id = $2
               GROUP BY base_ref, quote_ref, rate_date
               HAVING count(rate) >= 2 AND NOT bool_or(state = 'differs')),
           gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               FROM seen
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf21_fx_rates'
                 AND rc.status IN ('open', 'awaiting_correction') AND rc.subject_ref = seen.subject
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM gone"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One pair of a run: spread over the rates present (SQL), state, latest case.
#[derive(Debug)]
pub struct PairRow {
    pub base_ref: String,
    pub quote_ref: String,
    pub spread_pct: Option<String>,
    pub state: String,
    pub case_id: Option<Uuid>,
}

/// Up to 200 pairs of a run: differing first, then missing, within tolerance, equal.
pub async fn pairs(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<PairRow>, sqlx::Error> {
    sqlx::query_as!(
        PairRow,
        r#"SELECT l.base_ref, l.quote_ref,
                  CASE WHEN count(l.rate) >= 2
                       THEN trim_scale(round((max(l.rate) - min(l.rate)) * 100 / min(l.rate), 4))::text
                  END AS spread_pct,
                  CASE WHEN bool_or(l.state = 'differs') THEN 'differs'
                       WHEN bool_or(l.state = 'missing') THEN 'missing'
                       WHEN bool_or(l.state = 'within_tolerance') THEN 'within_tolerance'
                       ELSE 'equal' END AS "state!",
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf21_fx_rates'
                     AND rc.subject_ref = 'fx:' || l.base_ref || '/' || l.quote_ref || ':' || l.rate_date
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM fx_rate_lines l
           WHERE l.workspace_id = $1 AND l.group_run_id = $2
           GROUP BY l.base_ref, l.quote_ref, l.rate_date
           ORDER BY bool_or(l.state = 'differs') DESC, bool_or(l.state = 'missing') DESC,
                    l.base_ref, l.quote_ref
           LIMIT 200"#,
        ws,
        gr,
    )
    .fetch_all(db)
    .await
}

/// One entity's normalised rate of a pair.
#[derive(Debug)]
pub struct RateRow {
    pub base_ref: String,
    pub quote_ref: String,
    pub entity_id: Uuid,
    pub rate: Option<String>,
    pub state: String,
}

/// A run's lines, by pair then entity name (bounded by the 200 pairs × the group's entities).
pub async fn rates(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<RateRow>, sqlx::Error> {
    sqlx::query_as!(
        RateRow,
        r#"SELECT l.base_ref, l.quote_ref, l.entity_id, trim_scale(l.rate)::text AS rate, l.state
           FROM fx_rate_lines l
           JOIN group_entities e ON e.workspace_id = l.workspace_id AND e.id = l.entity_id
           WHERE l.workspace_id = $1 AND l.group_run_id = $2
           ORDER BY l.base_ref, l.quote_ref, e.legal_name, e.id
           LIMIT 10000"#,
        ws,
        gr,
    )
    .fetch_all(db)
    .await
}

/// Runs of `ws`, newest first, with the total.
#[derive(Debug)]
pub struct SummaryRow {
    pub group_run_id: Uuid,
    pub status: String,
    pub rate_date: NaiveDate,
    pub differs: i64,
    pub created_at: DateTime<Utc>,
    pub total: i64,
}

/// One page of runs.
pub async fn list(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<SummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        SummaryRow,
        r#"SELECT g.id AS group_run_id, g.status, g.as_of AS "rate_date!",
                  (SELECT count(DISTINCT (l.base_ref, l.quote_ref)) FROM fx_rate_lines l
                   WHERE l.workspace_id = g.workspace_id AND l.group_run_id = g.id
                     AND l.state = 'differs') AS "differs!",
                  g.created_at, count(*) OVER () AS "total!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.workflow_key = 'wf21_fx_rates'
           ORDER BY g.created_at DESC, g.id DESC
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}
