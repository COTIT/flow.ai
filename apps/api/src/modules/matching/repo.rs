//! WF-02 HTTP SQL: latest run per PO, its lines and sources, review cases, tolerances. Every query
//! filters `workspace_id`; one indexed query per lookup.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::Tolerance;

/// One PO's latest run, with the counted list total.
#[derive(Debug)]
pub struct SummaryRow {
    pub po_ref: String,
    pub pair_id: Uuid,
    pub po_name: Option<String>,
    pub currency_ref: String,
    pub worst_result: String,
    pub open_cases: i64,
    pub as_of: DateTime<Utc>,
    pub run_id: Uuid,
    pub read_run_id: Option<Uuid>,
    pub total: i64,
}

/// Latest run per PO (or the one PO `po_ref`), newest first. A failed run shows `unverifiable`.
#[allow(clippy::too_many_arguments)]
pub async fn summaries(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    po_ref: Option<&str>,
    pair: Option<Uuid>,
    result: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<SummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        SummaryRow,
        r#"WITH latest AS (
               SELECT DISTINCT ON (mr.pair_id, mr.po_ref) mr.id, mr.pair_id, mr.po_ref, mr.status,
                      mr.read_run_id, mr.created_at
               FROM match_runs mr
               WHERE mr.workspace_id = $1 AND ($2::text IS NULL OR mr.po_ref = $2)
                 AND ($3::uuid IS NULL OR mr.pair_id = $3) AND mr.status <> 'running'
               ORDER BY mr.pair_id, mr.po_ref, mr.created_at DESC),
           s AS (
               SELECT l.*,
                      CASE WHEN l.status = 'failed' THEN 'unverifiable' ELSE coalesce((
                          SELECT ml.result FROM match_lines ml
                          WHERE ml.workspace_id = $1 AND ml.run_id = l.id
                          ORDER BY array_position(ARRAY['unverifiable','mismatch','awaiting_receipt',
                              'awaiting_bill','within_tolerance','matched'], ml.result) LIMIT 1),
                          'matched') END AS worst,
                      coalesce(po.raw->>'name', po.raw->>'purchaseorder_number') AS po_name,
                      coalesce(po.currency_ref, '') AS cur,
                      coalesce(rr.finished_at, rr.started_at, l.created_at) AS as_of
               FROM latest l
               LEFT JOIN ext_read_runs rr ON rr.workspace_id = $1 AND rr.id = l.read_run_id
               LEFT JOIN ext_records po ON po.workspace_id = $1 AND po.read_run_id = l.read_run_id
                    AND po.kind = 'purchase_order')
           SELECT s.po_ref AS "po_ref!", s.pair_id AS "pair_id!", s.po_name, s.cur AS "currency_ref!",
                  s.worst AS "worst_result!",
                  (SELECT count(*) FROM review_cases rc
                   WHERE rc.workspace_id = $1 AND rc.pair_id = s.pair_id AND rc.workflow_key = 'wf02_match'
                     AND rc.status IN ('open', 'awaiting_correction')
                     AND rc.subject_ref IN (SELECT ml.po_line_ref FROM match_lines ml
                                            WHERE ml.workspace_id = $1 AND ml.run_id = s.id)) AS "open_cases!",
                  s.as_of AS "as_of!", s.id AS "run_id!", s.read_run_id,
                  count(*) OVER () AS "total!"
           FROM s
           WHERE $4::text IS NULL OR s.worst = $4
           ORDER BY s.created_at DESC, s.po_ref
           LIMIT $5 OFFSET $6"#,
        ws,
        po_ref,
        pair,
        result,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// One line of a run with its labels.
#[derive(Debug)]
pub struct LineRow {
    pub po_line_ref: String,
    pub product_label: Option<String>,
    pub uom_label: Option<String>,
    pub control: String,
    pub ordered_qty: String,
    pub received_qty: String,
    pub billed_qty: String,
    pub ordered_amount: Option<String>,
    pub billed_amount: Option<String>,
    pub draft_billed: bool,
    pub result: String,
    pub reasons: Vec<String>,
    /// `[{"record_id","kind","ext_id","label"}]`
    pub sources: Value,
}

