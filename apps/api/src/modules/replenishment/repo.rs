//! Replenishment SQL: proposal pages with their execution, submit (approval request with the
//! amount and fingerprint computed in SQL), acknowledge. Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::error::AppError;

/// One proposal row as listed.
pub struct Row {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    pub source_provider: String,
    pub product_label: Option<String>,
    pub location_label: Option<String>,
    pub supplier_label: Option<String>,
    pub qty: String,
    pub uom_label: Option<String>,
    pub unit_price: Option<String>,
    pub currency_ref: Option<String>,
    pub est_cost: Option<String>,
    pub r_min: Option<String>,
    pub r_max: Option<String>,
    pub r_forecast: Option<String>,
    pub r_in_progress: Option<String>,
    pub r_qty_to_order: Option<String>,
    pub netsuite_on_order: Option<String>,
    pub acknowledged_reason: Option<String>,
    pub as_of: Option<DateTime<Utc>>,
    pub approval_request_id: Option<Uuid>,
    pub result_rfq_ref: Option<String>,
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
    pair: Option<Uuid>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Row>, AppError> {
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT p.id, p.pair_id, p.status, p.blocked_reasons, sc.provider AS source_provider,
                  p.rationale->'labels'->>'product' AS product_label,
                  p.rationale->'labels'->>'location' AS location_label,
                  p.rationale->'labels'->>'supplier' AS supplier_label,
                  p.qty::text AS "qty!", p.rationale->'labels'->>'uom' AS uom_label,
                  p.unit_price::text AS unit_price, p.currency_ref, p.est_cost::text AS est_cost,
                  p.rationale->>'min' AS r_min, p.rationale->>'max' AS r_max,
                  p.rationale->>'forecast' AS r_forecast,
                  p.rationale->>'in_progress' AS r_in_progress,
                  p.rationale->>'qty_to_order' AS r_qty_to_order,
                  p.rationale->>'netsuite_on_order' AS netsuite_on_order,
                  p.rationale->'acknowledged'->>'reason' AS acknowledged_reason,
                  rr.finished_at AS "as_of?",
                  p.approval_request_id, p.result_rfq_ref, p.created_at, p.updated_at,
                  e.id AS "e_id?", e.status AS "e_status?", e.phase AS "e_phase?",
                  e.reason AS e_reason, e.resolution AS e_resolution,
                  e.error_class AS e_error_class, e.error_detail AS e_error_detail,
                  e.target_ref AS e_target_ref, e.updated_at AS "e_updated_at?",
                  count(*) OVER () AS "total!"
           FROM replenish_proposals p
           JOIN integration_pairs pr ON pr.workspace_id = p.workspace_id AND pr.id = p.pair_id
           JOIN integration_connections sc ON sc.workspace_id = pr.workspace_id
                AND sc.id = pr.source_connection_id
           LEFT JOIN ext_read_runs rr ON rr.workspace_id = p.workspace_id
                AND rr.id = (p.rationale->'read_run_ids'->>0)::uuid
           LEFT JOIN workflow_executions e ON e.workspace_id = p.workspace_id AND e.id = p.execution_id
           WHERE p.workspace_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
             AND ($3::uuid IS NULL OR p.pair_id = $3) AND ($4::text IS NULL OR p.status = $4)
           ORDER BY p.updated_at DESC, p.id DESC
           LIMIT $5 OFFSET $6"#,
        ws,
        id,
        pair,
        status,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?)
}

/// True when `pair` is a WF-06 pair of `ws`.
pub async fn pair_exists(db: impl PgExecutor<'_>, ws: Uuid, pair: Uuid) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM integration_pairs
                          WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf06_replenish')
           AS "x!""#,
        ws,
        pair,
    )
    .fetch_one(db)
    .await?)
}

/// Status of proposal `id`, row locked; None when not in `ws`.
pub async fn lock(tx: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<Option<String>, AppError> {
    Ok(sqlx::query_scalar!(
        "SELECT status FROM replenish_proposals WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        ws,
        id,
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// `draft → pending_approval` with a new approval request (D-64: `integration.approve`, no
/// threshold). Amount = the SQL-rounded estimate in minor units, 0 without a price (R-33);
/// fingerprint = sha256 over what the approver sees. None when the proposal moved.
pub async fn submit(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    requester: Uuid,
) -> Result<Option<Uuid>, AppError> {
    Ok(sqlx::query_scalar!(
        r#"WITH p AS (
             SELECT * FROM replenish_proposals
             WHERE workspace_id = $1 AND id = $2 AND status = 'draft'
           ), r AS (
             INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref,
                 revision, fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                 required_permission, requester_user_id, status)
             SELECT p.workspace_id, 'wf06_replenish', p.pair_id, p.orderpoint_ref,
                    1 + coalesce((SELECT max(x.revision) FROM approval_requests x
                                  WHERE x.workspace_id = $1 AND x.workflow_key = 'wf06_replenish'
                                    AND x.subject_ref = p.orderpoint_ref), 0),
                    encode(sha256(convert_to(concat_ws('|', p.id::text, p.qty::text,
                        p.supplier_ref, p.unit_price::text, p.currency_ref, p.est_cost::text),
                        'UTF8')), 'hex'),
                    -- decimals as strings (K25): the approval card never parses a float
                    jsonb_build_object('v', 1, 'proposal', jsonb_build_object(
                        'id', p.id, 'orderpoint_ref', p.orderpoint_ref,
                        'product', p.rationale->'labels'->>'product',
                        'location', p.rationale->'labels'->>'location',
                        'supplier', p.rationale->'labels'->>'supplier',
                        'uom', p.rationale->'labels'->>'uom', 'qty', p.qty::text,
                        'unit_price', p.unit_price::text, 'currency_ref', p.currency_ref,
                        'est_cost', p.est_cost::text,
                        'rationale', p.rationale - 'labels' - 'read_run_ids')),
                    coalesce((p.est_cost * power(10::numeric, scale(p.est_cost)))::bigint, 0),
                    coalesce(p.currency_ref, 'XXX'),
                    coalesce(scale(p.est_cost), 0)::smallint,
                    'integration.approve', $3, 'pending'
             FROM p RETURNING id
           )
           UPDATE replenish_proposals q SET status = 'pending_approval', approval_request_id = r.id,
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

/// Clear `netsuite_on_order_unacknowledged`, keep the reason (`rationale.acknowledged`); the
/// proposal becomes `draft` when no other reason is left. False when there was nothing to
/// acknowledge.
pub async fn acknowledge(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
    reason: &str,
) -> Result<bool, AppError> {
    let n = sqlx::query!(
        "UPDATE replenish_proposals
         SET on_order_acknowledged_by = $3,
             blocked_reasons = array_remove(blocked_reasons, 'netsuite_on_order_unacknowledged'),
             status = CASE WHEN cardinality(array_remove(blocked_reasons,
                          'netsuite_on_order_unacknowledged')) > 0 THEN 'blocked' ELSE 'draft' END,
             rationale = rationale || jsonb_build_object('acknowledged',
                 jsonb_build_object('reason', $4::text, 'by', $3::uuid, 'at', now())),
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'blocked'
           AND 'netsuite_on_order_unacknowledged' = ANY(blocked_reasons)",
        ws,
        id,
        user,
        reason,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    Ok(n == 1)
}
