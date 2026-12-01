//! WF-04 SQL: pair setup, checks, one `INSERT … SELECT` comparing on-hand stock per mapped item
//! and scope (sum, difference, threshold and freshness in `numeric`), and the review-case moves
//! that follow a check. Every query filters `workspace_id`.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// A WF-04 pair as the job needs it.
#[derive(Debug, Clone)]
pub struct Pair {
    pub id: Uuid,
    pub source_connection_id: Uuid,
    pub target_connection_id: Uuid,
    pub freshness_minutes: i32,
}

/// One explicit location mapping.
#[derive(Debug, Clone)]
pub struct Scope {
    pub odoo_location_ids: Vec<String>,
    pub netsuite_location_id: String,
}

/// One product mapping: Odoo `product.product` id → NetSuite `inventoryItem` id.
#[derive(Debug, Clone)]
pub struct Item {
    pub source_id: String,
    pub target_id: String,
}

/// What a check compares.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    pub scopes: Vec<Scope>,
    pub items: Vec<Item>,
}

/// The WF-04 pair `pair` of workspace `ws`.
pub async fn pair(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Pair>, sqlx::Error> {
    sqlx::query_as!(
        Pair,
        r#"SELECT id, source_connection_id, target_connection_id,
                  coalesce((config->>'stock_freshness_minutes')::int, 60) AS "freshness_minutes!"
           FROM integration_pairs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf04_stock'"#,
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// Active WF-04 pairs `(workspace, pair, netsuite connection)`; the hourly run fans out to them.
pub async fn active_pairs(db: &PgPool) -> Result<Vec<(Uuid, Uuid, Uuid)>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT workspace_id, id, target_connection_id FROM integration_pairs
         WHERE status = 'active' AND workflow_key = 'wf04_stock' ORDER BY id"
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.workspace_id, r.id, r.target_connection_id))
    .collect())
}

/// Scopes and product mappings of the pair.
pub async fn setup(db: &PgPool, ws: Uuid, pair: Uuid) -> Result<Setup, sqlx::Error> {
    let scopes = sqlx::query_as!(
        Scope,
        "SELECT odoo_location_ids, netsuite_location_id FROM stock_location_scopes
         WHERE workspace_id = $1 AND pair_id = $2 ORDER BY netsuite_location_id",
        ws,
        pair,
    )
    .fetch_all(db)
    .await?;
    let items = sqlx::query_as!(
        Item,
        "SELECT source_id, target_id FROM integration_mappings
         WHERE workspace_id = $1 AND pair_id = $2 AND entity = 'product' ORDER BY source_id",
        ws,
        pair,
    )
    .fetch_all(db)
    .await?;
    Ok(Setup { scopes, items })
}

/// The pair's oldest `running` check, else a new one (a check queued by the run-now route, or one
/// left by a job that stopped, is finished by the next job).
pub async fn open_check(db: &PgPool, ws: Uuid, pair: &Pair) -> Result<Uuid, sqlx::Error> {
    let mut tx = db.begin().await?;
    lock_pair(&mut tx, ws, pair.id).await?;
    let id = match running(&mut *tx, ws, pair.id).await? {
        Some(id) => id,
        None => insert_check(&mut tx, ws, pair.id, pair.freshness_minutes).await?,
    };
    tx.commit().await?;
    Ok(id)
}

/// Serialise check creation per pair.
pub async fn lock_pair(tx: &mut PgConnection, ws: Uuid, pair: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT id FROM integration_pairs WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        ws,
        pair,
    )
    .fetch_optional(tx)
    .await?;
    Ok(())
}

/// The pair's oldest `running` check.
pub async fn running(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM stock_checks WHERE workspace_id = $1 AND pair_id = $2 AND status = 'running'
         ORDER BY created_at, id LIMIT 1",
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// A new `running` check (D-41: `on_hand`).
pub async fn insert_check(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    freshness: i32,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO stock_checks (workspace_id, pair_id, freshness_minutes) VALUES ($1, $2, $3)
         RETURNING id",
        ws,
        pair,
        freshness,
    )
    .fetch_one(tx)
    .await
}