/// Lines of run `run`, labels and cited records from the snapshot.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<LineRow>, sqlx::Error> {
    sqlx::query_as!(
        LineRow,
        r#"SELECT ml.po_line_ref, coalesce(pl.raw->'product_id'->>1, pl.raw->>'name') AS product_label,
                  coalesce(pl.raw->'product_uom_id'->>1, pl.raw->>'unit') AS uom_label, ml.control,
                  ml.ordered_qty::text AS "ordered_qty!", ml.received_qty::text AS "received_qty!",
                  ml.billed_qty::text AS "billed_qty!", ml.ordered_amount::text AS ordered_amount,
                  ml.billed_amount::text AS billed_amount, ml.draft_billed, ml.result, ml.reasons,
                  coalesce((SELECT jsonb_agg(jsonb_build_object('record_id', e.id, 'kind', e.kind,
                                'ext_id', e.ext_id, 'label', coalesce(e.raw->>'name', e.raw->'product_id'->>1,
                                    initcap(replace(e.kind, '_', ' ')) || ' ' || e.ext_id))
                                ORDER BY e.kind, e.ext_id)
                            FROM ext_records e WHERE e.workspace_id = $1 AND e.id = ANY (ml.record_ids)),
                           '[]') AS "sources!"
           FROM match_lines ml
           JOIN match_runs mr ON mr.workspace_id = ml.workspace_id AND mr.id = ml.run_id
           LEFT JOIN ext_records pl ON pl.workspace_id = $1 AND pl.read_run_id = mr.read_run_id
                AND pl.kind = 'purchase_order_line'
                AND ml.po_line_ref LIKE '%.line:' || pl.ext_id
           WHERE ml.workspace_id = $1 AND ml.run_id = $2
           ORDER BY ml.po_line_ref"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await
}

/// Odoo's own payment state(s) of the run's non-cancelled bills, as read (R2-O3).
pub async fn payment_state(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    read_run: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT string_agg(DISTINCT raw->>'payment_state', ', ') FROM ext_records
         WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'bill'
           AND state IS DISTINCT FROM 'cancel'",
        ws,
        read_run,
    )
    .fetch_one(db)
    .await
}

/// A review case row with its list total.
#[derive(Debug)]
pub struct CaseRow {
    pub id: Uuid,
    pub workflow_key: String,
    pub pair_id: Option<Uuid>,
    pub group_run_id: Option<Uuid>,
    pub entity_id: Option<Uuid>,
    pub subject_ref: String,
    pub reason: String,
    pub status: String,
    pub read_run_id: Uuid,
    pub as_of: DateTime<Utc>,
    pub evidence: Value,
    /// `[{"decision","actor_kind","user_id","name","reason","created_at"}]`
    pub decisions: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// What the case is about in words (PO name · product, or place · item); None when unknown.
    pub title: Option<String>,
    pub total: i64,
}

