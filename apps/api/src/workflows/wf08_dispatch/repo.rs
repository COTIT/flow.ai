//! WF-08 SQL. Every quantity, allocation and option is computed here in `numeric` (CLAUDE.md
//! money/quantity rule); Rust only binds ids. Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// `odoo:<connection>:<model>:<id>`.
pub fn odoo_ref(conn: Uuid, model: &str, id: &str) -> String {
    format!("odoo:{conn}:{model}:{id}")
}

/// A WF-08 pair (single ERP).
pub struct Pair {
    pub id: Uuid,
    pub source_connection_id: Uuid,
    pub active: bool,
}

/// The dispatch pair, or None (other workspace, other workflow).
pub async fn pair(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<Pair>, sqlx::Error> {
    sqlx::query_as!(
        Pair,
        "SELECT id, source_connection_id, status = 'active' AS \"active!\" FROM integration_pairs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf08_dispatch'",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Status of the open plan of an order, if any.
pub async fn open_status(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    order_ref: &str,
) -> Result<Option<(Uuid, String)>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT id, status FROM dispatch_plans
         WHERE workspace_id = $1 AND pair_id = $2 AND order_ref = $3
           AND status IN ('proposed', 'pending_approval', 'executing')",
        ws,
        pair,
        order_ref
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.id, r.status)))
}

/// A `proposed` plan for the order → `superseded` (a newer check replaces it).
pub async fn supersede_proposed(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    order_ref: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_plans SET status = 'superseded', updated_at = now()
         WHERE workspace_id = $1 AND pair_id = $2 AND order_ref = $3 AND status = 'proposed'",
        ws,
        pair,
        order_ref
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Build the plan, its lines and its options from read run `run` (one transaction, caller's).
pub async fn build(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    let prefix = format!("odoo:{conn}:");
    let plan = sqlx::query_scalar!(
        r#"WITH so AS (
               SELECT ext_id, raw->>'name' AS name, state, event_at FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'sales_order' LIMIT 1),
           pk AS (
               SELECT ext_id, raw->>'name' AS name, raw->>'picking_type_code' AS code FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'delivery'),
           outp AS (SELECT * FROM pk WHERE code = 'outgoing'),
           mv AS (
               SELECT coalesce((raw->>'picked')::boolean, false) AS picked FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'delivery_move')
           INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, picking_ref,
               picking_name, read_run_id, promised_at, blocked_reasons, requested_by)
           SELECT $1, $3, $4 || 'sale.order:' || so.ext_id, so.name,
                  CASE WHEN (SELECT count(*) FROM outp) = 1
                       THEN (SELECT $4 || 'stock.picking:' || ext_id FROM outp) END,
                  CASE WHEN (SELECT count(*) FROM outp) = 1 THEN (SELECT name FROM outp) END,
                  $2, so.event_at,
                  array_remove(ARRAY[
                      CASE WHEN so.state IS DISTINCT FROM 'sale' THEN 'order_not_confirmed' END,
                      CASE WHEN NOT EXISTS (SELECT 1 FROM outp) THEN 'no_open_delivery' END,
                      CASE WHEN (SELECT count(*) FROM outp) > 1 THEN 'several_deliveries' END,
                      CASE WHEN EXISTS (SELECT 1 FROM pk WHERE code IS DISTINCT FROM 'outgoing')
                           THEN 'multi_step_route' END,
                      CASE WHEN EXISTS (SELECT 1 FROM mv WHERE picked) THEN 'picked_lines' END
                  ], NULL),
                  $5
           FROM so
           RETURNING id"#,
        ws,
        run,
        pair,
        prefix,
        user,
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref,
             product_label, uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty,
             backorder_qty, expected_at, record_ids)
         SELECT $1, $3, $4 || 'stock.move:' || f.ext_id, $4 || 'product.product:' || f.item_ref,
                f.label, f.uom, f.open_qty, f.reserved, f.take, f.reserved + f.take,
                f.open_qty - f.reserved - f.take,
                CASE WHEN f.open_qty - f.reserved - f.take > 0 THEN f.expected_at END,
                array_remove(ARRAY[f.rec, f.stock_rec], NULL)
         FROM wf08_plan_lines($1, $2) f",
        ws,
        run,
        plan,
        prefix,
    )
    .execute(&mut *tx)
    .await?;
    set_options(tx, ws, plan).await?;
    Ok(plan)
}

