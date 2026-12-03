//! SQL for WF-22: the proposal built from the invoice as read (quantities, credit amounts
//! and totals are numeric, computed here), the two steps, the approval request, the step
//! dependency (credit only after a verified receipt) and the status roll-up. Every query filters
//! by workspace.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// A group entity with its connection.
pub struct EntityRow {
    pub id: Uuid,
    pub status: String,
    pub scope_ref: String,
    pub connection_id: Uuid,
    pub provider: String,
    pub connection_status: String,
}

/// Entities of `ws` among `ids` (others are left out).
pub async fn entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<EntityRow>, sqlx::Error> {
    sqlx::query_as!(
        EntityRow,
        "SELECT e.id, e.status, e.scope_ref, e.connection_id, c.provider,
                c.status AS connection_status
         FROM group_entities e
         JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
         WHERE e.workspace_id = $1 AND e.id = ANY($2)",
        ws,
        ids,
    )
    .fetch_all(db)
    .await
}

/// What the invoice in read run `run` allows for the requested lines.
pub struct Built {
    pub invoice_ext_id: String,
    pub invoice_label: String,
    pub customer_ext_id: Option<String>,
    pub stock_partner_ext_id: Option<String>,
    pub currency_ref: Option<String>,
    pub currency_decimals: i16,
    /// Credit total: Σ line amounts.
    pub amount: Decimal,
    pub lines: Value,
    /// Positions (1-based) of requested lines the invoice does not hold / holds more than once.
    pub unknown: Vec<i32>,
    pub ambiguous: Vec<i32>,
    /// Positions asking for more than invoiced minus already returned, or naming a line twice.
    pub over: Vec<i32>,
    pub twice: Vec<i32>,
    pub reasons: Vec<String>,
}

