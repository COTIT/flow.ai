//! WF-02 SQL: match runs keyed by an inputs hash, one `INSERT … SELECT` that compares every PO line
//! (all quantity and tolerance math in `numeric`), and the review-case moves that follow a run.
//! Every query filters `workspace_id`.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// A WF-02 pair as the jobs need it.
#[derive(Debug, Clone)]
pub struct Pair {
    pub id: Uuid,
    pub source_connection_id: Uuid,
    pub triad_owner: String,
    pub active: bool,
}

/// The WF-02 pair `pair` of workspace `ws`.
pub async fn pair(db: &PgPool, ws: Uuid, pair: Uuid) -> Result<Option<Pair>, sqlx::Error> {
    sqlx::query_as!(
        Pair,
        r#"SELECT id, source_connection_id,
                  coalesce(config->>'triad_owner', 'odoo') AS "triad_owner!",
                  status = 'active' AS "active!"
           FROM integration_pairs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf02_match'"#,
        ws,
        pair,
    )
    .fetch_optional(db)
    .await
}

/// Active WF-02 pairs whose PO, receipts and bills live in Odoo (D-21) or Zoho Inventory
/// (§12.8); the scan fans out to them.
pub async fn odoo_pairs(db: &PgPool) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    Ok(sqlx::query!(
        "SELECT id, workspace_id FROM integration_pairs
         WHERE status = 'active' AND workflow_key = 'wf02_match'
           AND coalesce(config->>'triad_owner', 'odoo') IN ('odoo', 'zoho_inventory')
         ORDER BY id"
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| (r.workspace_id, r.id))
    .collect())
}

/// `po_ref` text of an Odoo PO (contracts §11.6).
pub fn po_ref(connection_id: Uuid, po_id: i64) -> String {
    format!("odoo:{connection_id}:purchase.order:{po_id}")
}

/// `po_ref` text of a Zoho Inventory PO (contracts §12.8).
pub fn zoho_po_ref(connection_id: Uuid, po_id: &str) -> String {
    format!("zoho_inventory:{connection_id}:purchaseorder:{po_id}")
}

/// POs of `pair` matched in the last 24 hours (the Zoho open-PO rescan skips them, D-Z5).
pub async fn recent_po_refs(db: &PgPool, ws: Uuid, pair: Uuid) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT DISTINCT po_ref FROM match_runs
         WHERE workspace_id = $1 AND pair_id = $2 AND created_at > now() - interval '24 hours'",
        ws,
        pair,
    )
    .fetch_all(db)
    .await
}

/// Open a match run for the records of `read_run`. `None`: a run with the same inputs (records and
/// the pair's tolerances) exists, so nothing is compared again.
pub async fn start(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    po_ref: &str,
    read_run: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status)
           SELECT $1, $2, $3, $4, encode(sha256(convert_to(
               coalesce((SELECT string_agg(concat_ws('|', kind, ext_id, parent_ext_id, item_ref,
                             uom_ref, currency_ref, qty::text, amount::text, state,
                             raw->>'qty_received', raw->>'qty_invoiced', raw->>'move_type',
                             raw->'move_id'->>0, raw->>'quantity_received'), E'\n' ORDER BY kind, ext_id)
                         FROM ext_records WHERE workspace_id = $1 AND read_run_id = $4), '')
               || '#' ||
               coalesce((SELECT string_agg(concat_ws('|', currency_ref, qty_pct::text, qty_abs::text,
                             amount_pct::text, amount_abs_minor::text), E'\n' ORDER BY currency_ref)
                         FROM match_tolerances WHERE workspace_id = $1 AND pair_id = $2), ''),
               'UTF8')), 'hex'), 'running'
           ON CONFLICT (workspace_id, pair_id, po_ref, inputs_hash) DO NOTHING
           RETURNING id"#,
        ws,
        pair,
        po_ref,
        read_run,
    )
    .fetch_optional(tx)
    .await
}

/// Record a read that failed for good: the run is `failed` with the class (Q8), no lines.
pub async fn failed(
    db: &PgPool,
    ws: Uuid,
    pair: Uuid,
    po_ref: &str,
    read_run: Uuid,
    class: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status, error_class)
         VALUES ($1, $2, $3, $4, encode(sha256(convert_to($4::uuid::text, 'UTF8')), 'hex'), 'failed', $5)
         ON CONFLICT (workspace_id, pair_id, po_ref, inputs_hash) DO NOTHING",
        ws,
        pair,
        po_ref,
        read_run,
        class,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Compare every PO line of `read_run` in one statement (PLAN §3.4, contracts §11.6).