/// Options from the stored lines: none when blocked, `ship_all` when nothing is short, else
/// `split` (when something can go now) and `wait`.
async fn set_options(tx: &mut PgConnection, ws: Uuid, plan: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_plans d SET options = CASE
             WHEN cardinality(d.blocked_reasons) > 0 THEN '{}'::text[]
             WHEN s.short = 0 THEN '{ship_all}'::text[]
             WHEN s.ready > 0 THEN '{split,wait}'::text[]
             ELSE '{wait}'::text[] END
         FROM (SELECT count(*) FILTER (WHERE backorder_qty > 0) AS short,
                      coalesce(sum(ship_now_qty), 0) AS ready
               FROM dispatch_plan_lines WHERE workspace_id = $1 AND plan_id = $2) s
         WHERE d.workspace_id = $1 AND d.id = $2",
        ws,
        plan,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// NetSuite plan from read run `run` (D9, R4-N1): per open line (not closed), open = `quantity`
/// − `quantityFulfilled`; what can go now is the committed quantity, the rest is backordered.
/// Uncommitted available stock is not taken: committing through REST is UNVERIFIED (L18 #1).
/// No status block: the meanings of the SO status letters are not documented (R2-N7).
pub async fn build_netsuite(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    let prefix = format!("netsuite:{conn}:");
    let plan = sqlx::query_scalar!(
        r#"WITH so AS (
               SELECT ext_id, raw->>'tranId' AS name, event_at FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'sales_order' LIMIT 1),
           ln AS (
               SELECT (raw->>'quantity')::numeric - coalesce((raw->>'quantityFulfilled')::numeric, 0) AS open,
                      coalesce((raw->>'quantityPicked')::numeric, 0) AS picked
               FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'delivery_move'
                 AND NOT coalesce((raw->>'isClosed')::boolean, false))
           INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id,
               promised_at, blocked_reasons, requested_by)
           SELECT $1, $3, $4 || 'salesOrder:' || so.ext_id, coalesce(so.name, so.ext_id), $2,
                  so.event_at,
                  array_remove(ARRAY[
                      CASE WHEN NOT EXISTS (SELECT 1 FROM ln WHERE open > 0) THEN 'no_open_delivery' END,
                      CASE WHEN EXISTS (SELECT 1 FROM ln WHERE open > 0 AND picked > 0)
                           THEN 'picked_lines' END
                  ], NULL),
                  $5
           FROM so
           RETURNING id"#,
        ws,
        run,
        pair,
        prefix,
        user,
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref,
             product_label, uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty,
             backorder_qty, record_ids)
         SELECT $1, $3, $4 || 'salesOrder:' || l.parent_ext_id || ':line:' || l.ext_id,
                $4 || 'item:' || coalesce(l.item_ref, '?'),
                coalesce(l.label, 'Item ' || l.item_ref, 'Item'), 'Units', l.open, l.taken, 0,
                l.taken, l.open - l.taken, ARRAY[l.id]
         FROM (SELECT r.id, r.ext_id, r.parent_ext_id, r.item_ref, r.raw->'item'->>'refName' AS label,
                      o.open, least(o.open, greatest(coalesce((r.raw->>'quantityCommitted')::numeric, 0), 0)) AS taken
               FROM ext_records r,
                    LATERAL (SELECT (r.raw->>'quantity')::numeric
                                    - coalesce((r.raw->>'quantityFulfilled')::numeric, 0) AS open) o
               WHERE r.workspace_id = $1 AND r.read_run_id = $2 AND r.kind = 'delivery_move'
                 AND NOT coalesce((r.raw->>'isClosed')::boolean, false) AND o.open > 0) l",
        ws,
        run,
        plan,
        prefix,
    )
    .execute(&mut *tx)
    .await?;
    set_options(tx, ws, plan).await?;
    Ok(plan)
}

