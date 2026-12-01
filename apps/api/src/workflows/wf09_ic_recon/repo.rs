//! WF-09 SQL (contracts §16.7): run rows, the one `INSERT … SELECT` matcher, cases, and the
//! read-time totals. Every query filters `workspace_id`; all amounts stay `numeric` in SQL.

use chrono::NaiveDate;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// The two entities' declared view of each other (both directions).
#[derive(Debug)]
pub struct Setup {
    pub a_connection: Uuid,
    pub a_scope: String,
    pub a_status: String,
    pub a_currency: String,
    pub b_connection: Uuid,
    pub b_scope: String,
    pub b_status: String,
    pub b_currency: String,
    /// In A's books: B's partner and accounts. None = not declared.
    pub a_partner: Option<String>,
    pub a_accounts: Vec<String>,
    pub b_partner: Option<String>,
    pub b_accounts: Vec<String>,
}

/// Both entities of `ws` and their counterparty rows; None when either entity is unknown.
pub async fn setup(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    a: Uuid,
    b: Uuid,
) -> Result<Option<Setup>, sqlx::Error> {
    sqlx::query_as!(
        Setup,
        r#"SELECT ea.connection_id AS a_connection, ea.scope_ref AS a_scope,
                  ea.status AS a_status, ea.functional_currency_ref AS a_currency,
                  eb.connection_id AS b_connection, eb.scope_ref AS b_scope,
                  eb.status AS b_status, eb.functional_currency_ref AS b_currency,
                  pa.partner_ext_id AS "a_partner?",
                  array_remove(ARRAY[pa.receivable_account_ref, pa.payable_account_ref], NULL) AS "a_accounts!",
                  pb.partner_ext_id AS "b_partner?",
                  array_remove(ARRAY[pb.receivable_account_ref, pb.payable_account_ref], NULL) AS "b_accounts!"
           FROM group_entities ea
           JOIN group_entities eb ON eb.workspace_id = ea.workspace_id AND eb.id = $3
           LEFT JOIN group_entity_counterparties pa ON pa.workspace_id = ea.workspace_id
                AND pa.entity_id = ea.id AND pa.counterparty_entity_id = eb.id
           LEFT JOIN group_entity_counterparties pb ON pb.workspace_id = ea.workspace_id
                AND pb.entity_id = eb.id AND pb.counterparty_entity_id = ea.id
           WHERE ea.workspace_id = $1 AND ea.id = $2"#,
        ws,
        a,
        b,
    )
    .fetch_optional(db)
    .await
}

/// The WF-09 row of a group run (created with it).
pub async fn insert_run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    group_run: Uuid,
    a: Uuid,
    b: Uuid,
    period_end: NaiveDate,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO ic_recon_runs (workspace_id, group_run_id, entity_id, counterparty_entity_id,
             period_end) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (group_run_id) DO NOTHING",
        ws,
        group_run,
        a,
        b,
        period_end,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// What the job needs about a run.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub group_run_id: Uuid,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub period_end: NaiveDate,
    pub window_days: i16,
    pub status: String,
}

/// The WF-09 run of `group_run`.
pub async fn run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    group_run: Uuid,
) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        "SELECT r.id, r.group_run_id, r.entity_id, r.counterparty_entity_id, r.period_end,
                r.window_days, g.status
         FROM ic_recon_runs r
         JOIN group_runs g ON g.workspace_id = r.workspace_id AND g.id = r.group_run_id
         WHERE r.workspace_id = $1 AND r.group_run_id = $2",
        ws,
        group_run,
    )
    .fetch_optional(db)
    .await
}

