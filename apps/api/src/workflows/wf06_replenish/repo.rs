//! WF-06 SQL: proposals from a read run (quantity, vendor estimate, money rounding and blocked
//! reasons all in SQL, contracts §11.10), supersede, pair and product mappings. Every query
//! filters `workspace_id`.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::{
    error::AppError,
    workflows::events::{self, Actor, EventRef},
};

/// A WF-06 pair.
#[derive(Debug, Clone)]
pub struct Pair {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub active: bool,
    pub source_connection_id: Uuid,
    pub target_connection_id: Uuid,
}

/// WF-06 pair `id` of `ws`.
pub async fn pair(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Pair>, AppError> {
    Ok(sqlx::query_as!(
        Pair,
        r#"SELECT id, workspace_id, status = 'active' AS "active!", source_connection_id,
                  target_connection_id
           FROM integration_pairs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf06_replenish'"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

/// Active WF-06 pairs of every workspace (system fan-out).
pub async fn active_pairs(db: impl PgExecutor<'_>) -> Result<Vec<(Uuid, Uuid)>, AppError> {
    Ok(sqlx::query!(
        "SELECT workspace_id, id FROM integration_pairs
         WHERE workflow_key = 'wf06_replenish' AND status = 'active' ORDER BY id"
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.workspace_id, r.id))
    .collect())
}

/// (Odoo product id, NetSuite item id) of the pair's `product` mappings among `products`.
pub async fn mapped_items(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    products: &[i64],
) -> Result<Vec<(String, String)>, AppError> {
    let ids: Vec<String> = products.iter().map(i64::to_string).collect();
    Ok(sqlx::query!(
        "SELECT source_id, target_id FROM integration_mappings
         WHERE workspace_id = $1 AND pair_id = $2 AND entity = 'product' AND source_id = ANY($3)
         ORDER BY source_id",
        ws,
        pair,
        &ids,
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.source_id, r.target_id))
    .collect())
}

/// Insert or refresh one proposal per orderpoint of `run` with `qty_to_order > 0` (D-62: the
/// read holds manual rules only). Open `draft`/`blocked` rows are refreshed; later states are
/// left alone. A rejected proposal is not re-proposed while the quantity is the same (Q3).
/// `ns_run`: NetSuite hint run (None = not checked). Returns rows written.
pub async fn propose(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    ns_run: Option<Uuid>,
) -> Result<u64, AppError> {
    Ok(sqlx::query!(
        r#"WITH rec AS (
             SELECT * FROM ext_records WHERE workspace_id = $1 AND read_run_id = $4
           ), op AS (
             SELECT ext_id, item_ref AS product, qty, raw,
                    'odoo:' || $3::uuid::text || ':stock.warehouse.orderpoint:' || ext_id AS ref
             FROM rec WHERE kind = 'orderpoint' AND qty > 0 AND state = 'manual'
           ), prod AS (
             SELECT item_ref AS product, uom_ref, raw FROM rec WHERE kind = 'product_policy'
           ), price AS (
             SELECT ext_id, item_ref, amount, currency_ref, raw,
                    raw->'product_tmpl_id'->>0 AS tmpl FROM rec WHERE kind = 'supplier_price'
           ), rfq AS (
             SELECT parent_ext_id AS order_id, item_ref AS product, qty
             FROM rec WHERE kind = 'purchase_order_line'
           ), ns AS (
             SELECT item_ref AS product, qty FROM ext_records
             WHERE workspace_id = $1 AND read_run_id = $5 AND kind = 'inventory_location'
           ), c AS (
             SELECT op.*, p.uom_ref, p.raw AS praw, ns.qty AS on_order,
                    (SELECT count(*) FROM price x
                     WHERE x.item_ref = op.product
                        OR (x.item_ref IS NULL AND x.tmpl = p.raw->'product_tmpl_id'->>0)) AS n_prices,
                    best.ext_id AS price_id, best.amount AS unit_price, best.currency_ref,
                    best.raw->'partner_id' AS partner,
                    (best.raw->>'currency_decimals')::int AS decimals,
                    (SELECT sum(r.qty) FROM rfq r WHERE r.product = op.product) AS in_progress,
                    EXISTS (SELECT 1 FROM rfq r JOIN external_links el
                              ON el.workspace_id = $1 AND el.source_connection_id = $3
                             AND el.source_model = 'purchase.order' AND el.source_id = r.order_id
                            WHERE r.product = op.product) AS linked,
                    EXISTS (SELECT 1 FROM integration_mappings m
                            WHERE m.workspace_id = $1 AND m.pair_id = $2 AND m.entity = 'product'
                              AND m.source_id = op.product) AS mapped
             FROM op
             LEFT JOIN prod p ON p.product = op.product
             LEFT JOIN ns ON ns.product = op.product
             -- Q6 estimate: pinned vendor price, else a valid price for this quantity
             LEFT JOIN LATERAL (
               SELECT x.* FROM price x
               WHERE CASE WHEN jsonb_typeof(op.raw->'supplier_id') = 'array'
                          THEN x.ext_id = op.raw->'supplier_id'->>0
                          ELSE (x.item_ref = op.product
                                OR (x.item_ref IS NULL AND x.tmpl = p.raw->'product_tmpl_id'->>0))
                               AND (jsonb_typeof(x.raw->'date_start') <> 'string'
                                    OR (x.raw->>'date_start')::date <= current_date)
                               AND (jsonb_typeof(x.raw->'date_end') <> 'string'
                                    OR (x.raw->>'date_end')::date >= current_date)
                               AND (x.raw->>'min_qty')::numeric <= op.qty END
               ORDER BY (x.raw->>'min_qty')::numeric DESC, x.amount, x.ext_id::bigint
               LIMIT 1) best ON true
           ), v AS (
             SELECT c.*, array_remove(ARRAY[
                      CASE WHEN c.n_prices = 0 AND jsonb_typeof(c.raw->'supplier_id') <> 'array'
                           THEN 'missing_supplier' END,
                      CASE WHEN c.linked THEN 'rfq_linked_to_netsuite_po' END,
                      CASE WHEN NOT c.mapped THEN 'unmapped' END,
                      CASE WHEN c.on_order > 0 THEN 'netsuite_on_order_unacknowledged' END
                    ], NULL) AS reasons
             FROM c
             WHERE c.uom_ref IS NOT NULL
               AND NOT EXISTS (
                 SELECT 1 FROM replenish_proposals z
                 WHERE z.workspace_id = $1 AND z.pair_id = $2 AND z.orderpoint_ref = c.ref
                   AND z.status = 'rejected' AND z.qty = c.qty
                   AND NOT EXISTS (SELECT 1 FROM replenish_proposals y
                                   WHERE y.workspace_id = $1 AND y.pair_id = $2
                                     AND y.orderpoint_ref = c.ref AND y.created_at > z.created_at))
           )
           INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref, product_ref,
               location_ref, supplier_ref, qty, uom_ref, unit_price, currency_ref, est_cost,
               rationale, status, blocked_reasons)
           SELECT $1, $2, v.ref,
                  'odoo:' || $3::uuid::text || ':product.product:' || v.product,
                  'odoo:' || $3::uuid::text || ':stock.location:' || (v.raw->'location_id'->>0),
                  'odoo:' || $3::uuid::text || ':res.partner:' || (v.partner->>0),
                  v.qty,
                  'odoo:' || $3::uuid::text || ':uom.uom:' || v.uom_ref,
                  v.unit_price, v.currency_ref,
                  round(v.unit_price * v.qty, v.decimals),
                  jsonb_build_object(
                    'min', v.raw->>'product_min_qty', 'max', v.raw->>'product_max_qty',
                    'forecast', v.raw->>'qty_forecast', 'in_progress', coalesce(v.in_progress, 0)::text,
                    'qty_to_order', v.qty::text, 'netsuite_on_order', v.on_order::text,
                    'read_run_ids', CASE WHEN $5::uuid IS NULL THEN jsonb_build_array($4::uuid)
                        ELSE jsonb_build_array($4::uuid, $5::uuid) END,
                    'labels', jsonb_build_object('product', v.raw->'product_id'->>1,
                        'location', v.raw->'location_id'->>1, 'supplier', v.partner->>1,
                        'uom', v.praw->'uom_id'->>1)),
                  CASE WHEN cardinality(v.reasons) > 0 THEN 'blocked' ELSE 'draft' END,
                  v.reasons
           FROM v
           ON CONFLICT (workspace_id, pair_id, orderpoint_ref)
               WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing')
           DO UPDATE SET product_ref = EXCLUDED.product_ref, location_ref = EXCLUDED.location_ref,
               supplier_ref = EXCLUDED.supplier_ref, qty = EXCLUDED.qty, uom_ref = EXCLUDED.uom_ref,
               unit_price = EXCLUDED.unit_price, currency_ref = EXCLUDED.currency_ref,
               est_cost = EXCLUDED.est_cost,
               rationale = EXCLUDED.rationale || jsonb_strip_nulls(jsonb_build_object(
                   'acknowledged', replenish_proposals.rationale->'acknowledged')),
               blocked_reasons = CASE WHEN replenish_proposals.on_order_acknowledged_by IS NULL
                   THEN EXCLUDED.blocked_reasons
                   ELSE array_remove(EXCLUDED.blocked_reasons, 'netsuite_on_order_unacknowledged') END,
               status = CASE WHEN cardinality(CASE WHEN replenish_proposals.on_order_acknowledged_by IS NULL
                   THEN EXCLUDED.blocked_reasons
                   ELSE array_remove(EXCLUDED.blocked_reasons, 'netsuite_on_order_unacknowledged') END) > 0
                   THEN 'blocked' ELSE 'draft' END,
               updated_at = now()
           WHERE replenish_proposals.status IN ('draft', 'blocked')"#,
        ws,
        pair,
        conn,
        run,
        ns_run,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Not-yet-approved proposals whose orderpoint no longer needs stock in `run` (`qty_to_order`
/// 0, gone, or no longer manual) → `superseded`; a pending request is invalidated with them.
pub async fn supersede(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
) -> Result<u64, AppError> {
    let rows = sqlx::query!(
        "UPDATE replenish_proposals p SET status = 'superseded', blocked_reasons = '{}',
             updated_at = now()
         WHERE p.workspace_id = $1 AND p.pair_id = $2
           AND p.status IN ('draft', 'blocked', 'pending_approval')
           AND NOT EXISTS (
             SELECT 1 FROM ext_records r
             WHERE r.workspace_id = $1 AND r.read_run_id = $4 AND r.kind = 'orderpoint'
               AND r.qty > 0 AND r.state = 'manual'
               AND 'odoo:' || $3::uuid::text || ':stock.warehouse.orderpoint:' || r.ext_id = p.orderpoint_ref)
         RETURNING p.approval_request_id",
        ws,
        pair,
        conn,
        run,
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in &rows {
        if let Some(req) = r.approval_request_id {
            invalidate(tx, ws, req).await?;
        }
    }
    Ok(rows.len() as u64)
}

/// A pending request of a superseded proposal is invalidated (`source_changed`), with the
/// `proposal_superseded` event.
pub async fn invalidate(tx: &mut PgConnection, ws: Uuid, req: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE approval_requests SET status = 'invalidated', invalidated_reason = 'source_changed',
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'pending'",
        ws,
        req,
    )
    .execute(&mut *tx)
    .await?;
    let at = EventRef {
        approval_request_id: Some(req),
        ..EventRef::default()
    };
    let payload = serde_json::json!({});
    events::record(
        &mut *tx,
        ws,
        at,
        "proposal_superseded",
        payload,
        Actor::System,
    )
    .await
}