/// control = ordered (`purchase` policy) or received (`receive`, and the Odoo fallback, R2-O2);
/// tolerance on a base x = greatest(qty_abs, |x| × qty_pct / 100) (Q4); no row = exact (D-24).
/// Quantities are Odoo's own `product_qty` / `qty_received` / `qty_invoiced`, all in the line UoM.
pub async fn fill_lines(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    read_run: Uuid,
    pair: Uuid,
    connection_id: Uuid,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH pv AS (
               SELECT provider = 'zoho_inventory' AS zoho FROM integration_connections
               WHERE workspace_id = $1 AND id = $5),
           po AS (
               SELECT id, currency_ref, state FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'purchase_order'),
           tol AS (
               SELECT coalesce(max(t.qty_pct), 0) AS pct, coalesce(max(t.qty_abs), 0) AS abs
               FROM po LEFT JOIN match_tolerances t
                 ON t.workspace_id = $1 AND t.pair_id = $4 AND t.currency_ref = po.currency_ref),
           bills AS (
               SELECT id, ext_id, state, raw->>'move_type' AS mt FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'bill'
                 AND state IS DISTINCT FROM 'cancel'),
           bl AS (
               SELECT l.id, l.parent_ext_id AS line, l.amount, l.currency_ref, b.id AS bill_id,
                      b.state AS bstate, b.mt
               FROM ext_records l JOIN bills b ON b.ext_id = l.raw->'move_id'->>0
               WHERE l.workspace_id = $1 AND l.read_run_id = $3 AND l.kind = 'bill_line'),
           rc AS (
               SELECT coalesce(array_agg(id ORDER BY ext_id), '{}') AS ids FROM ext_records
               WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'receipt'),
           l AS (
               -- §12.8 (D-Z3): Zoho reads received from the PO line and bills from its bill lines,
               -- which carry their bill's status and currency; the Odoo branch is unchanged.
               SELECT r.id AS rid, r.ext_id, r.qty AS ordered, pv.zoho,
                      CASE WHEN pv.zoho THEN (r.raw->>'quantity_received')::numeric
                           ELSE (r.raw->>'qty_received')::numeric END AS recv,
                      CASE WHEN pv.zoho THEN coalesce(z.qty, 0)
                           ELSE (r.raw->>'qty_invoiced')::numeric END AS billed,
                      r.amount AS ord_amt, po.currency_ref AS cur, po.id AS po_id, pp.id AS pp_id,
                      CASE WHEN pp.state = 'purchase' THEN 'ordered' ELSE 'received' END AS control,
                      CASE WHEN pv.zoho THEN z.ids ELSE agg.ids END AS bl_ids,
                      coalesce(CASE WHEN pv.zoho THEN z.draft ELSE agg.draft END, false) AS draft,
                      coalesce(CASE WHEN pv.zoho THEN z.cur_diff ELSE agg.cur_diff END, false) AS cur_diff,
                      CASE WHEN pv.zoho THEN z.amt ELSE agg.amt END AS amt
               FROM ext_records r CROSS JOIN po CROSS JOIN pv
               LEFT JOIN ext_records pp ON pp.workspace_id = $1 AND pp.read_run_id = $3
                    AND pp.kind = 'product_policy' AND pp.ext_id = r.item_ref
               LEFT JOIN LATERAL (
                   SELECT array_agg(bl.id ORDER BY bl.id) || array_agg(DISTINCT bl.bill_id) AS ids,
                          bool_or(bl.bstate = 'draft') AS draft,
                          bool_or(bl.currency_ref IS DISTINCT FROM po.currency_ref) AS cur_diff,
                          sum(CASE WHEN bl.mt = 'in_refund' THEN -bl.amount ELSE bl.amount END) AS amt
                   FROM bl WHERE bl.line = r.ext_id) agg ON true
               LEFT JOIN LATERAL (
                   SELECT array_agg(b.id ORDER BY b.id) AS ids, bool_or(b.state = 'draft') AS draft,
                          bool_or(b.currency_ref IS DISTINCT FROM po.currency_ref) AS cur_diff,
                          sum(b.amount) AS amt, sum(b.qty) AS qty
                   FROM ext_records b
                   WHERE pv.zoho AND b.workspace_id = $1 AND b.read_run_id = $3
                     AND b.kind = 'bill_line' AND b.parent_ext_id = r.ext_id
                     AND lower(coalesce(b.state, '')) <> 'void') z ON true
               WHERE r.workspace_id = $1 AND r.read_run_id = $3 AND r.kind = 'purchase_order_line'
                 AND po.state IS DISTINCT FROM 'cancel'),
           c AS (
               SELECT l.*, CASE l.control WHEN 'ordered' THEN l.ordered ELSE l.recv END AS ctl FROM l),
           x AS (
               SELECT c.*, greatest(tol.abs, abs(c.ordered) * tol.pct / 100) AS t_ord,
                      greatest(tol.abs, abs(c.ctl) * tol.pct / 100) AS t_ctl
               FROM c CROSS JOIN tol),
           y AS (
               SELECT x.*, array_remove(ARRAY[
                          CASE WHEN x.cur_diff THEN 'currency_mismatch' END,
                          CASE WHEN x.recv > x.ordered + x.t_ord THEN 'over_received' END,
                          CASE WHEN x.billed > x.ctl + x.t_ctl THEN 'over_billed' END]::text[], NULL) AS reasons
               FROM x)
           INSERT INTO match_lines (workspace_id, run_id, po_line_ref, ordered_qty, received_qty,
               billed_qty, ordered_amount, billed_amount, currency_ref, control, result, reasons,
               draft_billed, record_ids)
           SELECT $1, $2, CASE WHEN y.zoho
                              THEN 'zoho_inventory:' || $5::uuid::text || ':purchaseorder.line:' || y.ext_id
                              ELSE 'odoo:' || $5::uuid::text || ':purchase.order.line:' || y.ext_id END,
                  y.ordered, y.recv, y.billed, y.ord_amt,
                  CASE WHEN y.cur_diff THEN NULL ELSE y.amt END, y.cur, y.control,
                  CASE WHEN cardinality(y.reasons) > 0 THEN 'mismatch'
                       WHEN y.control = 'received' AND y.recv < y.ordered - y.t_ord THEN 'awaiting_receipt'
                       WHEN y.billed < y.ctl - y.t_ctl THEN 'awaiting_bill'
                       WHEN y.billed = y.ctl AND (y.control = 'ordered' OR y.recv = y.ordered) THEN 'matched'
                       ELSE 'within_tolerance' END,
                  y.reasons, y.draft,
                  array_remove(ARRAY[y.po_id, y.rid, y.pp_id], NULL) || (SELECT ids FROM rc)
                      || coalesce(y.bl_ids, '{}')
           FROM y"#,
        ws,
        run,
        read_run,
        pair,
        connection_id,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Mark the run `done`, then move its cases: open one per mismatch reason (refresh an open one),
/// verify cases whose line now matches, supersede cases whose PO is cancelled or line gone.
pub async fn close(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    run: Uuid,
    read_run: Uuid,
    po_ref: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE match_runs SET status = 'done', updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        run,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason,
               read_run_id, evidence)
           SELECT $1, 'wf02_match', $2, ml.po_line_ref, r.reason, $4,
                  jsonb_build_object('record_ids', to_jsonb(ml.record_ids), 'summary',
                      CASE r.reason
                          WHEN 'currency_mismatch'
                              THEN 'A bill for this line is in another currency than the order.'
                          ELSE format('Ordered %s, received %s, billed %s.',
                              trim_scale(ml.ordered_qty), trim_scale(ml.received_qty),
                              trim_scale(ml.billed_qty)) END)
           FROM match_lines ml CROSS JOIN LATERAL unnest(ml.reasons) AS r (reason)
           WHERE ml.workspace_id = $1 AND ml.run_id = $3 AND ml.result = 'mismatch'
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction')
           DO UPDATE SET read_run_id = EXCLUDED.read_run_id, evidence = EXCLUDED.evidence,
                         updated_at = now()"#,
        ws,
        pair,
        run,
        read_run,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"WITH moved AS (
               UPDATE review_cases rc SET status = 'resolved_verified', read_run_id = $4, updated_at = now()
               FROM match_lines ml
               WHERE rc.workspace_id = $1 AND rc.pair_id = $2 AND rc.workflow_key = 'wf02_match'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND ml.workspace_id = $1 AND ml.run_id = $3 AND ml.po_line_ref = rc.subject_ref
                 AND ml.result IN ('matched', 'within_tolerance')
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM moved"#,
        ws,
        pair,
        run,
        read_run,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"WITH moved AS (
               UPDATE review_cases rc SET status = 'superseded', read_run_id = $4, updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.pair_id = $2 AND rc.workflow_key = 'wf02_match'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND rc.subject_ref IN (
                     SELECT ml.po_line_ref FROM match_lines ml
                     JOIN match_runs mr ON mr.workspace_id = ml.workspace_id AND mr.id = ml.run_id
                     WHERE mr.workspace_id = $1 AND mr.pair_id = $2 AND mr.po_ref = $5)
                 AND rc.subject_ref NOT IN (
                     SELECT po_line_ref FROM match_lines WHERE workspace_id = $1 AND run_id = $3)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'supersede', 'system' FROM moved"#,
        ws,
        pair,
        run,
        read_run,
        po_ref,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