/// Build the proposal body in SQL. A requested line names an invoice line by id, else (when no
/// line has that id) by its item id or text, case-insensitive. Per line: `amount` = returned
/// quantity × invoiced unit price (as read; else line total ÷ invoiced quantity), rounded half
/// away from zero to the currency's decimals; the quantity left = invoiced − quantities in other returns of this invoice that are
/// waiting, running or done. The stock ERP's item id comes from the confirmed Y2 item links (the
/// same id when both entities share a connection). None when the run holds no invoice.
#[allow(clippy::too_many_arguments)]
pub async fn build(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    refs: &[String],
    qtys: &[Decimal],
    sale: Uuid,
    stock: Uuid,
    same_connection: bool,
) -> Result<Option<Built>, sqlx::Error> {
    sqlx::query_as!(
        Built,
        r#"WITH h AS (
               SELECT r.ext_id, r.parent_ext_id AS customer, r.currency_ref,
                      coalesce((r.raw->>'decimals')::smallint, 2::smallint) AS dec,
                      coalesce(nullif(r.raw->>'name', ''), r.ext_id) AS label
               FROM ext_records r
               WHERE r.workspace_id = $1 AND r.read_run_id = $2 AND r.kind = 'invoice'
               ORDER BY r.id LIMIT 1),
           il AS (
               SELECT r.ext_id, r.item_ref, r.uom_ref, r.raw->>'label' AS label,
                      abs(r.qty) AS invoiced,
                      CASE WHEN r.raw->>'price_unit' ~ '^[0-9]+(\.[0-9]+)?$'
                           THEN (r.raw->>'price_unit')::numeric
                           WHEN abs(r.qty) > 0 THEN abs(r.amount) / abs(r.qty) END AS unit
               FROM ext_records r, h
               WHERE r.workspace_id = $1 AND r.read_run_id = $2 AND r.kind = 'invoice_line'
                 AND r.parent_ext_id = h.ext_id AND r.item_ref IS NOT NULL),
           q AS (SELECT * FROM unnest($3::text[], $4::numeric[]) WITH ORDINALITY AS q (ref, qty, n)),
           m AS (
               SELECT q.n, q.qty, il.*, count(il.ext_id) OVER (PARTITION BY q.n) AS hits
               FROM q LEFT JOIN il ON il.ext_id = q.ref
                    OR (NOT EXISTS (SELECT 1 FROM il x WHERE x.ext_id = q.ref)
                        AND lower(q.ref) IN (lower(il.item_ref), lower(il.label)))),
           l AS (
               SELECT m.*, h.dec,
                      count(*) OVER (PARTITION BY m.ext_id) AS uses,
                      m.invoiced - coalesce((
                          SELECT sum((x->>'qty')::numeric)
                          FROM return_proposals p, jsonb_array_elements(p.lines) x
                          WHERE p.workspace_id = $1 AND p.sale_entity_id = $5
                            AND p.invoice_ext_id = h.ext_id
                            AND p.status IN ('pending_approval', 'approved', 'executing', 'done',
                                             'partially_done')
                            AND x->>'invoice_line_ext_id' = m.ext_id), 0) AS left_qty,
                      CASE WHEN $7 THEN m.item_ref ELSE (
                          SELECT b.ext_id
                          FROM group_party_links a
                          JOIN group_party_links b ON b.workspace_id = a.workspace_id
                               AND b.party_id = a.party_id AND b.kind = 'item'
                               AND b.entity_id = $6 AND b.status = 'confirmed'
                          WHERE a.workspace_id = $1 AND a.kind = 'item' AND a.entity_id = $5
                            AND a.status = 'confirmed' AND a.ext_id = m.item_ref
                          ORDER BY b.id LIMIT 1) END AS item_t
               FROM m, h WHERE m.hits = 1),
           priced AS (
               SELECT l.*, coalesce(round(l.qty * l.unit, l.dec), 0) AS amount FROM l),
           partner AS (
               SELECT partner_ext_id FROM group_entity_counterparties
               WHERE workspace_id = $1 AND entity_id = $6 AND counterparty_entity_id = $5)
           SELECT h.ext_id AS "invoice_ext_id!", h.label AS "invoice_label!",
                  h.customer AS customer_ext_id,
                  (SELECT partner_ext_id FROM partner) AS stock_partner_ext_id,
                  h.currency_ref, h.dec AS "currency_decimals!",
                  coalesce((SELECT sum(amount) FROM priced), 0) AS "amount!",
                  coalesce((SELECT jsonb_agg(jsonb_build_object(
                                'invoice_line_ext_id', ext_id,
                                'item', jsonb_build_object('source_id', item_ref,
                                                           'target_id', item_t, 'label', label),
                                'uom', uom_ref, 'qty', qty::text, 'invoiced_qty', invoiced::text,
                                'price_unit', unit::text,
                                'amount', amount::text) ORDER BY n)
                            FROM priced), '[]') AS "lines!",
                  coalesce((SELECT array_agg(DISTINCT n::int) FROM m WHERE hits = 0), '{}') AS "unknown!",
                  coalesce((SELECT array_agg(DISTINCT n::int) FROM m WHERE hits > 1), '{}') AS "ambiguous!",
                  coalesce((SELECT array_agg(n::int) FROM l
                            WHERE invoiced IS NULL OR qty > left_qty), '{}') AS "over!",
                  coalesce((SELECT array_agg(n::int) FROM l WHERE uses > 1), '{}') AS "twice!",
                  coalesce((SELECT array_agg(DISTINCT 'unmapped:item:' || item_ref) FROM l
                            WHERE item_t IS NULL), '{}')
                      || CASE WHEN EXISTS (SELECT 1 FROM partner) THEN '{}'::text[]
                              ELSE ARRAY['counterparty_not_set'] END AS "reasons!"
           FROM h"#,
        ws,
        run,
        refs,
        qtys,
        sale,
        stock,
        same_connection,
    )
    .fetch_optional(db)
    .await
}

/// A draft or blocked return of the same invoice gives way to the new one. False when a return of
/// this invoice is waiting for approval or running (one open return per invoice).
pub async fn supersede(
    db: &mut PgConnection,
    ws: Uuid,
    sale: Uuid,
    invoice: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query!(
        "UPDATE return_proposals SET status = 'superseded', updated_at = now()
         WHERE workspace_id = $1 AND sale_entity_id = $2 AND invoice_ext_id = $3
           AND status IN ('draft', 'blocked')",
        ws,
        sale,
        invoice,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query_scalar!(
        r#"SELECT NOT EXISTS (SELECT 1 FROM return_proposals
                              WHERE workspace_id = $1 AND sale_entity_id = $2 AND invoice_ext_id = $3
                                AND status IN ('pending_approval', 'approved', 'executing')) AS "x!""#,
        ws,
        sale,
        invoice,
    )
    .fetch_one(&mut *db)
    .await
}

/// A new proposal.
pub struct New<'a> {
    pub sale: Uuid,
    pub stock: Uuid,
    pub run: Uuid,
    pub built: &'a Built,
    pub customer: &'a str,
    pub currency: &'a str,
    pub reasons: &'a [String],
    pub user: Uuid,
}

