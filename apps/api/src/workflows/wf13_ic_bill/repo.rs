//! WF-13 SQL: pairs and their entity routes, proposals from a read run (`wf13_ic_bill_build`),
//! list, submit (approval request with amount and fingerprint in SQL). Every query filters
//! `workspace_id`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::error::AppError;

/// A `wf13_ic_bill` or `wf16_ic_order` pair.
pub struct Pair {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub source_connection_id: Uuid,
    pub active: bool,
}

/// Pair `id` of `ws` with workflow `key` (WF-13, WF-16).
pub async fn pair(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    key: &str,
) -> Result<Option<Pair>, AppError> {
    Ok(sqlx::query_as!(
        Pair,
        r#"SELECT id, workspace_id, source_connection_id, status = 'active' AS "active!"
           FROM integration_pairs WHERE workspace_id = $1 AND id = $2 AND workflow_key = $3"#,
        ws,
        id,
        key,
    )
    .fetch_optional(db)
    .await?)
}

/// `(workspace, pair)` of every active pair with workflow `key` (system fan-out).
pub async fn active_pairs(
    db: impl PgExecutor<'_>,
    key: &str,
) -> Result<Vec<(Uuid, Uuid)>, AppError> {
    Ok(sqlx::query!(
        "SELECT workspace_id, id FROM integration_pairs
         WHERE workflow_key = $1 AND status = 'active' ORDER BY id",
        key
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.workspace_id, r.id))
    .collect())
}

/// Source side entity → target side entity, both active, declared both ways (Y1).
pub struct Route {
    pub source_entity_id: Uuid,
    pub source_scope: String,
    pub target_entity_id: Uuid,
    /// The target entity as a customer in the source's books.
    pub partner: String,
}

/// Routes of `pair`: source entities on the pair's source connection, target entities on its
/// target connection.
pub async fn routes(db: impl PgExecutor<'_>, ws: Uuid, pair: Uuid) -> Result<Vec<Route>, AppError> {
    Ok(sqlx::query_as!(
        Route,
        "SELECT s.id AS source_entity_id, s.scope_ref AS source_scope,
                t.id AS target_entity_id, cs.partner_ext_id AS partner
         FROM integration_pairs p
         JOIN group_entities s ON s.workspace_id = p.workspace_id
              AND s.connection_id = p.source_connection_id AND s.status = 'active'
         JOIN group_entities t ON t.workspace_id = p.workspace_id
              AND t.connection_id = p.target_connection_id AND t.status = 'active' AND t.id <> s.id
         JOIN group_entity_counterparties cs ON cs.workspace_id = p.workspace_id
              AND cs.entity_id = s.id AND cs.counterparty_entity_id = t.id
         JOIN group_entity_counterparties ct ON ct.workspace_id = p.workspace_id
              AND ct.entity_id = t.id AND ct.counterparty_entity_id = s.id
         WHERE p.workspace_id = $1 AND p.id = $2
         ORDER BY s.id, t.id",
        ws,
        pair,
    )
    .fetch_all(db)
    .await?)
}