/// Attach the read runs the check compares.
pub async fn set_runs(
    db: &PgPool,
    ws: Uuid,
    check: Uuid,
    odoo: Uuid,
    netsuite: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE stock_checks SET odoo_read_run_id = $3, netsuite_read_run_id = $4, updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        check,
        odoo,
        netsuite,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// A read failed for good: the check is `failed` with the class, no lines.
pub async fn failed(db: &PgPool, ws: Uuid, check: Uuid, class: &str) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE stock_checks SET status = 'failed', error_class = $3, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'running'",
        ws,
        check,
        class,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Compare every (product mapping × scope) of the pair in one statement (PLAN §5.2, §11.8).
/// Odoo on hand = Σ `stock.quant.quantity` over the scope's exact locations with usage
/// `internal` (R2-O5). Order: `unit_unmapped` (product's Odoo unit has no `uom` mapping, L9),
/// `stale` (either side read longer ago than the freshness window), `not_expected_equal` (D-42),
/// `discrepancy` + `item_not_found` (target item gone), `qty_unknown` (Zoho stock `""` or no
/// location row, §12.10), then `equal` / `within_threshold`
/// (|diff| ≤ pair `stock_threshold`, D-43) / `discrepancy`.
pub async fn fill_lines(
    db: &PgPool,
    ws: Uuid,
    check: Uuid,
    pair: Uuid,
    odoo_run: Uuid,
    netsuite_run: Uuid,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH ck AS (
               SELECT freshness_minutes AS f FROM stock_checks WHERE workspace_id = $1 AND id = $2),
           thr AS (
               SELECT coalesce((config->>'stock_threshold')::numeric, 0) AS t FROM integration_pairs
               WHERE workspace_id = $1 AND id = $3),
           m AS (
               SELECT id, source_id, target_id FROM integration_mappings
               WHERE workspace_id = $1 AND pair_id = $3 AND entity = 'product'),
           s AS (
               SELECT id, odoo_location_ids, netsuite_location_id, expected_equal FROM stock_location_scopes
               WHERE workspace_id = $1 AND pair_id = $3),
           base AS (
               SELECT m.id AS mid, s.id AS sid, s.expected_equal, pp.id AS pp_id, pp.uom_ref,
                      pp.fetched_at AS ofa, n.id AS n_id, n.qty AS n_qty, n.fetched_at AS nfa,
                      n.state IS NOT DISTINCT FROM 'unknown' AS n_unknown,
                      EXISTS (SELECT 1 FROM integration_mappings u WHERE u.workspace_id = $1
                              AND u.pair_id = $3 AND u.entity = 'uom' AND u.source_id = pp.uom_ref) AS unit_ok,
                      q.qty AS o_qty, coalesce(q.ids, '{}') AS q_ids
               FROM m CROSS JOIN s
               LEFT JOIN ext_records pp ON pp.workspace_id = $1 AND pp.read_run_id = $4
                    AND pp.kind = 'product_policy' AND pp.ext_id = m.source_id
               LEFT JOIN ext_records n ON n.workspace_id = $1 AND n.read_run_id = $5
                    AND n.kind = 'inventory_location' AND n.item_ref = m.target_id
                    AND n.location_ref = s.netsuite_location_id
               LEFT JOIN LATERAL (
                   SELECT sum(r.qty) AS qty, array_agg(r.id ORDER BY r.id) AS ids
                   FROM ext_records r
                   JOIN ext_records l ON l.workspace_id = $1 AND l.read_run_id = $4
                        AND l.kind = 'stock_location' AND l.ext_id = r.location_ref AND l.state = 'internal'
                   WHERE r.workspace_id = $1 AND r.read_run_id = $4 AND r.kind = 'stock_quant'
                     AND r.item_ref = m.source_id AND r.location_ref = ANY (s.odoo_location_ids)) q ON true),
           v AS (
               SELECT b.*, CASE WHEN b.pp_id IS NULL THEN NULL ELSE coalesce(b.o_qty, 0) END AS oq,
                      CASE WHEN b.n_id IS NULL OR b.n_unknown THEN NULL ELSE coalesce(b.n_qty, 0) END AS nq
               FROM base b),
           r AS (
               SELECT v.*, v.oq - v.nq AS diff,
                      CASE WHEN v.pp_id IS NULL OR v.uom_ref IS NULL OR NOT v.unit_ok THEN 'unit_unmapped'
                           WHEN v.ofa < now() - make_interval(mins => ck.f)
                             OR v.nfa < now() - make_interval(mins => ck.f) THEN 'stale'
                           WHEN NOT v.expected_equal THEN 'not_expected_equal'
                           WHEN v.n_id IS NULL THEN 'discrepancy'
                           WHEN v.n_unknown THEN 'qty_unknown'
                           WHEN v.oq = v.nq THEN 'equal'
                           WHEN abs(v.oq - v.nq) <= thr.t THEN 'within_threshold'
                           ELSE 'discrepancy' END AS result
               FROM v CROSS JOIN ck CROSS JOIN thr)
           INSERT INTO stock_check_lines (workspace_id, check_id, item_map_id, scope_id, odoo_qty,
               netsuite_qty, diff, odoo_fetched_at, netsuite_fetched_at, result, reasons, record_ids)
           SELECT $1, $2, r.mid, r.sid, r.oq, r.nq, r.diff, r.ofa, r.nfa, r.result,
                  CASE WHEN r.result = 'discrepancy' AND r.n_id IS NULL
                       THEN ARRAY['item_not_found'] ELSE '{}' END,
                  r.q_ids || array_remove(ARRAY[r.n_id, r.pp_id], NULL)
           FROM r"#,
        ws,
        check,
        pair,
        odoo_run,
        netsuite_run,
    )
    .execute(db)
    .await?
    .rows_affected())
}