/// The proposal (`blocked` when there are reasons) and its two steps: the receipt `pending` in the
/// stock entity, the credit note `waiting` in the selling entity.
pub async fn insert(db: impl PgExecutor<'_>, ws: Uuid, n: &New<'_>) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"WITH p AS (
               INSERT INTO return_proposals (workspace_id, sale_entity_id, stock_entity_id,
                   invoice_ext_id, invoice_label, customer_ext_id, stock_partner_ext_id,
                   source_read_run_id, lines, currency_ref, currency_decimals, amount, status,
                   blocked_reasons, requested_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
                   CASE WHEN cardinality($13::text[]) > 0 THEN 'blocked' ELSE 'draft' END, $13, $14)
               RETURNING id),
           s AS (
               INSERT INTO return_proposal_steps (workspace_id, proposal_id, step, entity_id, status)
               SELECT $1, p.id, v.step, v.entity, v.status
               FROM p, (VALUES ('return_receipt', $3::uuid, 'pending'),
                               ('credit_note', $2::uuid, 'waiting')) v (step, entity, status))
           SELECT id AS "id!" FROM p"#,
        ws,
        n.sale,
        n.stock,
        n.built.invoice_ext_id,
        n.built.invoice_label,
        n.customer,
        n.built.stock_partner_ext_id,
        n.run,
        n.built.lines,
        n.currency,
        n.built.currency_decimals,
        n.built.amount,
        n.reasons,
        n.user,
    )
    .fetch_one(db)
    .await
}

/// One proposal row.
pub struct ProposalRow {
    pub id: Uuid,
    pub sale_entity_id: Uuid,
    pub sale_entity_label: String,
    pub stock_entity_id: Uuid,
    pub stock_entity_label: String,
    pub invoice_ext_id: String,
    pub invoice_label: String,
    pub lines: Value,
    pub currency_ref: String,
    pub amount: String,
    pub status: String,
    pub blocked_reasons: Vec<String>,
    pub approval_request_id: Option<Uuid>,
    pub requested_by: Uuid,
    pub requester_name: String,
    pub as_of: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub total: i64,
}