/// Cases newest first (or the one case `id`); cases of the `hidden` workflow keys never show.
/// WF-18 bank-change evidence carries the call-backs.
#[allow(clippy::too_many_arguments)]
pub async fn cases(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    key: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
    hidden: &[&str],
) -> Result<Vec<CaseRow>, sqlx::Error> {
    sqlx::query_as!(
        CaseRow,
        r#"SELECT rc.id, rc.workflow_key, rc.pair_id, rc.group_run_id, rc.entity_id, rc.subject_ref, rc.reason, rc.status,
                  rc.read_run_id, coalesce(rr.finished_at, rr.started_at) AS "as_of!",
                  CASE WHEN rc.workflow_key = 'wf18_bank_change' THEN rc.evidence || jsonb_build_object(
                      'callbacks', coalesce((SELECT jsonb_agg(jsonb_build_object(
                                     'recorded_by', jsonb_build_object('user_id', cb.recorded_by,
                                         'name', nullif(trim(concat_ws(' ', cu.first_name, cu.last_name)), '')),
                                     'called_at', cb.called_at, 'contact_name', cb.contact_name,
                                     'outcome', cb.outcome) ORDER BY cb.created_at)
                                 FROM bank_change_callbacks cb JOIN users cu ON cu.id = cb.recorded_by
                                 WHERE cb.workspace_id = rc.workspace_id AND cb.case_id = rc.id), '[]'))
                       ELSE rc.evidence END AS "evidence!",
                  coalesce((SELECT jsonb_agg(jsonb_build_object('decision', d.decision,
                                'actor_kind', d.actor_kind, 'user_id', d.actor_user_id,
                                'name', nullif(trim(concat_ws(' ', u.first_name, u.last_name)), ''),
                                'reason', d.reason, 'created_at', d.created_at) ORDER BY d.created_at)
                            FROM review_case_decisions d LEFT JOIN users u ON u.id = d.actor_user_id
                            WHERE d.workspace_id = $1 AND d.case_id = rc.id), '[]') AS "decisions!",
                  rc.created_at, rc.updated_at, t.title, count(*) OVER () AS "total!"
           FROM review_cases rc
           JOIN ext_read_runs rr ON rr.workspace_id = rc.workspace_id AND rr.id = rc.read_run_id
           -- names from the snapshot the case cites (WF-02, WF-09) or the pair's own setup (WF-04)
           LEFT JOIN LATERAL (
               SELECT CASE rc.workflow_key
                   WHEN 'wf02_match' THEN (
                       SELECT nullif(concat_ws(' · ', po.raw->>'name', pl.raw->'product_id'->>1), '')
                       FROM ext_records po
                       LEFT JOIN ext_records pl ON pl.workspace_id = po.workspace_id
                            AND pl.read_run_id = po.read_run_id AND pl.kind = 'purchase_order_line'
                            AND rc.subject_ref LIKE '%:purchase.order.line:' || pl.ext_id
                       WHERE po.workspace_id = rc.workspace_id AND po.read_run_id = rc.read_run_id
                         AND po.kind = 'purchase_order'
                       LIMIT 1)
                   WHEN 'wf04_stock' THEN (
                       SELECT concat_ws(' · ', sc.label,
                                        coalesce(m.source_label, 'Odoo product ' || m.source_id))
                       FROM stock_location_scopes sc
                       JOIN integration_mappings m ON m.workspace_id = sc.workspace_id
                            AND m.id = split_part(rc.subject_ref, ':', 3)::uuid
                       WHERE sc.workspace_id = rc.workspace_id
                         AND sc.id = split_part(rc.subject_ref, ':', 2)::uuid)
                   WHEN 'wf09_ic_recon' THEN (
                       SELECT concat_ws(' · ', e.legal_name,
                                        coalesce(x.raw->>'label', x.raw->>'ref', x.ext_id))
                       FROM group_entities e
                       LEFT JOIN ext_records x ON x.workspace_id = rc.workspace_id
                            AND x.read_run_id = rc.read_run_id
                            AND x.ext_id = split_part(rc.subject_ref, ':', 4)
                       WHERE e.workspace_id = rc.workspace_id AND e.id = rc.entity_id
                       LIMIT 1)
                   WHEN 'wf10_in_transit' THEN (
                       SELECT concat_ws(' · ', e.legal_name, rc.evidence->>'shipment')
                       FROM group_entities e
                       WHERE e.workspace_id = rc.workspace_id
                         AND e.id::text = split_part(rc.subject_ref, ':', 2))
                   WHEN 'wf14_vendor_dedupe' THEN (
                       SELECT concat_ws(' · ', p.label, split_part(rc.subject_ref, ':', 3))
                       FROM group_parties p
                       WHERE p.workspace_id = rc.workspace_id
                         AND p.id::text = split_part(rc.subject_ref, ':', 2))
                   WHEN 'wf18_bank_change' THEN (
                       SELECT concat_ws(' · ', rc.evidence->>'vendor_label', e.legal_name)
                       FROM group_entities e
                       WHERE e.workspace_id = rc.workspace_id AND e.id = rc.entity_id)
                   WHEN 'wf19_access_review' THEN rc.evidence->>'summary'
                   WHEN 'wf20_group_ar' THEN rc.evidence->>'summary'
                   WHEN 'wf21_fx_rates' THEN rc.evidence->>'summary'
               END AS title) t ON true
           WHERE rc.workspace_id = $1 AND ($2::uuid IS NULL OR rc.id = $2)
             AND ($3::text IS NULL OR rc.workflow_key = $3) AND ($4::text IS NULL OR rc.status = $4)
             AND rc.workflow_key <> ALL ($7::text[])
           ORDER BY rc.updated_at DESC, rc.id
           LIMIT $5 OFFSET $6"#,
        ws,
        id,
        key,
        status,
        limit,
        offset,
        hidden as &[&str],
    )
    .fetch_all(db)
    .await
}