/// Proposals of one route from read run `run` (contracts §16.10 machine): an open proposal whose
/// source changed (or, after a complete read, is gone) is superseded; an unchanged draft/blocked
/// one gets fresh mappings; an invoice without a live proposal gets one. A done one, or a
/// rejected/failed one with the same source, is never proposed again.
pub async fn propose(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    r: &Route,
    run: Uuid,
    complete: bool,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_bill_proposals p SET status = 'superseded', updated_at = now()
         WHERE p.workspace_id = $1 AND p.pair_id = $2 AND p.source_entity_id = $3
           AND p.target_entity_id = $4 AND p.status IN ('draft', 'blocked', 'pending_approval')
           AND NOT EXISTS (SELECT 1 FROM wf13_ic_bill_build($1, $5, $2, $6) n
                           WHERE n.ext_id = p.source_record_ext_id
                             AND wf13_ic_bill_source_key(n.lines, n.amount, n.currency_ref)
                               = wf13_ic_bill_source_key(p.lines, p.amount, p.currency_ref))
           AND ($7 OR EXISTS (SELECT 1 FROM wf13_ic_bill_build($1, $5, $2, $6) n
                              WHERE n.ext_id = p.source_record_ext_id))",
        ws,
        pair,
        r.source_entity_id,
        r.target_entity_id,
        run,
        r.partner,
        complete,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE ic_bill_proposals p
         SET lines = n.lines, blocked_reasons = n.reasons, source_read_run_id = $5,
             status = CASE WHEN cardinality(n.reasons) > 0 THEN 'blocked' ELSE 'draft' END,
             updated_at = now()
         FROM wf13_ic_bill_build($1, $5, $2, $6) n
         WHERE p.workspace_id = $1 AND p.pair_id = $2 AND p.source_entity_id = $3
           AND p.target_entity_id = $4 AND p.status IN ('draft', 'blocked')
           AND n.ext_id = p.source_record_ext_id",
        ws,
        pair,
        r.source_entity_id,
        r.target_entity_id,
        run,
        r.partner,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO ic_bill_proposals (workspace_id, pair_id, source_entity_id, target_entity_id,
             source_record_ext_id, source_read_run_id, lines, currency_ref, currency_decimals,
             amount, status, blocked_reasons)
         SELECT $1, $2, $3, $4, n.ext_id, $5, n.lines, n.currency_ref, n.currency_decimals, n.amount,
                CASE WHEN cardinality(n.reasons) > 0 THEN 'blocked' ELSE 'draft' END, n.reasons
         FROM wf13_ic_bill_build($1, $5, $2, $6) n
         WHERE NOT EXISTS (
             SELECT 1 FROM ic_bill_proposals p
             WHERE p.workspace_id = $1 AND p.source_entity_id = $3
               AND p.source_record_ext_id = n.ext_id
               AND (p.status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing', 'done')
                    OR (p.status IN ('rejected', 'failed')
                        AND wf13_ic_bill_source_key(p.lines, p.amount, p.currency_ref)
                          = wf13_ic_bill_source_key(n.lines, n.amount, n.currency_ref))))
         ON CONFLICT DO NOTHING",
        ws,
        pair,
        r.source_entity_id,
        r.target_entity_id,
        run,
        r.partner,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// One proposal row as listed.
pub struct Row {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub source_entity_id: Uuid,
    pub target_entity_id: Uuid,
    pub source_record_ext_id: String,
    pub source_label: Option<String>,
    pub target_provider: String,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    pub lines: Value,
    pub currency_ref: String,
    pub amount: String,
    pub approval_request_id: Option<Uuid>,
    pub result_ext_id: Option<String>,
    pub as_of: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub e_id: Option<Uuid>,
    pub e_status: Option<String>,
    pub e_phase: Option<String>,
    pub e_reason: Option<String>,
    pub e_resolution: Option<String>,
    pub e_error_class: Option<String>,
    pub e_error_detail: Option<String>,
    pub e_target_ref: Option<String>,
    pub e_updated_at: Option<DateTime<Utc>>,
    pub total: i64,
}

/// One page, newest first; `id` narrows to one proposal.
pub async fn list(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Row>, AppError> {
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT p.id, p.pair_id, p.source_entity_id, p.target_entity_id, p.source_record_ext_id,
                  h.raw->>'name' AS source_label, tc.provider AS target_provider, p.status,
                  p.blocked_reasons, p.lines, p.currency_ref, p.amount::text AS "amount!",
                  p.approval_request_id, p.result_ext_id, rr.finished_at AS "as_of?",
                  p.created_at, p.updated_at,
                  e.id AS "e_id?", e.status AS "e_status?", e.phase AS "e_phase?",
                  e.reason AS e_reason, e.resolution AS e_resolution,
                  e.error_class AS e_error_class, e.error_detail AS e_error_detail,
                  e.target_ref AS e_target_ref, e.updated_at AS "e_updated_at?",
                  count(*) OVER () AS "total!"
           FROM ic_bill_proposals p
           JOIN group_entities te ON te.workspace_id = p.workspace_id AND te.id = p.target_entity_id
           JOIN integration_connections tc ON tc.workspace_id = te.workspace_id
                AND tc.id = te.connection_id
           LEFT JOIN ext_read_runs rr ON rr.workspace_id = p.workspace_id
                AND rr.id = p.source_read_run_id
           LEFT JOIN ext_records h ON h.workspace_id = p.workspace_id
                AND h.read_run_id = p.source_read_run_id AND h.kind = 'invoice'
                AND h.ext_id = p.source_record_ext_id
           LEFT JOIN workflow_executions e ON e.workspace_id = p.workspace_id AND e.id = p.execution_id
           WHERE p.workspace_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
             AND ($3::text IS NULL OR p.status = $3)
           ORDER BY p.updated_at DESC, p.id DESC
           LIMIT $4 OFFSET $5"#,
        ws,
        id,
        status,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?)
}

/// What submit checks, row locked; None when not in `ws`.
pub struct Locked {
    pub status: String,
    pub target_provider: String,
    /// Body equals the row (SQL equality on target and amount).
    pub same: bool,
}

/// Lock proposal `id` and compare the caller's confirmation.
pub async fn lock(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    target: Uuid,
    amount: &str,
) -> Result<Option<Locked>, AppError> {
    Ok(sqlx::query_as!(
        Locked,
        r#"SELECT p.status, tc.provider AS target_provider,
                  (p.target_entity_id = $3 AND p.amount = $4::text::numeric) AS "same!"
           FROM ic_bill_proposals p
           JOIN group_entities te ON te.workspace_id = p.workspace_id AND te.id = p.target_entity_id
           JOIN integration_connections tc ON tc.workspace_id = te.workspace_id
                AND tc.id = te.connection_id
           WHERE p.workspace_id = $1 AND p.id = $2
           FOR UPDATE OF p"#,
        ws,
        id,
        target,
        amount,
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// `draft → pending_approval` with a new approval request (`integration.approve`, no policy):
/// amount in minor units, snapshot and fingerprint computed in SQL. None when not `draft`.
pub async fn submit(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    requester: Uuid,
) -> Result<Option<Uuid>, AppError> {
    Ok(sqlx::query_scalar!(
        r#"WITH p AS (
             SELECT * FROM ic_bill_proposals
             WHERE workspace_id = $1 AND id = $2 AND status = 'draft'
           ), r AS (
             INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref,
                 revision, fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                 required_permission, requester_user_id, status)
             SELECT p.workspace_id, 'wf13_ic_bill', p.pair_id, 'wf13:' || p.id, 1,
                    encode(sha256(convert_to(concat_ws('|', p.id::text, p.target_entity_id::text,
                        p.amount::text, p.currency_ref, p.lines::text), 'UTF8')), 'hex'),
                    jsonb_build_object('v', 1, 'proposal', jsonb_build_object(
                        'id', p.id, 'source_entity_id', p.source_entity_id,
                        'target_entity_id', p.target_entity_id,
                        'source_record_ext_id', p.source_record_ext_id, 'lines', p.lines,
                        'currency_ref', p.currency_ref, 'amount', p.amount::text)),
                    (p.amount * power(10::numeric, p.currency_decimals))::bigint,
                    p.currency_ref, p.currency_decimals, 'integration.approve', $3, 'pending'
             FROM p RETURNING id
           )
           UPDATE ic_bill_proposals q SET status = 'pending_approval', approval_request_id = r.id,
               updated_at = now()
           FROM r WHERE q.workspace_id = $1 AND q.id = $2
           RETURNING r.id AS "id!""#,
        ws,
        id,
        requester,
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// True when `pair` is a pair of `ws` with workflow `key` and at least one route.
pub async fn pair_routed(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    key: &str,
) -> Result<Option<bool>, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (
             SELECT 1 FROM group_entities s
             JOIN group_entities t ON t.workspace_id = s.workspace_id AND t.id <> s.id
                  AND t.connection_id = p.target_connection_id
             JOIN group_entity_counterparties cs ON cs.workspace_id = s.workspace_id
                  AND cs.entity_id = s.id AND cs.counterparty_entity_id = t.id
             JOIN group_entity_counterparties ct ON ct.workspace_id = s.workspace_id
                  AND ct.entity_id = t.id AND ct.counterparty_entity_id = s.id
             WHERE s.workspace_id = p.workspace_id AND s.connection_id = p.source_connection_id)
           AS "routed!"
           FROM integration_pairs p
           WHERE p.workspace_id = $1 AND p.id = $2 AND p.workflow_key = $3"#,
        ws,
        pair,
        key,
    )
    .fetch_optional(db)
    .await?)
}