/// One page newest first, or one proposal (`id`).
pub async fn page(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Option<Uuid>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ProposalRow>, sqlx::Error> {
    sqlx::query_as!(
        ProposalRow,
        r#"SELECT p.id, p.sale_entity_id, se.legal_name AS sale_entity_label, p.stock_entity_id,
                  st.legal_name AS stock_entity_label, p.invoice_ext_id, p.invoice_label, p.lines,
                  p.currency_ref, p.amount::text AS "amount!", p.status, p.blocked_reasons,
                  p.approval_request_id, p.requested_by,
                  u.first_name || ' ' || u.last_name AS "requester_name!",
                  rr.finished_at AS as_of, p.created_at, p.updated_at,
                  count(*) OVER () AS "total!"
           FROM return_proposals p
           JOIN users u ON u.id = p.requested_by
           JOIN group_entities se ON se.workspace_id = p.workspace_id AND se.id = p.sale_entity_id
           JOIN group_entities st ON st.workspace_id = p.workspace_id AND st.id = p.stock_entity_id
           JOIN ext_read_runs rr ON rr.workspace_id = p.workspace_id AND rr.id = p.source_read_run_id
           WHERE p.workspace_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
             AND ($3::text IS NULL OR p.status = $3)
           ORDER BY p.id DESC LIMIT $4 OFFSET $5"#,
        ws,
        id,
        status,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// One step with its entity, provider and execution summary.
pub struct StepRow {
    pub proposal_id: Uuid,
    pub step: String,
    pub entity_id: Uuid,
    pub entity_label: String,
    pub provider: String,
    pub status: String,
    pub result_ext_id: Option<String>,
    pub execution_id: Option<Uuid>,
    pub execution_status: Option<String>,
    pub execution_phase: Option<String>,
    pub execution_reason: Option<String>,
    pub execution_resolution: Option<String>,
    pub execution_error_class: Option<String>,
    pub execution_error_detail: Option<String>,
    pub execution_target_ref: Option<String>,
    pub execution_updated_at: Option<DateTime<Utc>>,
}

/// Steps of `proposals`, receipt first (one indexed read for a page).
pub async fn steps(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposals: &[Uuid],
) -> Result<Vec<StepRow>, sqlx::Error> {
    sqlx::query_as!(
        StepRow,
        r#"SELECT s.proposal_id, s.step, s.entity_id, g.legal_name AS entity_label, c.provider,
                  s.status, s.result_ext_id, s.execution_id,
                  e.status AS "execution_status?", e.phase AS "execution_phase?",
                  e.reason AS "execution_reason?", e.resolution AS "execution_resolution?",
                  e.error_class AS "execution_error_class?",
                  e.error_detail AS "execution_error_detail?",
                  e.target_ref AS "execution_target_ref?", e.updated_at AS "execution_updated_at?"
           FROM return_proposal_steps s
           JOIN group_entities g ON g.workspace_id = s.workspace_id AND g.id = s.entity_id
           JOIN integration_connections c ON c.workspace_id = g.workspace_id AND c.id = g.connection_id
           LEFT JOIN workflow_executions e ON e.workspace_id = s.workspace_id AND e.id = s.execution_id
           WHERE s.workspace_id = $1 AND s.proposal_id = ANY($2)
           ORDER BY s.proposal_id, s.step DESC"#,
        ws,
        proposals,
    )
    .fetch_all(db)
    .await
}

/// Status of proposal `id`, row-locked (submit).
pub async fn lock(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT status FROM return_proposals WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Submit: the approval request (no pair) with a snapshot of the proposal, the fingerprint and the
/// amount in minor units computed in SQL; the proposal moves to `pending_approval`. None when a
/// live request for the proposal already exists.
pub async fn submit(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"WITH s AS (
               SELECT p.amount, p.currency_ref, p.currency_decimals,
                      jsonb_build_object('v', 1, 'proposal', jsonb_build_object(
                          'id', p.id, 'sale_entity_id', p.sale_entity_id,
                          'sale_entity_label', se.legal_name,
                          'stock_entity_id', p.stock_entity_id, 'stock_entity_label', st.legal_name,
                          'invoice_ext_id', p.invoice_ext_id, 'invoice_label', p.invoice_label,
                          'lines', p.lines, 'currency_ref', p.currency_ref,
                          'amount', p.amount::text)) AS snapshot
               FROM return_proposals p
               JOIN group_entities se ON se.workspace_id = p.workspace_id AND se.id = p.sale_entity_id
               JOIN group_entities st ON st.workspace_id = p.workspace_id AND st.id = p.stock_entity_id
               WHERE p.workspace_id = $1 AND p.id = $2),
           r AS (
               INSERT INTO approval_requests (workspace_id, workflow_key, subject_ref, revision,
                   fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                   required_permission, requester_user_id, status)
               SELECT $1, 'wf22_return', 'wf22:' || $2::text, 1,
                   encode(sha256(convert_to(s.snapshot::text, 'UTF8')), 'hex'), s.snapshot,
                   round(s.amount * power(10::numeric, s.currency_decimals))::bigint,
                   s.currency_ref, s.currency_decimals, 'integration.approve', $3, 'pending'
               FROM s
               ON CONFLICT DO NOTHING
               RETURNING id)
           UPDATE return_proposals p SET status = 'pending_approval', approval_request_id = r.id,
               updated_at = now()
           FROM r WHERE p.workspace_id = $1 AND p.id = $2
           RETURNING r.id"#,
        ws,
        id,
        user,
    )
    .fetch_optional(db)
    .await
}

/// Stock entity of the pending receipt behind `request` (the one execution an approve starts).
pub async fn receipt_entity(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    request: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT s.entity_id FROM return_proposal_steps s
         JOIN return_proposals p ON p.workspace_id = s.workspace_id AND p.id = s.proposal_id
         WHERE s.workspace_id = $1 AND p.approval_request_id = $2 AND s.step = 'return_receipt'
           AND s.status = 'pending'",
        ws,
        request,
    )
    .fetch_optional(db)
    .await
}

/// Approve: the receipt step gets `execution` and runs; the proposal is `executing`. The credit
/// step stays `waiting` without an execution.
pub async fn start_receipt(
    db: &mut PgConnection,
    ws: Uuid,
    request: Uuid,
    execution: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE return_proposal_steps s SET execution_id = $3, status = 'executing', updated_at = now()
         FROM return_proposals p
         WHERE s.workspace_id = $1 AND p.workspace_id = $1 AND p.id = s.proposal_id
           AND p.approval_request_id = $2 AND s.step = 'return_receipt' AND s.status = 'pending'",
        ws,
        request,
        execution,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE return_proposals SET status = 'executing', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request,
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// A retried execution re-opens its own step only (a skipped credit note stays skipped).
pub async fn restart_step(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE return_proposal_steps SET status = 'executing', updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 AND status = 'failed'",
        ws,
        execution,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Roll-up (contracts §16.10). Steps follow their executions (live → `executing`, stopped →
/// `failed`; `done` / `linked` stay). A failed receipt makes a waiting credit note `skipped`, for
/// good (D-W20: no credit without goods; a later retry of the receipt never brings it back). Then
/// the proposal: both steps good → `done`; a step still live → unchanged; a good step next to a
/// failed or skipped one → `partially_done`; else `failed`.
pub async fn sync(db: &mut PgConnection, ws: Uuid, proposal: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE return_proposal_steps s
         SET status = CASE WHEN e.status IN ('queued', 'running', 'awaiting_reconciliation')
                           THEN 'executing' ELSE 'failed' END,
             updated_at = now()
         FROM workflow_executions e
         WHERE s.workspace_id = $1 AND s.proposal_id = $2 AND e.workspace_id = $1
           AND e.id = s.execution_id AND s.status IN ('executing', 'failed')
           AND e.status NOT IN ('succeeded', 'succeeded_with_variance')
           AND s.status IS DISTINCT FROM CASE WHEN e.status IN ('queued', 'running',
               'awaiting_reconciliation') THEN 'executing' ELSE 'failed' END",
        ws,
        proposal,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE return_proposal_steps c SET status = 'skipped', updated_at = now()
         FROM return_proposal_steps r
         WHERE c.workspace_id = $1 AND c.proposal_id = $2 AND c.step = 'credit_note'
           AND c.status = 'waiting' AND r.workspace_id = $1 AND r.proposal_id = $2
           AND r.step = 'return_receipt' AND r.status = 'failed'",
        ws,
        proposal,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE return_proposals p
         SET status = CASE WHEN x.good = 2 THEN 'done'
                           WHEN x.live THEN p.status
                           WHEN x.good > 0 THEN 'partially_done'
                           ELSE 'failed' END,
             updated_at = now()
         FROM (SELECT count(*) FILTER (WHERE status IN ('done', 'linked')) AS good,
                      coalesce(bool_or(status IN ('executing', 'waiting')), false) AS live
               FROM return_proposal_steps WHERE workspace_id = $1 AND proposal_id = $2) x
         WHERE p.workspace_id = $1 AND p.id = $2
           AND p.status IN ('executing', 'partially_done', 'failed')",
        ws,
        proposal,
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Roll-up for the proposal of `execution` (no-op when it is not a WF-22 execution).
pub async fn sync_for_execution(
    db: &mut PgConnection,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), sqlx::Error> {
    let p = sqlx::query_scalar!(
        "SELECT proposal_id FROM return_proposal_steps WHERE workspace_id = $1 AND execution_id = $2",
        ws,
        execution
    )
    .fetch_optional(&mut *db)
    .await?;
    match p {
        Some(p) => sync(db, ws, p).await,
        None => Ok(()),
    }
}

/// Read-back check in SQL: the document's quantities (sign dropped) add up to the proposal's
/// returned quantity (`None` when the ERP read gives no quantities), and its untaxed total equals
/// the credit amount (`None` when the read gives none).
pub async fn matches(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
    qtys: &[String],
    untaxed: Option<&str>,
) -> Result<(Option<bool>, Option<bool>), sqlx::Error> {
    let r = sqlx::query!(
        "SELECT CASE WHEN cardinality($3::text[]) > 0 THEN
                    (SELECT sum(abs(q::numeric)) FROM unnest($3::text[]) q)
                    = (SELECT sum((l->>'qty')::numeric) FROM jsonb_array_elements(p.lines) l) END AS qty,
                abs($4::text::numeric) = p.amount AS amount
         FROM return_proposals p WHERE p.workspace_id = $1 AND p.id = $2",
        ws,
        proposal,
        qtys,
        untaxed,
    )
    .fetch_one(db)
    .await?;
    Ok((r.qty, r.amount))
}

/// After verify (same transaction as `finish_succeeded`): the step is `done` (created) or
/// `linked` (the ERP already held the document) with its id. Returns the proposal.
pub async fn finish_step(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
    ext_id: &str,
    linked: bool,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE return_proposal_steps SET status = $3, result_ext_id = $4, updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 RETURNING proposal_id",
        ws,
        execution,
        if linked { "linked" } else { "done" },
        ext_id,
    )
    .fetch_one(db)
    .await
}

/// The waiting credit step of `proposal` takes `execution` and runs. False when the step is not
/// `waiting` (skipped after a failed receipt, or already started).
pub async fn start_credit(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
    execution: Uuid,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query!(
        "UPDATE return_proposal_steps SET execution_id = $3, status = 'executing', updated_at = now()
         WHERE workspace_id = $1 AND proposal_id = $2 AND step = 'credit_note' AND status = 'waiting'",
        ws,
        proposal,
        execution,
    )
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}

/// The selling entity of a still waiting credit step (None: skipped or started).
pub async fn waiting_credit_entity(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT entity_id FROM return_proposal_steps
         WHERE workspace_id = $1 AND proposal_id = $2 AND step = 'credit_note' AND status = 'waiting'
         FOR UPDATE",
        ws,
        proposal,
    )
    .fetch_optional(db)
    .await
}