/// Zoho Inventory plan from read run `run` (contracts §12.14): per line, open = `quantity` −
/// `quantity_packed`; free now = the line location's `location_available_stock`, handed to the
/// order's open lines of that item and location in line order (SQL); unknown stock = 0.
/// Blocked: not confirmed (`draft`, `pending_approval`, `void`), no open line, open lines at more
/// than one location (`multi_location`, D-Z18).
pub async fn build_zoho(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    let prefix = format!("zoho_inventory:{conn}:");
    let plan = sqlx::query_scalar!(
        r#"WITH so AS (
               SELECT ext_id, raw->>'salesorder_number' AS name, state, event_at FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'sales_order' LIMIT 1),
           ln AS (
               SELECT location_ref,
                      qty - coalesce(nullif(raw->>'quantity_packed', '')::numeric, 0) AS open
               FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $2 AND kind = 'delivery_move')
           INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id,
               promised_at, blocked_reasons, requested_by)
           SELECT $1, $3, $4 || 'salesorder:' || so.ext_id, coalesce(so.name, so.ext_id), $2,
                  so.event_at,
                  array_remove(ARRAY[
                      CASE WHEN so.state IN ('draft', 'pending_approval', 'void')
                           THEN 'order_not_confirmed' END,
                      CASE WHEN NOT EXISTS (SELECT 1 FROM ln WHERE open > 0) THEN 'no_open_delivery' END,
                      CASE WHEN (SELECT count(DISTINCT location_ref) FROM ln WHERE open > 0) > 1
                           THEN 'multi_location' END
                  ], NULL),
                  $5
           FROM so
           RETURNING id"#,
        ws,
        run,
        pair,
        prefix,
        user,
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref,
             product_label, uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty,
             backorder_qty, record_ids)
         SELECT $1, $3, $4 || 'salesorder:' || l.parent_ext_id || ':line:' || l.ext_id,
                $4 || 'item:' || coalesce(l.item_ref, '?'),
                coalesce(l.label, 'Item ' || l.item_ref, 'Item'), coalesce(l.unit, 'Units'),
                l.open, 0, l.free, l.free, l.open - l.free, l.ids
         FROM (SELECT r.ext_id, r.parent_ext_id, r.item_ref, r.raw->>'name' AS label,
                      nullif(r.raw->>'unit', '') AS unit, r.open,
                      greatest(least(r.open, coalesce(s.qty, 0)
                          - coalesce(sum(r.open) OVER (PARTITION BY r.item_ref, r.location_ref
                                ORDER BY r.ext_id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0)),
                               0) AS free,
                      array_remove(ARRAY[r.id, s.id], NULL) AS ids
               FROM (SELECT x.*, x.qty - coalesce(nullif(x.raw->>'quantity_packed', '')::numeric, 0) AS open
                     FROM ext_records x
                     WHERE x.workspace_id = $1 AND x.read_run_id = $2 AND x.kind = 'delivery_move') r
               LEFT JOIN ext_records s ON s.workspace_id = $1 AND s.read_run_id = $2
                    AND s.kind = 'product_stock' AND s.item_ref = r.item_ref
                    AND s.location_ref = r.location_ref
               WHERE r.open > 0) l",
        ws,
        run,
        plan,
        prefix,
    )
    .execute(&mut *tx)
    .await?;
    set_options(tx, ws, plan).await?;
    Ok(plan)
}

