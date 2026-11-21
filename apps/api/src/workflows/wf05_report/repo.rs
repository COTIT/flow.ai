//! WF-05 SQL: run state, workspace-time-zone bounds, the one-statement join and the close.
//! Every query filters `workspace_id`. No money arithmetic happens in Rust.

use chrono::NaiveDate;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

/// What a job needs of its run, with the pair's two connections.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub template_key: String,
    pub tz: String,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub pair_id: Uuid,
    pub source_connection_id: Uuid,
    pub target_connection_id: Uuid,
}

/// Claim a queued (or retried running) run; None when it is already finished.
pub async fn start(db: &PgPool, ws: Uuid, run: Uuid) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        "UPDATE report_runs r SET status = 'running', updated_at = now()
         FROM integration_pairs p
         WHERE r.workspace_id = $1 AND r.id = $2 AND r.status IN ('queued', 'running')
           AND p.workspace_id = r.workspace_id AND p.id = r.pair_id
         RETURNING r.id, r.template_key, r.tz, r.date_from, r.date_to, r.pair_id,
                   p.source_connection_id, p.target_connection_id",
        ws,
        run,
    )
    .fetch_optional(db)
    .await
}

/// Attach the read runs (so a failure points at the read that failed).
pub async fn attach(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    odoo: Option<Uuid>,
    netsuite: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE report_runs SET odoo_read_run_id = coalesce($3, odoo_read_run_id),
             netsuite_read_run_id = coalesce($4, netsuite_read_run_id), updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        run,
        odoo,
        netsuite,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Workspace-local midnights of `from` and the day after `to`, as Odoo's naive-UTC text
/// (R2-O7: domains compare raw UTC).
pub async fn utc_bounds(
    db: &PgPool,
    tz: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<(String, String), sqlx::Error> {
    let r = sqlx::query!(
        r#"SELECT to_char(($2::date)::timestamp AT TIME ZONE $1 AT TIME ZONE 'UTC',
                          'YYYY-MM-DD HH24:MI:SS') AS "from!",
                  to_char(($3::date + 1)::timestamp AT TIME ZONE $1 AT TIME ZONE 'UTC',
                          'YYYY-MM-DD HH24:MI:SS') AS "to!""#,
        tz,
        from,
        to,
    )
    .fetch_one(db)
    .await?;
    Ok((r.from, r.to))
}

/// The pair's `so_external_id_template` (D-51), if declared.
pub async fn so_template(db: &PgPool, ws: Uuid, pair: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT template FROM report_join_rules
         WHERE workspace_id = $1 AND pair_id = $2 AND rule_key = 'so_external_id_template'",
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// `kind` records of a read run, by `ext_id`, as `(ext_id, parent_ext_id)`.
pub async fn ids(
    db: &PgPool,
    ws: Uuid,
    read_run: Uuid,
    kind: &str,
) -> Result<Vec<(String, Option<String>)>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT ext_id, parent_ext_id FROM ext_records
         WHERE workspace_id = $1 AND read_run_id = $2 AND kind = $3 ORDER BY ext_id",
        ws,
        read_run,
        kind,
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.ext_id, r.parent_ext_id))
    .collect())
}

/// Earliest sales-order `tranDate` of a NetSuite read, in the `q=` date form `m/d/yyyy`.
pub async fn earliest_so_date(
    db: &PgPool,
    ws: Uuid,
    read_run: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT to_char(min(doc_date), 'FMMM/FMDD/YYYY') FROM ext_records
         WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'sales_order'",
        ws,
        read_run,
    )
    .fetch_one(db)
    .await
}

/// NetSuite PO ids WF-01 linked to the Odoo orders of `odoo_run` (state `linked` only).
pub async fn linked_targets(
    db: &PgPool,
    ws: Uuid,
    odoo_run: Uuid,
    source: Uuid,
    target: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT DISTINCT l.target_id AS "target_id!" FROM external_links l
           JOIN ext_records r ON r.workspace_id = l.workspace_id AND r.ext_id = l.source_id
           WHERE l.workspace_id = $1 AND r.read_run_id = $2 AND r.kind = 'purchase_order'
             AND l.source_model = 'purchase.order' AND l.state = 'linked'
             AND l.source_connection_id = $3 AND l.target_connection_id = $4
           ORDER BY 1"#,
        ws,
        odoo_run,
        source,
        target,
    )
    .fetch_all(db)
    .await
}