/// What decide needs to check a case against its source.
#[derive(Debug)]
pub struct CaseSource {
    pub workflow_key: String,
    pub status: String,
    pub read_run_id: Uuid,
    pub connection_id: Uuid,
    pub po_ext_id: Option<String>,
    pub po_modified_at: Option<DateTime<Utc>>,
}

/// The case, its pair's (or entity's) connection and the PO record of the read run the person saw.
pub async fn case_source(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    seen: Uuid,
) -> Result<Option<CaseSource>, sqlx::Error> {
    sqlx::query_as!(
        CaseSource,
        r#"SELECT rc.workflow_key, rc.status, rc.read_run_id,
                  coalesce(p.source_connection_id, ge.connection_id) AS "connection_id!",
                  po.ext_id AS "po_ext_id?", po.source_modified_at AS "po_modified_at?"
           FROM review_cases rc
           -- wave 1 rests on a pair, wave 2 on the acting entity (one anchor, §16.6)
           LEFT JOIN integration_pairs p ON p.workspace_id = rc.workspace_id AND p.id = rc.pair_id
           LEFT JOIN group_entities ge ON ge.workspace_id = rc.workspace_id AND ge.id = rc.entity_id
           LEFT JOIN ext_records po ON po.workspace_id = rc.workspace_id AND po.read_run_id = $3
                AND po.kind = 'purchase_order'
           WHERE rc.workspace_id = $1 AND rc.id = $2"#,
        ws,
        id,
        seen,
    )
    .fetch_optional(db)
    .await
}

/// CAS: move an `open` case seen at `read_run` and log the person's decision. False = it moved.
pub async fn decide(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
    decision: &str,
    reason: &str,
    seen: Uuid,
) -> Result<bool, sqlx::Error> {
    let to = if decision == "accept" {
        "accepted"
    } else {
        "awaiting_correction"
    };
    let moved = sqlx::query!(
        "UPDATE review_cases SET status = $3, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'open' AND read_run_id = $4",
        ws,
        id,
        to,
        seen,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if moved == 0 {
        return Ok(false);
    }
    sqlx::query!(
        "INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind, actor_user_id,
             reason, snapshot_seen) VALUES ($1, $2, $3, 'user', $4, $5, $6)",
        ws,
        id,
        decision,
        user,
        reason,
        seen,
    )
    .execute(&mut *tx)
    .await?;
    Ok(true)
}

/// The pair's Odoo connection when `pair` is a WF-02 pair of `ws`.
pub async fn pair_connection(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT source_connection_id FROM integration_pairs
         WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf02_match'",
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// Tolerances of a pair, by currency.
pub async fn tolerances(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Vec<Tolerance>, sqlx::Error> {
    sqlx::query_as!(
        Tolerance,
        r#"SELECT currency_ref, qty_pct::text AS "qty_pct!", qty_abs::text AS "qty_abs!",
                  amount_pct::text AS "amount_pct!", amount_abs_minor
           FROM match_tolerances WHERE workspace_id = $1 AND pair_id = $2 ORDER BY currency_ref"#,
        ws,
        pair,
    )
    .fetch_all(db)
    .await
}

/// Full replace of a pair's tolerances; numbers are cast to `numeric` in SQL.
pub async fn replace_tolerances(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    list: &[Tolerance],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM match_tolerances WHERE workspace_id = $1 AND pair_id = $2",
        ws,
        pair
    )
    .execute(&mut *tx)
    .await?;
    let col = |f: fn(&Tolerance) -> String| list.iter().map(f).collect::<Vec<_>>();
    let minors: Vec<i64> = list.iter().map(|t| t.amount_abs_minor).collect();
    sqlx::query!(
        "INSERT INTO match_tolerances (workspace_id, pair_id, currency_ref, qty_pct, qty_abs, amount_pct,
             amount_abs_minor)
         SELECT $1, $2, u.c, u.qp::numeric, u.qa::numeric, u.ap::numeric, u.am
         FROM unnest($3::text[], $4::text[], $5::text[], $6::text[], $7::bigint[]) AS u (c, qp, qa, ap, am)",
        ws,
        pair,
        &col(|t| t.currency_ref.clone()),
        &col(|t| t.qty_pct.clone()),
        &col(|t| t.qty_abs.clone()),
        &col(|t| t.amount_pct.clone()),
        &minors,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
