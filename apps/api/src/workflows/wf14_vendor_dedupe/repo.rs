//! WF-14 SQL: masked bank snapshots, duplicate bill candidates (`GROUP BY … HAVING count(DISTINCT
//! entity) > 1` over non-cancelled bills of confirmed vendor links), cases, and the run view.
//! Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// One running source to read.
#[derive(Debug)]
pub struct Pending {
    pub entity_id: Uuid,
    pub connection_id: Uuid,
    pub scope_ref: String,
}

/// Running sources of a group run.
pub async fn pending(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<Pending>, sqlx::Error> {
    sqlx::query_as!(
        Pending,
        "SELECT s.entity_id, e.connection_id, e.scope_ref
         FROM group_run_sources s
         JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
         WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status = 'running'
         ORDER BY e.legal_name, e.id",
        ws,
        gr,
    )
    .fetch_all(db)
    .await
}

/// Each entity of the workspace with why it is skipped (`None` = read it).
pub async fn entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
) -> Result<Vec<(Uuid, Option<String>)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT e.id,
                  CASE WHEN e.status <> 'active' THEN 'entity_paused'
                       WHEN c.status <> 'active' THEN 'connection_inactive'
                       WHEN c.provider = 'office' THEN 'not_supported' END AS reason
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           WHERE e.workspace_id = $1 ORDER BY e.legal_name, e.id"#,
        ws,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.reason)).collect())
}

/// Store masked bank rows of one read: `(partner_ext_id, bank_ext_id, last4, number_hash)`.
pub async fn insert_banks(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
    read_run: Uuid,
    rows: &[(String, String, String, String)],
) -> Result<u64, sqlx::Error> {
    let (p, b, l, h): (Vec<_>, Vec<_>, Vec<_>, Vec<_>) = rows.iter().cloned().fold(
        Default::default(),
        |(mut p, mut b, mut l, mut h), (pp, bb, ll, hh)| {
            p.push(pp);
            b.push(bb);
            l.push(ll);
            h.push(hh);
            (p, b, l, h)
        },
    );
    Ok(sqlx::query!(
        "INSERT INTO vendor_bank_snapshots (workspace_id, entity_id, partner_ext_id, bank_ext_id,
             read_run_id, last4, number_hash, fetched_at)
         SELECT $1, $2, x.p, x.b, $3, x.l, x.h, now()
         FROM unnest($4::text[], $5::text[], $6::text[], $7::text[]) AS x(p, b, l, h)
         ON CONFLICT (read_run_id, bank_ext_id) DO NOTHING",
        ws,
        entity,
        read_run,
        &p,
        &b,
        &l,
        &h,
    )
    .execute(db)
    .await?
    .rows_affected())
}

/// Duplicate bill candidates of a group run: same confirmed group vendor, normalised vendor
/// invoice number, currency and amount (numeric equality) in two or more entities.
pub async fn fill_candidates(
    tx: &mut PgConnection,
    ws: Uuid,
    gr: Uuid,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO dup_bill_candidates (workspace_id, group_run_id, vendor_party_id, normalized_ref,
               currency_ref, amount, record_ids, entity_count)
           SELECT $1, $2, l.party_id, b.k, b.currency_ref, b.amount, array_agg(b.id ORDER BY b.id),
                  count(DISTINCT b.entity_id)::smallint
           FROM (SELECT x.id, s.entity_id, x.currency_ref, x.amount, x.parent_ext_id,
                        left(regexp_replace(upper(coalesce(x.raw->>'ref', '')), '[[:space:].-]', '', 'g'), 100) AS k
                 FROM group_run_sources s
                 JOIN ext_records x ON x.workspace_id = s.workspace_id AND x.read_run_id = s.read_run_id
                      AND x.kind = 'bill'
                 WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.read_run_id IS NOT NULL
                   AND x.currency_ref IS NOT NULL AND x.amount IS NOT NULL
                   AND lower(coalesce(x.state, '')) NOT IN ('cancel', 'cancelled', 'void', 'rejected')) b
           JOIN group_party_links l ON l.workspace_id = $1 AND l.kind = 'vendor' AND l.status = 'confirmed'
                AND l.entity_id = b.entity_id AND l.ext_id = b.parent_ext_id
           WHERE b.k <> ''
           GROUP BY l.party_id, b.k, b.currency_ref, b.amount
           HAVING count(DISTINCT b.entity_id) > 1
           ON CONFLICT DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One `duplicate_bill` case per candidate (open once per subject), on the entity holding the
/// latest bill (the one likely to be paid second), citing that entity's read run. D-W13: a case
/// only; nothing blocks a payment.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf14_vendor_dedupe', $2, last.entity_id,
                  'dupbill:' || c.vendor_party_id || ':' || c.normalized_ref || ':' || c.currency_ref,
                  'duplicate_bill', last.read_run_id,
                  jsonb_build_object('record_ids', to_jsonb(c.record_ids),
                      'summary', concat_ws(' ', p.label, '·', c.normalized_ref, c.amount::text, c.currency_ref),
                      'entity_count', c.entity_count)
           FROM dup_bill_candidates c
           JOIN group_parties p ON p.workspace_id = c.workspace_id AND p.id = c.vendor_party_id
           CROSS JOIN LATERAL (
               SELECT s.entity_id, s.read_run_id
               FROM ext_records x
               JOIN group_run_sources s ON s.workspace_id = x.workspace_id AND s.group_run_id = $2
                    AND s.read_run_id = x.read_run_id
               WHERE x.workspace_id = $1 AND x.id = ANY (c.record_ids)
               ORDER BY x.doc_date DESC NULLS LAST, x.ext_id DESC LIMIT 1) last
           WHERE c.workspace_id = $1 AND c.group_run_id = $2
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for open WF-14 cases this run no longer shows. Call only
/// after a fully succeeded run (a missing entity proves nothing).
pub async fn resolve_gone(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf14_vendor_dedupe'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND NOT EXISTS (
                     SELECT 1 FROM dup_bill_candidates c
                     WHERE c.workspace_id = $1 AND c.group_run_id = $2
                       AND rc.subject_ref = 'dupbill:' || c.vendor_party_id || ':' || c.normalized_ref
                                            || ':' || c.currency_ref)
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

/// A WF-14 group run.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub status: String,
}

