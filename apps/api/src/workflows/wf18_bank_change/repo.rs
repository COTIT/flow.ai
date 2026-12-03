//! WF-18 SQL: change detection over Y7 `vendor_bank_snapshots` (hash only, never a number), cases,
//! call-backs. Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// Each entity of the workspace with why it is skipped (`None` = read it). Bank reads exist for
/// Odoo and ERPNext only (NetSuite gated W2-L9, Zoho Inventory and Office have none).
pub async fn entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
) -> Result<Vec<(Uuid, Option<String>)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT e.id,
                  CASE WHEN e.status <> 'active' THEN 'entity_paused'
                       WHEN c.status <> 'active' THEN 'connection_inactive'
                       WHEN c.provider NOT IN ('odoo', 'erpnext') THEN 'not_supported' END AS reason
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           WHERE e.workspace_id = $1 ORDER BY e.legal_name, e.id"#,
        ws,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.reason)).collect())
}

/// One `bank_details_changed` case per bank record of this run whose hash differs from its
/// previous snapshot, or a new record on a vendor seen before with a number it never held. A
/// vendor's first snapshot opens nothing. Evidence: last 4 before / after and the last 4 the
/// same group vendor holds in other entities (links not rejected).
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH n AS (
               SELECT v.* FROM group_run_sources s
               JOIN vendor_bank_snapshots v ON v.workspace_id = s.workspace_id AND v.read_run_id = s.read_run_id
               WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.read_run_id IS NOT NULL),
           ch AS (
               SELECT n.entity_id, n.partner_ext_id, n.bank_ext_id, n.read_run_id, n.last4,
                      coalesce(p.last4, pv.last4) AS before_last4
               FROM n
               LEFT JOIN LATERAL (
                   SELECT o.last4, o.number_hash FROM vendor_bank_snapshots o
                   WHERE o.workspace_id = $1 AND o.entity_id = n.entity_id
                     AND o.partner_ext_id = n.partner_ext_id AND o.bank_ext_id = n.bank_ext_id
                     AND (o.fetched_at, o.read_run_id) < (n.fetched_at, n.read_run_id)
                   ORDER BY o.fetched_at DESC, o.read_run_id DESC LIMIT 1) p ON true
               LEFT JOIN LATERAL (
                   SELECT o.last4 FROM vendor_bank_snapshots o
                   WHERE o.workspace_id = $1 AND o.entity_id = n.entity_id
                     AND o.partner_ext_id = n.partner_ext_id
                     AND (o.fetched_at, o.read_run_id) < (n.fetched_at, n.read_run_id)
                   ORDER BY o.fetched_at DESC, o.read_run_id DESC, o.bank_ext_id LIMIT 1) pv ON true
               WHERE (p.number_hash IS NOT NULL AND p.number_hash <> n.number_hash)
                  OR (p.number_hash IS NULL AND pv.last4 IS NOT NULL AND NOT EXISTS (
                         SELECT 1 FROM vendor_bank_snapshots o
                         WHERE o.workspace_id = $1 AND o.entity_id = n.entity_id
                           AND o.partner_ext_id = n.partner_ext_id AND o.number_hash = n.number_hash
                           AND (o.fetched_at, o.read_run_id) < (n.fetched_at, n.read_run_id)))),
           ev AS (
               SELECT ch.*, e.legal_name,
                      CASE c.provider WHEN 'odoo' THEN 'Odoo' WHEN 'erpnext' THEN 'ERPNext'
                           WHEN 'netsuite' THEN 'NetSuite' WHEN 'zoho_inventory' THEN 'Zoho Inventory'
                           ELSE c.provider END AS provider,
                      coalesce((SELECT x.raw->>'name' FROM ext_records x
                                WHERE x.workspace_id = $1 AND x.read_run_id = ch.read_run_id
                                  AND x.kind = 'partner' AND x.ext_id = ch.partner_ext_id LIMIT 1),
                               'vendor ' || ch.partner_ext_id) AS vendor,
                      coalesce((SELECT jsonb_agg(x.id) FROM ext_records x
                                WHERE x.workspace_id = $1 AND x.read_run_id = ch.read_run_id
                                  AND x.kind = 'partner_bank' AND x.ext_id = ch.bank_ext_id), '[]') AS records,
                      oth.others, oth.others_text
               FROM ch
               JOIN group_entities e ON e.workspace_id = $1 AND e.id = ch.entity_id
               JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
               CROSS JOIN LATERAL (
                   SELECT coalesce(jsonb_agg(jsonb_build_object('entity_id', o.entity_id, 'last4', o.last4)
                                             ORDER BY o.legal_name, o.last4), '[]') AS others,
                          string_agg(o.legal_name || ' ' || o.last4, ', ' ORDER BY o.legal_name, o.last4)
                              AS others_text
                   FROM (SELECT DISTINCT ol.entity_id, oe.legal_name, os.last4
                             FROM group_party_links ml
                             JOIN group_party_links ol ON ol.workspace_id = ml.workspace_id
                                  AND ol.party_id = ml.party_id AND ol.entity_id <> ml.entity_id
                                  AND ol.status <> 'rejected'
                             JOIN group_entities oe ON oe.workspace_id = ol.workspace_id AND oe.id = ol.entity_id
                             JOIN vendor_bank_snapshots os ON os.workspace_id = ol.workspace_id
                                  AND os.entity_id = ol.entity_id AND os.partner_ext_id = ol.ext_id
                                  AND os.read_run_id = (
                                      SELECT o2.read_run_id FROM vendor_bank_snapshots o2
                                      WHERE o2.workspace_id = ol.workspace_id AND o2.entity_id = ol.entity_id
                                        AND o2.partner_ext_id = ol.ext_id
                                      ORDER BY o2.fetched_at DESC, o2.read_run_id DESC LIMIT 1)
                             WHERE ml.workspace_id = $1 AND ml.kind = 'vendor' AND ml.status <> 'rejected'
                               AND ml.entity_id = ch.entity_id AND ml.ext_id = ch.partner_ext_id) o) oth)
           INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf18_bank_change', $2, ev.entity_id,
                  'bank:' || ev.entity_id || ':' || ev.partner_ext_id || ':' || ev.bank_ext_id,
                  'bank_details_changed', ev.read_run_id,
                  jsonb_build_object('record_ids', ev.records,
                      'summary', 'Bank details changed for ' || ev.vendor || ' in ' || ev.legal_name
                                 || ' (' || ev.provider || '): last 4 digits ' || ev.before_last4
                                 || ' → ' || ev.last4
                                 || coalesce('; other entities hold ' || ev.others_text, ''),
                      'vendor_label', ev.vendor,
                      'before_last4', ev.before_last4, 'after_last4', ev.last4, 'others', ev.others)
           FROM ev
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Status of a WF-18 case, locked for the call-back insert; `None` for any other case or id.
pub async fn lock_case(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT status FROM review_cases
         WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf18_bank_change' FOR UPDATE",
        ws,
        id,
    )
    .fetch_optional(&mut *tx)
    .await
}