/// One plan as stored, with SQL sums.
#[derive(Debug, Clone)]
pub struct Plan {
    pub id: Uuid,
    pub pair_id: Uuid,
    pub order_ref: String,
    pub order_name: String,
    pub picking_name: Option<String>,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    pub promised_at: Option<DateTime<Utc>>,
    pub as_of: Option<DateTime<Utc>>,
    pub options: Vec<String>,
    pub option: Option<String>,
    pub approval_request_id: Option<Uuid>,
    pub execution_id: Option<Uuid>,
    pub result: Option<Value>,
    pub open_qty: Decimal,
    pub ship_now_qty: Decimal,
    pub backorder_qty: Decimal,
    pub expected_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One plan line.
#[derive(Debug, Clone)]
pub struct Line {
    pub product_label: String,
    pub uom_label: String,
    pub open_qty: Decimal,
    pub reserved_qty: Decimal,
    pub free_now_qty: Decimal,
    pub ship_now_qty: Decimal,
    pub backorder_qty: Decimal,
    pub expected_at: Option<DateTime<Utc>>,
}

/// The plan, or None for another workspace.
pub async fn get(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Plan>, sqlx::Error> {
    Ok(many(db, ws, &[id]).await?.pop())
}

/// Plans by id (one query), newest first; other workspaces' ids are skipped.
pub async fn many(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Plan>, sqlx::Error> {
    sqlx::query_as!(
        Plan,
        r#"SELECT d.id, d.pair_id, d.order_ref, d.order_name, d.picking_name,
                  d.status, d.blocked_reasons, d.promised_at, rr.started_at AS "as_of?",
                  d.options, d.option, d.approval_request_id, d.execution_id, d.result,
                  coalesce(s.open_qty, 0) AS "open_qty!", coalesce(s.ship_now_qty, 0) AS "ship_now_qty!",
                  coalesce(s.backorder_qty, 0) AS "backorder_qty!", s.expected_at,
                  d.created_at, d.updated_at
           FROM dispatch_plans d
           JOIN ext_read_runs rr ON rr.workspace_id = d.workspace_id AND rr.id = d.read_run_id
           LEFT JOIN LATERAL (
               SELECT sum(open_qty) AS open_qty, sum(ship_now_qty) AS ship_now_qty,
                      sum(backorder_qty) AS backorder_qty, max(expected_at) AS expected_at
               FROM dispatch_plan_lines l WHERE l.workspace_id = d.workspace_id AND l.plan_id = d.id) s
               ON true
           WHERE d.workspace_id = $1 AND d.id = ANY($2)
           ORDER BY d.id DESC"#,
        ws,
        ids
    )
    .fetch_all(db)
    .await
}

/// The plan's lines, in move order.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
) -> Result<Vec<Line>, sqlx::Error> {
    sqlx::query_as!(
        Line,
        "SELECT product_label, uom_label, open_qty, reserved_qty, free_now_qty,
                ship_now_qty, backorder_qty, expected_at
         FROM dispatch_plan_lines WHERE workspace_id = $1 AND plan_id = $2 ORDER BY move_ref",
        ws,
        plan
    )
    .fetch_all(db)
    .await
}

/// Plan fields the submit rules need, locked FOR UPDATE.
pub struct Lock {
    pub status: String,
    pub order_ref: String,
    pub options: Vec<String>,
    pub blocked: bool,
}

/// Lock the plan, or None for another workspace.
pub async fn lock(tx: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<Option<Lock>, sqlx::Error> {
    sqlx::query_as!(
        Lock,
        r#"SELECT status, order_ref, options, cardinality(blocked_reasons) > 0 AS "blocked!"
           FROM dispatch_plans WHERE workspace_id = $1 AND id = $2 FOR UPDATE"#,
        ws,
        id
    )
    .fetch_optional(tx)
    .await
}

/// `proposed` → `waiting` (answer only; nothing is written to the ERP).
pub async fn wait(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_plans SET status = 'waiting', option = 'wait', requested_by = $3,
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'proposed'",
        ws,
        id,
        user
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Approval request for the plan (`subject_ref = wf08:<plan>`, one per plan, R-27 style: amount
/// 0, currency `XXX`), snapshot built and fingerprinted in SQL; plan → `pending_approval`.
/// The caller refuses first when nobody else may approve. Returns the request id.
pub async fn submit(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    option: &str,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    let request = sqlx::query_scalar!(
        r#"WITH snap AS (
               SELECT d.pair_id, jsonb_build_object('v', 1, 'dispatch', jsonb_build_object(
                   'plan_id', d.id, 'order_ref', d.order_ref, 'order_name', d.order_name,
                   'picking_ref', d.picking_ref, 'picking_name', d.picking_name, 'option', $3::text,
                   'promised_at', d.promised_at,
                   'lines', coalesce((SELECT jsonb_agg(jsonb_build_object(
                       'move_ref', l.move_ref, 'product_label', l.product_label, 'uom_label', l.uom_label,
                       'open_qty', l.open_qty, 'reserved_qty', l.reserved_qty,
                       'ship_now_qty', l.ship_now_qty, 'backorder_qty', l.backorder_qty,
                       'expected_at', l.expected_at) ORDER BY l.move_ref)
                     FROM dispatch_plan_lines l WHERE l.workspace_id = d.workspace_id AND l.plan_id = d.id),
                     '[]'::jsonb))) AS s
               FROM dispatch_plans d WHERE d.workspace_id = $1 AND d.id = $2)
           INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
               fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
               required_permission, requester_user_id, status, blocked_reasons)
           SELECT $1, 'wf08_dispatch', snap.pair_id, 'wf08:' || $2::uuid, 1,
                  encode(sha256(convert_to(snap.s::text, 'UTF8')), 'hex'), snap.s, 0, 'XXX', 0,
                  'integration.approve', $4, 'pending', '{}'::text[]
           FROM snap
           RETURNING id"#,
        ws,
        id,
        option,
        user,
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE dispatch_plans SET status = 'pending_approval', option = $3, requested_by = $4,
             approval_request_id = $5, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'proposed'",
        ws,
        id,
        option,
        user,
        request
    )
    .execute(tx)
    .await?;
    Ok(request)
}

/// Approve: plan → `executing` with its execution (dispatch arm, decide transaction).
pub async fn start_executing(
    tx: &mut PgConnection,
    ws: Uuid,
    execution: Uuid,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query!(
        "UPDATE dispatch_plans d SET status = 'executing', execution_id = $2, updated_at = now()
         FROM workflow_executions e
         WHERE e.workspace_id = $1 AND e.id = $2 AND d.workspace_id = $1
           AND d.approval_request_id = e.approval_request_id AND d.status = 'pending_approval'",
        ws,
        execution
    )
    .execute(tx)
    .await?
    .rows_affected()
        == 1)
}

/// Reject or return: plan → `rejected`.
pub async fn reject(tx: &mut PgConnection, ws: Uuid, request: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_plans SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// An execution with its plan and pair.
#[derive(Debug, Clone)]
pub struct Exec {
    pub id: Uuid,
    pub status: String,
    pub phase: String,
    pub correlation_id: String,
    pub approval_request_id: Uuid,
    pub plan_id: Uuid,
    pub option: Option<String>,
    pub order_name: String,
    pub order_ref: String,
    pub picking_ref: Option<String>,
    pub picking_name: Option<String>,
    pub pair_active: bool,
    pub connection_id: Uuid,
    pub connection_status: String,
}

/// The execution behind a dispatch plan, or None.
pub async fn exec(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<Exec>, sqlx::Error> {
    sqlx::query_as!(
        Exec,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.approval_request_id,
                  d.id AS plan_id, d.option, d.order_name, d.order_ref, d.picking_ref, d.picking_name,
                  p.status = 'active' AS "pair_active!",
                  c.id AS connection_id, c.status AS connection_status
           FROM workflow_executions e
           JOIN dispatch_plans d ON d.workspace_id = e.workspace_id AND d.execution_id = e.id
           JOIN integration_pairs p ON p.workspace_id = d.workspace_id AND p.id = d.pair_id
           JOIN integration_connections c ON c.workspace_id = p.workspace_id AND c.id = p.source_connection_id
           WHERE e.workspace_id = $1 AND e.id = $2 AND e.workflow_key = 'wf08_dispatch'"#,
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Pre-write check (SQL): order still confirmed, one open delivery (the same), no picked move,
/// and per plan line the same open demand and the same "ship now" quantity.
pub async fn still_same(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
    run: Uuid,
    conn: Uuid,
) -> Result<bool, sqlx::Error> {
    let prefix = format!("odoo:{conn}:");
    sqlx::query_scalar!(
        r#"WITH f AS (SELECT * FROM wf08_plan_lines($1, $3)),
                l AS (SELECT * FROM dispatch_plan_lines WHERE workspace_id = $1 AND plan_id = $2),
                outp AS (SELECT $4 || 'stock.picking:' || ext_id AS r FROM ext_records
                         WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'delivery'
                           AND raw->>'picking_type_code' = 'outgoing')
           SELECT coalesce((SELECT state = 'sale' FROM ext_records WHERE workspace_id = $1
                              AND read_run_id = $3 AND kind = 'sales_order' LIMIT 1), false)
              AND NOT EXISTS (SELECT 1 FROM ext_records WHERE workspace_id = $1 AND read_run_id = $3
                              AND kind = 'delivery' AND raw->>'picking_type_code' IS DISTINCT FROM 'outgoing')
              AND (SELECT array_agg(r) FROM outp) = ARRAY[(SELECT picking_ref FROM dispatch_plans
                                                           WHERE workspace_id = $1 AND id = $2)]
              AND NOT EXISTS (SELECT 1 FROM f WHERE picked)
              AND (SELECT count(*) FROM f) = (SELECT count(*) FROM l)
              AND NOT EXISTS (
                  SELECT 1 FROM l LEFT JOIN f ON l.move_ref = $4 || 'stock.move:' || f.ext_id
                  WHERE f.ext_id IS NULL OR f.open_qty <> l.open_qty
                     OR f.reserved + f.take <> l.ship_now_qty) AS "same!""#,
        ws,
        plan,
        run,
        prefix,
    )
    .fetch_one(db)
    .await
}

/// After a picking read: every plan line holds at least (`met`) / exactly (`exact`) its
/// "ship now" quantity as reserved.
pub async fn reserved(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
    run: Uuid,
    conn: Uuid,
) -> Result<(bool, bool), sqlx::Error> {
    let prefix = format!("odoo:{conn}:");
    let r = sqlx::query!(
        r#"SELECT coalesce(bool_and(coalesce(f.reserved >= l.ship_now_qty, false)), false) AS "met!",
                  coalesce(bool_and(coalesce(f.reserved = l.ship_now_qty, false)), false) AS "exact!"
           FROM dispatch_plan_lines l
           LEFT JOIN wf08_plan_lines($1, $3) f ON l.move_ref = $4 || 'stock.move:' || f.ext_id
           WHERE l.workspace_id = $1 AND l.plan_id = $2"#,
        ws,
        plan,
        run,
        prefix,
    )
    .fetch_one(db)
    .await?;
    Ok((r.met, r.exact))
}

/// After a split read: the backorder picking (id, name) when the original now holds exactly the
/// "ship now" quantities (lines with nothing now left the original) and one backorder exists.
pub async fn split_done(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
    run: Uuid,
    conn: Uuid,
    picking: &str,
) -> Result<Option<(String, String)>, sqlx::Error> {
    let prefix = format!("odoo:{conn}:");
    Ok(sqlx::query!(
        r#"WITH bo AS (SELECT ext_id, raw->>'name' AS name FROM ext_records
                       WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'delivery'
                         AND raw->'backorder_id'->>0 = $5 ORDER BY ext_id::bigint DESC LIMIT 1)
           SELECT bo.ext_id AS "ext_id!", coalesce(bo.name, bo.ext_id) AS "name!" FROM bo
           WHERE (SELECT coalesce(bool_and(CASE WHEN l.ship_now_qty = 0 THEN f.ext_id IS NULL
                           ELSE coalesce(f.open_qty = l.ship_now_qty AND f.reserved = l.ship_now_qty, false)
                           END), false)
                  FROM dispatch_plan_lines l
                  LEFT JOIN wf08_plan_lines($1, $3) f ON l.move_ref = $4 || 'stock.move:' || f.ext_id
                  WHERE l.workspace_id = $1 AND l.plan_id = $2)"#,
        ws,
        plan,
        run,
        prefix,
        picking,
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.ext_id, r.name)))
}

/// One write step row of an attempt.
#[derive(Debug, Clone)]
pub struct StepRow {
    pub step: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub outcome: Option<String>,
    pub evidence: Option<Value>,
}

/// Steps of an attempt (in write order).
pub async fn steps(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
    attempt: i16,
) -> Result<Vec<StepRow>, sqlx::Error> {
    sqlx::query_as!(
        StepRow,
        "SELECT step, sent_at, outcome, evidence FROM dispatch_write_steps
         WHERE workspace_id = $1 AND execution_id = $2 AND attempt_no = $3
         ORDER BY write_intent_at, id",
        ws,
        execution,
        attempt
    )
    .fetch_all(db)
    .await
}

/// Write intent of one step (committed before the call); `outcome` set at once when known.
pub async fn step_intent(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
    attempt: i16,
    step: &str,
    outcome: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO dispatch_write_steps (workspace_id, execution_id, attempt_no, step, outcome)
         VALUES ($1, $2, $3, $4, $5)",
        ws,
        execution,
        attempt,
        step,
        outcome
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Set a step's `sent_at` / `outcome` / `evidence`, each only while still NULL.
#[allow(clippy::too_many_arguments)]
pub async fn step_result(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
    attempt: i16,
    step: &str,
    sent: bool,
    outcome: Option<&str>,
    evidence: Option<Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_write_steps
         SET sent_at = CASE WHEN $5 AND sent_at IS NULL THEN clock_timestamp() ELSE sent_at END,
             outcome = coalesce(outcome, $6), evidence = coalesce(evidence, $7)
         WHERE workspace_id = $1 AND execution_id = $2 AND attempt_no = $3 AND step = $4",
        ws,
        execution,
        attempt,
        step,
        sent,
        outcome,
        evidence
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Latest attempt number of an execution (0 before the first write intent).
pub async fn attempt_no(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<i16, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT remote_attempts AS "n!" FROM workflow_executions WHERE workspace_id = $1 AND id = $2"#,
        ws,
        execution
    )
    .fetch_one(db)
    .await
}

/// Note text figures (SQL sums, shown as read).
pub async fn note_figures(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
) -> Result<(String, String, Option<String>, String), sqlx::Error> {
    let r = sqlx::query!(
        r#"SELECT trim_scale(coalesce(sum(ship_now_qty), 0))::text AS "now!",
                  trim_scale(coalesce(sum(backorder_qty), 0))::text AS "later!",
                  to_char(max(expected_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS expected,
                  CASE WHEN count(DISTINCT uom_label) = 1 THEN min(uom_label) ELSE 'units' END AS "uom!"
           FROM dispatch_plan_lines WHERE workspace_id = $1 AND plan_id = $2"#,
        ws,
        plan
    )
    .fetch_one(db)
    .await?;
    Ok((r.now, r.later, r.expected, r.uom))
}

/// Plan → `done` with its result, or → `failed` / `superseded`.
pub async fn finish_plan(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
    status: &str,
    result: Option<Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE dispatch_plans SET status = $3, result = coalesce($4, result), updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'executing'",
        ws,
        plan,
        status,
        result
    )
    .execute(db)
    .await?;
    Ok(())
}

/// One page of plans, newest first, with the total.
pub async fn list(
    db: impl PgExecutor<'_> + Copy,
    ws: Uuid,
    pair: Option<Uuid>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<Plan>, i64), sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT d.id, count(*) OVER () AS "total!"
           FROM dispatch_plans d
           WHERE d.workspace_id = $1 AND ($2::uuid IS NULL OR d.pair_id = $2)
             AND ($3::text IS NULL OR d.status = $3)
           ORDER BY d.id DESC LIMIT $4 OFFSET $5"#,
        ws,
        pair,
        status,
        limit,
        offset
    )
    .fetch_all(db)
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    let ids: Vec<Uuid> = rows.into_iter().map(|r| r.id).collect();
    Ok((many(db, ws, &ids).await?, total))
}