/// Discrepancy lines whose recent moves explain them: `(Odoo product id, scope Odoo locations)`.
pub async fn discrepancies(
    db: &PgPool,
    ws: Uuid,
    check: Uuid,
    limit: i64,
) -> Result<Vec<(String, Vec<String>)>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT m.source_id, s.odoo_location_ids
         FROM stock_check_lines l
         JOIN integration_mappings m ON m.workspace_id = l.workspace_id AND m.id = l.item_map_id
         JOIN stock_location_scopes s ON s.workspace_id = l.workspace_id AND s.id = l.scope_id
         WHERE l.workspace_id = $1 AND l.check_id = $2 AND l.result = 'discrepancy'
         ORDER BY l.id LIMIT $3",
        ws,
        check,
        limit,
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.source_id, r.odoo_location_ids))
    .collect())
}

/// Mark the check `done`, then move its cases: open (or refresh) one per discrepancy, verify
/// cases whose line is now `equal`/`within_threshold`, supersede cases whose scope or mapping is
/// gone (no line in this check).
pub async fn close(
    tx: &mut PgConnection,
    ws: Uuid,
    check: Uuid,
    pair: Uuid,
    odoo_run: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE stock_checks SET status = 'done', updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        check,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason,
               read_run_id, evidence)
           SELECT $1, 'wf04_stock', $3, 'stock:' || l.scope_id || ':' || l.item_map_id,
                  'stock_discrepancy', $4,
                  jsonb_build_object('record_ids', to_jsonb(l.record_ids || coalesce(mv.ids, '{}')),
                      'summary', CASE WHEN 'item_not_found' = ANY (l.reasons)
                          THEN format('The mapped %s item was not found.', tn.name)
                          ELSE format('On hand: Odoo %s, %s %s.', trim_scale(l.odoo_qty), tn.name,
                              trim_scale(l.netsuite_qty)) END)
           FROM stock_check_lines l
           CROSS JOIN (SELECT CASE c.provider WHEN 'zoho_inventory' THEN 'Zoho' ELSE 'NetSuite' END AS name
                       FROM integration_pairs p JOIN integration_connections c
                         ON c.workspace_id = p.workspace_id AND c.id = p.target_connection_id
                       WHERE p.workspace_id = $1 AND p.id = $3) tn
           JOIN integration_mappings m ON m.workspace_id = l.workspace_id AND m.id = l.item_map_id
           JOIN stock_location_scopes s ON s.workspace_id = l.workspace_id AND s.id = l.scope_id
           LEFT JOIN LATERAL (
               SELECT array_agg(x.id ORDER BY x.at DESC, x.id DESC) AS ids FROM (
                   SELECT r.id, r.event_at AS at FROM ext_records r
                   WHERE r.workspace_id = $1 AND r.read_run_id = $4 AND r.kind = 'stock_move_line'
                     AND r.item_ref = m.source_id
                     AND (r.location_ref = ANY (s.odoo_location_ids)
                          OR r.raw->'location_dest_id'->>0 = ANY (s.odoo_location_ids))
                   ORDER BY r.event_at DESC, r.id DESC LIMIT 20) x) mv ON true
           WHERE l.workspace_id = $1 AND l.check_id = $2 AND l.result = 'discrepancy'
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction')
           DO UPDATE SET read_run_id = EXCLUDED.read_run_id, evidence = EXCLUDED.evidence,
                         updated_at = now()"#,
        ws,
        check,
        pair,
        odoo_run,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"WITH moved AS (
               UPDATE review_cases rc SET status = 'resolved_verified', read_run_id = $4, updated_at = now()
               FROM stock_check_lines l
               WHERE rc.workspace_id = $1 AND rc.pair_id = $3 AND rc.workflow_key = 'wf04_stock'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND l.workspace_id = $1 AND l.check_id = $2
                 AND rc.subject_ref = 'stock:' || l.scope_id || ':' || l.item_map_id
                 AND l.result IN ('equal', 'within_threshold')
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM moved"#,
        ws,
        check,
        pair,
        odoo_run,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"WITH moved AS (
               UPDATE review_cases rc SET status = 'superseded', read_run_id = $4, updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.pair_id = $3 AND rc.workflow_key = 'wf04_stock'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND NOT EXISTS (
                     SELECT 1 FROM stock_check_lines l
                     WHERE l.workspace_id = $1 AND l.check_id = $2
                       AND rc.subject_ref = 'stock:' || l.scope_id || ':' || l.item_map_id)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'supersede', 'system' FROM moved"#,
        ws,
        check,
        pair,
        odoo_run,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