/// Match both sides' snapshot lines in one `INSERT … SELECT` (contracts §16.7). Pass one pairs
/// currency + amount (b negated) + normalised ref; pass two pairs currency + amount + dates within
/// the window. A pair with exactly one line after the period end is `timing`; both after: dropped.
/// Left over: `unverifiable` when a side is documents only (`docs_only`), `currency_differs` when
/// the same ref sits on the other side in another currency, else `unmatched`. Lines after the
/// period end that match nothing are dropped (D3). Returns the lines written.
pub async fn fill_lines(
    tx: &mut PgConnection,
    ws: Uuid,
    run: &RunRow,
    read_a: Option<Uuid>,
    read_b: Option<Uuid>,
    docs_only: bool,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH l AS (
               SELECT s.side, x.id AS record_id, x.ext_id, x.kind, x.currency_ref AS cur, x.amount,
                      x.doc_date, left(x.raw->>'ref', 200) AS ref,
                      nullif(upper(regexp_replace(coalesce(x.raw->>'ref', ''), '[^A-Za-z0-9]', '', 'g')), '') AS nref,
                      CASE WHEN s.side = 'a' THEN x.amount ELSE -x.amount END AS kamt
               FROM (VALUES ('a', $3::uuid), ('b', $4::uuid)) AS s(side, read_run)
               JOIN ext_records x ON x.workspace_id = $1 AND x.read_run_id = s.read_run
                    AND x.kind IN ('gl_line', 'invoice', 'bill')
                    AND x.amount IS NOT NULL AND x.currency_ref IS NOT NULL AND x.doc_date IS NOT NULL),
           r1 AS (
               SELECT l.*, row_number() OVER (PARTITION BY side, cur, kamt, nref ORDER BY doc_date, ext_id) AS rn
               FROM l WHERE nref IS NOT NULL),
           m1 AS (
               SELECT a.record_id AS ra, b.record_id AS rb, a.doc_date AS da, b.doc_date AS db
               FROM r1 a JOIN r1 b ON a.side = 'a' AND b.side = 'b' AND a.cur = b.cur
                    AND a.kamt = b.kamt AND a.nref = b.nref AND a.rn = b.rn),
           rest AS (
               SELECT l.* FROM l
               WHERE NOT EXISTS (SELECT 1 FROM m1 WHERE l.record_id IN (m1.ra, m1.rb))),
           r2 AS (
               SELECT rest.*, row_number() OVER (PARTITION BY side, cur, kamt ORDER BY doc_date, ext_id) AS rn
               FROM rest),
           m2 AS (
               SELECT a.record_id AS ra, b.record_id AS rb, a.doc_date AS da, b.doc_date AS db
               FROM r2 a JOIN r2 b ON a.side = 'a' AND b.side = 'b' AND a.cur = b.cur
                    AND a.kamt = b.kamt AND a.rn = b.rn
               WHERE abs(a.doc_date - b.doc_date) <= $6::smallint),
           pairs AS (
               SELECT p.*, row_number() OVER (ORDER BY least(p.da, p.db), p.ra) AS no,
                      CASE WHEN (p.da > $5::date) <> (p.db > $5::date) THEN 'timing' ELSE 'matched' END AS res
               FROM (SELECT * FROM m1 UNION ALL SELECT * FROM m2) p
               WHERE p.da <= $5::date OR p.db <= $5::date),
           paired AS (
               SELECT l.side, l.record_id, l.cur, l.amount, l.ref, l.doc_date, p.res, p.no::integer AS no
               FROM pairs p JOIN l ON l.record_id IN (p.ra, p.rb)),
           left_over AS (
               SELECT l.side, l.record_id, l.cur, l.amount, l.ref, l.doc_date,
                      CASE WHEN $7::boolean OR l.kind <> 'gl_line' THEN 'unverifiable'
                           WHEN EXISTS (SELECT 1 FROM l o WHERE o.side <> l.side AND o.nref = l.nref
                                        AND o.cur <> l.cur) THEN 'currency_differs'
                           ELSE 'unmatched' END AS res,
                      NULL::integer AS no
               FROM l
               WHERE l.doc_date <= $5::date
                 AND NOT EXISTS (SELECT 1 FROM m1 WHERE l.record_id IN (m1.ra, m1.rb))
                 AND NOT EXISTS (SELECT 1 FROM m2 WHERE l.record_id IN (m2.ra, m2.rb)))
           INSERT INTO ic_recon_lines (workspace_id, run_id, side, record_id, currency_ref, amount, ref,
               doc_date, result, match_no)
           SELECT $1::uuid, $2::uuid, side, record_id, cur, amount, ref, doc_date, res, no FROM paired
           UNION ALL
           SELECT $1::uuid, $2::uuid, side, record_id, cur, amount, ref, doc_date, res, no FROM left_over
           ON CONFLICT (run_id, record_id) DO NOTHING"#,
        ws,
        run.id,
        read_a,
        read_b,
        run.period_end,
        run.window_days,
        docs_only,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Open one case per `unmatched` / `currency_differs` / `unverifiable` line (open once per
/// subject + reason), on the entity whose books hold the line, citing that entity's read run.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, run: &RunRow) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf09_ic_recon', $3, own.e,
                  'ic:' || own.e || ':' || own.o || ':' || x.ext_id,
                  'ic_' || CASE l.result WHEN 'unmatched' THEN 'unmatched'
                                         WHEN 'currency_differs' THEN 'currency_differs'
                                         ELSE 'unverifiable' END,
                  x.read_run_id,
                  jsonb_build_object('record_ids', jsonb_build_array(x.id),
                      'summary', concat_ws(' ', x.currency_ref, l.amount::text, l.ref, l.doc_date::text),
                      'period_end', $4::date)
           FROM ic_recon_lines l
           JOIN ext_records x ON x.workspace_id = l.workspace_id AND x.id = l.record_id
           CROSS JOIN LATERAL (SELECT CASE l.side WHEN 'a' THEN $5::uuid ELSE $6::uuid END AS e,
                                      CASE l.side WHEN 'a' THEN $6::uuid ELSE $5::uuid END AS o) own
           WHERE l.workspace_id = $1 AND l.run_id = $2
             AND l.result IN ('unmatched', 'currency_differs', 'unverifiable')
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        run.id,
        run.group_run_id,
        run.period_end,
        run.entity_id,
        run.counterparty_entity_id,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for this entity pair's open cases the run no longer shows.
/// Call only after a fully succeeded run (a missing side proves nothing).
pub async fn resolve_gone(
    tx: &mut PgConnection,
    ws: Uuid,
    run: &RunRow,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH cur AS (
               SELECT 'ic:' || CASE l.side WHEN 'a' THEN $2::uuid ELSE $3::uuid END || ':'
                          || CASE l.side WHEN 'a' THEN $3::uuid ELSE $2::uuid END || ':' || x.ext_id AS subject,
                      'ic_' || l.result AS reason
               FROM ic_recon_lines l
               JOIN ext_records x ON x.workspace_id = l.workspace_id AND x.id = l.record_id
               WHERE l.workspace_id = $1 AND l.run_id = $4
                 AND l.result IN ('unmatched', 'currency_differs', 'unverifiable')),
           gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf09_ic_recon'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND (rc.subject_ref LIKE 'ic:' || $2::text || ':' || $3::text || ':%'
                      OR rc.subject_ref LIKE 'ic:' || $3::text || ':' || $2::text || ':%')
                 AND NOT EXISTS (SELECT 1 FROM cur WHERE cur.subject = rc.subject_ref
                                 AND cur.reason = rc.reason)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM gone"#,
        ws,
        run.entity_id,
        run.counterparty_entity_id,
        run.id,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Net per currency, side a vs side b, over lines dated on or before the period end (SQL SUM).
#[derive(Debug)]
pub struct NetRow {
    pub currency_ref: String,
    pub side_a: String,
    pub side_b: String,
    pub difference: String,
}

/// Net per currency at read time.
pub async fn net(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<Vec<NetRow>, sqlx::Error> {
    sqlx::query_as!(
        NetRow,
        r#"SELECT l.currency_ref,
                  coalesce(sum(l.amount) FILTER (WHERE l.side = 'a'), 0)::text AS "side_a!",
                  coalesce(sum(l.amount) FILTER (WHERE l.side = 'b'), 0)::text AS "side_b!",
                  coalesce(sum(l.amount), 0)::text AS "difference!"
           FROM ic_recon_lines l
           JOIN ic_recon_runs r ON r.workspace_id = l.workspace_id AND r.id = l.run_id
           WHERE l.workspace_id = $1 AND l.run_id = $2 AND l.doc_date <= r.period_end
           GROUP BY l.currency_ref ORDER BY l.currency_ref"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await
}

/// `(result, count)` of a run.
pub async fn counts(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT result, count(*) AS "n!" FROM ic_recon_lines
           WHERE workspace_id = $1 AND run_id = $2 GROUP BY result"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.result, r.n)).collect())
}

/// One line as shown.
#[derive(Debug)]
pub struct LineRow {
    pub side: String,
    pub record_id: Uuid,
    pub ext_id: String,
    pub label: Option<String>,
    pub doc_date: Option<NaiveDate>,
    pub currency_ref: String,
    pub amount: String,
    pub r#ref: Option<String>,
    pub result: String,
    pub match_no: Option<i32>,
    pub case_id: Option<Uuid>,
}

/// Lines of a run (optionally one result), unmatched first; with the open case of each.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: &RunRow,
    result: Option<&str>,
) -> Result<Vec<LineRow>, sqlx::Error> {
    sqlx::query_as!(
        LineRow,
        r#"SELECT l.side, l.record_id, x.ext_id,
                  coalesce(x.raw->>'label', x.raw->>'move_name', x.parent_ext_id) AS label,
                  l.doc_date, l.currency_ref, l.amount::text AS "amount!", l.ref AS "ref", l.result, l.match_no,
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = l.workspace_id AND rc.workflow_key = 'wf09_ic_recon'
                     AND rc.subject_ref = 'ic:' || CASE l.side WHEN 'a' THEN $3::uuid ELSE $4::uuid END
                         || ':' || CASE l.side WHEN 'a' THEN $4::uuid ELSE $3::uuid END || ':' || x.ext_id
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM ic_recon_lines l
           JOIN ext_records x ON x.workspace_id = l.workspace_id AND x.id = l.record_id
           WHERE l.workspace_id = $1 AND l.run_id = $2 AND ($5::text IS NULL OR l.result = $5)
           ORDER BY CASE WHEN l.result IN ('matched', 'timing') THEN 1 ELSE 0 END, l.match_no,
                    l.doc_date, l.side, x.ext_id
           LIMIT 1000"#,
        ws,
        run.id,
        run.entity_id,
        run.counterparty_entity_id,
        result,
    )
    .fetch_all(db)
    .await
}

/// Runs of `ws`, newest first, with the total.
#[derive(Debug)]
pub struct SummaryRow {
    pub group_run_id: Uuid,
    pub status: String,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub period_end: NaiveDate,
    pub created_at: chrono::DateTime<chrono::Utc>,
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
        r#"SELECT r.group_run_id, g.status, r.entity_id, r.counterparty_entity_id, r.period_end,
                  g.created_at, count(*) OVER () AS "total!"
           FROM ic_recon_runs r
           JOIN group_runs g ON g.workspace_id = r.workspace_id AND g.id = r.group_run_id
           WHERE r.workspace_id = $1
           ORDER BY g.created_at DESC, r.id DESC
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}