/// A valid call-back.
#[derive(Debug)]
pub struct NewCallback {
    pub called_at: DateTime<Utc>,
    pub contact_name: String,
    pub outcome: String,
    pub note: Option<String>,
}

/// Record one call-back (the number always from the previous master data).
pub async fn insert_callback(
    tx: &mut PgConnection,
    ws: Uuid,
    case: Uuid,
    user: Uuid,
    c: &NewCallback,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO bank_change_callbacks (workspace_id, case_id, recorded_by, called_at,
             number_source, contact_name, outcome, note)
         VALUES ($1, $2, $3, $4, 'previous_master_data', $5, $6, $7) RETURNING id",
        ws,
        case,
        user,
        c.called_at,
        c.contact_name,
        c.outcome,
        c.note,
    )
    .fetch_one(&mut *tx)
    .await
}

/// Confirming call-backs on a case: `(by someone other than `user`, by `user`)`.
pub async fn confirmed_by(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    case: Uuid,
    user: Uuid,
) -> Result<(bool, bool), sqlx::Error> {
    let r = sqlx::query!(
        r#"SELECT coalesce(bool_or(recorded_by <> $3), false) AS "others!",
                  coalesce(bool_or(recorded_by = $3), false) AS "own!"
           FROM bank_change_callbacks
           WHERE workspace_id = $1 AND case_id = $2 AND outcome = 'confirmed'"#,
        ws,
        case,
        user,
    )
    .fetch_one(db)
    .await?;
    Ok((r.others, r.own))
}