/// `fulfilled_without_invoice` rows (§11.9, §11.17 B1.2-A): delivery → its Odoo SO → NetSuite
/// SOs whose externalId is the template of the sale id → invoices created from that SO.
/// 0 NetSuite SOs, or 1 without invoice → unmatched; >1 → ambiguous (the SOs, none picked);
/// 1 with invoices → matched (the invoices). Amount = Odoo `amount_untaxed` (operational, D-52),
/// on the first delivery of each sale order only, so backorders don't count it twice.
/// Deliveries without a sale order (returns, internal) are not sales and are left out.
pub async fn join_fulfilled(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    odoo: Uuid,
    netsuite: Uuid,
    template: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH d AS (SELECT id, parent_ext_id,
                           row_number() OVER (PARTITION BY parent_ext_id ORDER BY id) AS nth
                    FROM ext_records
                    WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'delivery'
                      AND parent_ext_id IS NOT NULL),
              so AS (SELECT ext_id, currency_ref, amount FROM ext_records
                     WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'sales_order'),
              nso AS (SELECT id, ext_id, raw->>'externalId' AS eid FROM ext_records
                      WHERE workspace_id = $1 AND read_run_id = $4 AND kind = 'sales_order'),
              inv AS (SELECT id, parent_ext_id FROM ext_records
                      WHERE workspace_id = $1 AND read_run_id = $4 AND kind = 'invoice'),
              c AS (SELECT d.id AS left_id, so.currency_ref,
                           CASE WHEN d.nth = 1 THEN so.amount END AS amount,
                           coalesce((SELECT array_agg(nso.id ORDER BY nso.id) FROM nso
                                     WHERE nso.eid = replace($5, '{source_id}', d.parent_ext_id)),
                                    '{}') AS sos,
                           coalesce((SELECT array_agg(inv.id ORDER BY inv.id)
                                     FROM nso JOIN inv ON inv.parent_ext_id = nso.ext_id
                                     WHERE nso.eid = replace($5, '{source_id}', d.parent_ext_id)),
                                    '{}') AS invs
                    FROM d LEFT JOIN so ON so.ext_id = d.parent_ext_id)
         INSERT INTO report_rows (workspace_id, run_id, left_record_id, right_record_ids,
                                  match_state, currency_ref, amount)
         SELECT $1, $2, left_id,
                CASE WHEN cardinality(sos) > 1 THEN sos
                     WHEN cardinality(sos) = 1 THEN invs ELSE '{}' END,
                CASE WHEN cardinality(sos) > 1 THEN 'ambiguous'
                     WHEN cardinality(sos) = 1 AND cardinality(invs) > 0 THEN 'matched'
                     ELSE 'unmatched' END,
                currency_ref, amount
         FROM c ORDER BY left_id",
        ws,
        run,
        odoo,
        netsuite,
        template,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// `rfq_vs_po` rows: Odoo RFQ → NetSuite POs WF-01 linked to it. None → unmatched; one →
/// matched; more → ambiguous. Amount = Odoo `amount_untaxed`.
pub async fn join_rfq(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    odoo: Uuid,
    netsuite: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH c AS (
           SELECT o.id AS left_id, o.currency_ref, o.amount,
                  coalesce((SELECT array_agg(n.id ORDER BY n.id) FROM ext_records n
                            JOIN external_links l ON l.workspace_id = n.workspace_id
                                 AND l.target_id = n.ext_id
                            JOIN ext_read_runs rr ON rr.workspace_id = $1 AND rr.id = $4
                            WHERE n.workspace_id = $1 AND n.read_run_id = $4
                              AND n.kind = 'purchase_order' AND l.source_id = o.ext_id
                              AND l.source_model = 'purchase.order' AND l.state = 'linked'
                              AND l.target_connection_id = rr.connection_id),
                           '{}') AS pos
           FROM ext_records o
           WHERE o.workspace_id = $1 AND o.read_run_id = $3 AND o.kind = 'purchase_order')
         INSERT INTO report_rows (workspace_id, run_id, left_record_id, right_record_ids,
                                  match_state, currency_ref, amount)
         SELECT $1, $2, left_id, pos,
                CASE cardinality(pos) WHEN 0 THEN 'unmatched' WHEN 1 THEN 'matched'
                     ELSE 'ambiguous' END,
                currency_ref, amount
         FROM c ORDER BY left_id",
        ws,
        run,
        odoo,
        netsuite,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Close a run that read everything: `partial` when a read stopped early, `as_of` = oldest
/// `fetched_at` of the two reads (a read with no records counts from its start).
pub async fn close(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE report_runs r SET
             status = CASE WHEN EXISTS (SELECT 1 FROM ext_read_runs x WHERE x.workspace_id = $1
                                          AND x.id IN (r.odoo_read_run_id, r.netsuite_read_run_id)
                                          AND x.status = 'partial')
                           THEN 'partial' ELSE 'succeeded' END,
             as_of = (SELECT min(coalesce((SELECT min(e.fetched_at) FROM ext_records e
                                           WHERE e.workspace_id = $1 AND e.read_run_id = x.id),
                                          x.started_at))
                      FROM ext_read_runs x WHERE x.workspace_id = $1
                        AND x.id IN (r.odoo_read_run_id, r.netsuite_read_run_id)),
             updated_at = now()
         WHERE r.workspace_id = $1 AND r.id = $2",
        ws,
        run,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Mark a run failed (its failed read run carries the class).
pub async fn fail(db: &PgPool, ws: Uuid, run: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE report_runs SET status = 'failed', updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        run,
    )
    .execute(db)
    .await?;
    Ok(())
}