/// The run, `None` for unknown, foreign or another workflow's id.
pub async fn run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        "SELECT id, status FROM group_runs
         WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf14_vendor_dedupe'",
        ws,
        gr,
    )
    .fetch_optional(db)
    .await
}

/// Vendor links waiting for a person.
pub async fn suggested_links(db: impl PgExecutor<'_>, ws: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM group_party_links
           WHERE workspace_id = $1 AND kind = 'vendor' AND status = 'suggested'"#,
        ws,
    )
    .fetch_one(db)
    .await
}

/// One bill inside a candidate.
#[derive(Debug, Deserialize)]
pub struct BillRow {
    pub entity_id: Uuid,
    pub record_id: Uuid,
    pub ext_id: String,
    pub label: Option<String>,
    pub state: Option<String>,
}

/// One candidate as shown.
#[derive(Debug)]
pub struct CandidateRow {
    pub vendor_party_id: Uuid,
    pub vendor_label: String,
    pub normalized_ref: String,
    pub currency_ref: String,
    pub amount: String,
    pub bills: Value,
    pub case_id: Option<Uuid>,
}

/// Candidates of a run with their bills and the latest case of each subject.
pub async fn candidates(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<CandidateRow>, sqlx::Error> {
    sqlx::query_as!(
        CandidateRow,
        r#"SELECT c.vendor_party_id, p.label AS vendor_label, c.normalized_ref, c.currency_ref,
                  c.amount::text AS "amount!",
                  coalesce((SELECT jsonb_agg(jsonb_build_object('entity_id', s.entity_id, 'record_id', x.id,
                                'ext_id', x.ext_id, 'label', coalesce(x.raw->>'label', x.ext_id),
                                'state', x.state) ORDER BY x.doc_date, x.ext_id)
                            FROM ext_records x
                            JOIN group_run_sources s ON s.workspace_id = x.workspace_id
                                 AND s.group_run_id = c.group_run_id AND s.read_run_id = x.read_run_id
                            WHERE x.workspace_id = c.workspace_id AND x.id = ANY (c.record_ids)), '[]')
                      AS "bills!",
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = c.workspace_id AND rc.workflow_key = 'wf14_vendor_dedupe'
                     AND rc.subject_ref = 'dupbill:' || c.vendor_party_id || ':' || c.normalized_ref
                                          || ':' || c.currency_ref
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM dup_bill_candidates c
           JOIN group_parties p ON p.workspace_id = c.workspace_id AND p.id = c.vendor_party_id
           WHERE c.workspace_id = $1 AND c.group_run_id = $2
           ORDER BY p.label, c.normalized_ref, c.currency_ref
           LIMIT 500"#,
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
    pub candidates: i64,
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
        r#"SELECT g.id AS group_run_id, g.status,
                  (SELECT count(*) FROM dup_bill_candidates c
                   WHERE c.workspace_id = g.workspace_id AND c.group_run_id = g.id) AS "candidates!",
                  g.created_at, count(*) OVER () AS "total!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.workflow_key = 'wf14_vendor_dedupe'
           ORDER BY g.created_at DESC, g.id DESC
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// Workspaces with at least one active entity (scheduled fan-out).
pub async fn group_workspaces(db: impl PgExecutor<'_>) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!("SELECT DISTINCT workspace_id FROM group_entities WHERE status = 'active'")
        .fetch_all(db)
        .await
}
