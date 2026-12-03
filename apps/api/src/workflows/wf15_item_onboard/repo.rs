//! SQL for WF-15: proposals, targets, templates, the status roll-up and the Y2 item links and pair
//! `product` mappings written after verify. Every query filters by workspace.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// A group entity a proposal may target, with its connection and template.
pub struct EntityRow {
    pub id: Uuid,
    pub status: String,
    pub connection_id: Uuid,
    pub provider: String,
    pub connection_status: String,
    pub defaults: Option<Value>,
}

/// Entities of `ws` among `ids` (others are left out).
pub async fn entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<EntityRow>, sqlx::Error> {
    sqlx::query_as!(
        EntityRow,
        r#"SELECT e.id, e.status, e.connection_id, c.provider,
                  c.status AS connection_status, t.defaults AS "defaults?"
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           LEFT JOIN item_templates t ON t.workspace_id = e.workspace_id AND t.entity_id = e.id
           WHERE e.workspace_id = $1 AND e.id = ANY($2)
           ORDER BY e.id"#,
        ws,
        ids,
    )
    .fetch_all(db)
    .await
}

pub async fn insert_proposal(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    label: &str,
    fields: &Value,
    status: &str,
    user: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO item_proposals (workspace_id, label, fields, status, requested_by)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
        ws,
        label,
        fields,
        status,
        user,
    )
    .fetch_one(db)
    .await
}

/// One target row (dry-run result: blocked reasons, or the existing record's id).
pub struct NewTarget<'a> {
    pub entity_id: Uuid,
    pub fields: &'a Value,
    pub reasons: &'a [String],
    pub existing: Option<&'a str>,
}

pub async fn insert_target(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
    t: &NewTarget<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO item_proposal_targets (workspace_id, proposal_id, entity_id, fields, status,
             blocked_reasons, result_ext_id)
         VALUES ($1, $2, $3, $4, CASE WHEN cardinality($5::text[]) > 0 THEN 'blocked' ELSE 'pending' END,
             $5, $6)",
        ws,
        proposal,
        t.entity_id,
        t.fields,
        t.reasons,
        t.existing,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// One proposal row.
pub struct ProposalRow {
    pub id: Uuid,
    pub label: String,
    pub fields: Value,
    pub status: String,
    pub approval_request_id: Option<Uuid>,
    pub requested_by: Uuid,
    pub requester_name: String,
    pub item_party_id: Option<Uuid>,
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
        r#"SELECT p.id, p.label, p.fields, p.status, p.approval_request_id, p.requested_by,
                  u.first_name || ' ' || u.last_name AS "requester_name!", p.item_party_id,
                  p.created_at, p.updated_at, count(*) OVER () AS "total!"
           FROM item_proposals p
           JOIN users u ON u.id = p.requested_by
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

/// One target with its entity, provider and execution summary.
pub struct TargetRow {
    pub proposal_id: Uuid,
    pub entity_id: Uuid,
    pub entity_label: String,
    pub provider: String,
    pub fields: Value,
    pub status: String,
    pub blocked_reasons: Vec<String>,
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

/// Targets of `proposals` (one indexed read for a page).
pub async fn targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposals: &[Uuid],
) -> Result<Vec<TargetRow>, sqlx::Error> {
    sqlx::query_as!(
        TargetRow,
        r#"SELECT t.proposal_id, t.entity_id, g.legal_name AS entity_label, c.provider, t.fields,
                  t.status, t.blocked_reasons, t.result_ext_id, t.execution_id,
                  e.status AS "execution_status?", e.phase AS "execution_phase?",
                  e.reason AS "execution_reason?", e.resolution AS "execution_resolution?",
                  e.error_class AS "execution_error_class?",
                  e.error_detail AS "execution_error_detail?",
                  e.target_ref AS "execution_target_ref?", e.updated_at AS "execution_updated_at?"
           FROM item_proposal_targets t
           JOIN group_entities g ON g.workspace_id = t.workspace_id AND g.id = t.entity_id
           JOIN integration_connections c ON c.workspace_id = g.workspace_id AND c.id = g.connection_id
           LEFT JOIN workflow_executions e ON e.workspace_id = t.workspace_id AND e.id = t.execution_id
           WHERE t.workspace_id = $1 AND t.proposal_id = ANY($2)
           ORDER BY t.proposal_id, g.legal_name, t.entity_id"#,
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
        "SELECT status FROM item_proposals WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Submit: the approval request with a snapshot of the proposal and its pending targets, the
/// fingerprint computed in SQL; the proposal moves to `pending_approval`. None when a live
/// request for the proposal already exists.
pub async fn submit(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"WITH s AS (
               SELECT jsonb_build_object('v', 1, 'proposal', jsonb_build_object(
                          'id', p.id, 'label', p.label, 'fields', p.fields,
                          'targets', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                                          'entity_id', t.entity_id, 'fields', t.fields,
                                          'existing_ext_id', t.result_ext_id) ORDER BY t.entity_id), '[]')
                                      FROM item_proposal_targets t
                                      WHERE t.workspace_id = p.workspace_id AND t.proposal_id = p.id
                                        AND t.status = 'pending'))) AS snapshot
               FROM item_proposals p WHERE p.workspace_id = $1 AND p.id = $2),
           r AS (
               INSERT INTO approval_requests (workspace_id, workflow_key, subject_ref, revision,
                   fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                   required_permission, requester_user_id, status)
               SELECT $1, 'wf15_item_onboard', 'wf15:' || $2::text, 1,
                   encode(sha256(convert_to(s.snapshot::text, 'UTF8')), 'hex'), s.snapshot, 0, 'XXX', 0,
                   'integration.approve', $3, 'pending'
               FROM s
               ON CONFLICT DO NOTHING
               RETURNING id)
           UPDATE item_proposals p SET status = 'pending_approval', approval_request_id = r.id,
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

/// Entities of the pending targets of the proposal behind `request` (approve fan-out order).
pub async fn pending_targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    request: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT t.entity_id FROM item_proposal_targets t
         JOIN item_proposals p ON p.workspace_id = t.workspace_id AND p.id = t.proposal_id
         WHERE t.workspace_id = $1 AND p.approval_request_id = $2 AND t.status = 'pending'
         ORDER BY t.entity_id",
        ws,
        request,
    )
    .fetch_all(db)
    .await
}

/// After fan-out: each pending target gets its execution and `executing`; so does the proposal.
pub async fn start_targets(
    db: &mut PgConnection,
    ws: Uuid,
    request: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE item_proposal_targets t SET execution_id = e.id, status = 'executing', updated_at = now()
         FROM item_proposals p, workflow_executions e
         WHERE t.workspace_id = $1 AND p.workspace_id = $1 AND p.id = t.proposal_id
           AND p.approval_request_id = $2 AND t.status = 'pending'
           AND e.workspace_id = $1 AND e.approval_request_id = $2 AND e.target_entity_id = t.entity_id",
        ws,
        request,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE item_proposals SET status = 'executing', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request,
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// A retried execution re-opens its own target only.
pub async fn restart_target(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE item_proposal_targets SET status = 'executing', updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 AND status = 'failed'",
        ws,
        execution,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Roll-up (contracts §16.10): targets follow their executions (live → `executing`, stopped →
/// `failed`; `done` / `linked` stay), then the proposal: every executed target good → `done`;
/// some still live → unchanged state (`executing`, or `partially_done` / `failed` while a retry
/// runs); else some good → `partially_done`; none → `failed`.
pub async fn sync(db: &mut PgConnection, ws: Uuid, proposal: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE item_proposal_targets t
         SET status = CASE WHEN e.status IN ('queued', 'running', 'awaiting_reconciliation')
                           THEN 'executing' ELSE 'failed' END,
             updated_at = now()
         FROM workflow_executions e
         WHERE t.workspace_id = $1 AND t.proposal_id = $2 AND e.workspace_id = $1
           AND e.id = t.execution_id AND t.status IN ('executing', 'failed')
           AND e.status NOT IN ('succeeded', 'succeeded_with_variance')
           AND t.status IS DISTINCT FROM CASE WHEN e.status IN ('queued', 'running',
               'awaiting_reconciliation') THEN 'executing' ELSE 'failed' END",
        ws,
        proposal,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE item_proposals p
         SET status = CASE
                 WHEN NOT bool_or_live AND NOT bool_or_failed THEN 'done'
                 WHEN bool_or_live THEN p.status
                 WHEN bool_or_good THEN 'partially_done'
                 ELSE 'failed' END,
             updated_at = now()
         FROM (SELECT coalesce(bool_or(status = 'executing'), false) AS bool_or_live,
                      coalesce(bool_or(status = 'failed'), false) AS bool_or_failed,
                      coalesce(bool_or(status IN ('done', 'linked')), false) AS bool_or_good
               FROM item_proposal_targets
               WHERE workspace_id = $1 AND proposal_id = $2 AND execution_id IS NOT NULL) x
         WHERE p.workspace_id = $1 AND p.id = $2
           AND p.status IN ('executing', 'partially_done', 'failed')",
        ws,
        proposal,
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Roll-up for the proposal of `execution` (no-op when it is not a WF-15 execution).
pub async fn sync_for_execution(
    db: &mut PgConnection,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), sqlx::Error> {
    let p = sqlx::query_scalar!(
        "SELECT proposal_id FROM item_proposal_targets WHERE workspace_id = $1 AND execution_id = $2",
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

/// After verify (same transaction as `finish_succeeded`): the target is `done` (created) or
/// `linked` (code already there) with the record id; the proposal's item party (made once, row
/// lock) gets a confirmed `code` link for this entity, decided by the approver; each pair between
/// this entity's connection and another good target's gets a `product` mapping. An existing
/// confirmed link or mapping is kept, never overwritten.
pub async fn record_item(
    db: &mut PgConnection,
    ws: Uuid,
    execution: Uuid,
    ext_id: &str,
    linked: bool,
    approver: Uuid,
) -> Result<(), sqlx::Error> {
    let t = sqlx::query!(
        "UPDATE item_proposal_targets SET status = $3, result_ext_id = $4, updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2
         RETURNING proposal_id, entity_id, fields->>'code' AS code",
        ws,
        execution,
        if linked { "linked" } else { "done" },
        ext_id,
    )
    .fetch_one(&mut *db)
    .await?;
    let party = sqlx::query_scalar!(
        r#"WITH p AS (SELECT id, label, item_party_id FROM item_proposals
                      WHERE workspace_id = $1 AND id = $2 FOR UPDATE),
                n AS (INSERT INTO group_parties (workspace_id, kind, label, created_by)
                      SELECT $1, 'item', p.label, $3 FROM p WHERE p.item_party_id IS NULL
                      RETURNING id),
                u AS (UPDATE item_proposals SET item_party_id = n.id, updated_at = now()
                      FROM n WHERE item_proposals.workspace_id = $1 AND item_proposals.id = $2)
           SELECT coalesce((SELECT item_party_id FROM p), (SELECT id FROM n)) AS "id!""#,
        ws,
        t.proposal_id,
        approver,
    )
    .fetch_one(&mut *db)
    .await?;
    sqlx::query!(
        "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
             match_key, status, decided_by, decided_at)
         VALUES ($1, $2, 'item', $3, $4, 'code',
             upper(regexp_replace($5, '[\\s.\\-]', '', 'g')), 'confirmed', $6, now())
         ON CONFLICT DO NOTHING",
        ws,
        party,
        t.entity_id,
        ext_id,
        t.code,
        approver,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id,
             source_label, target_label, created_by)
         SELECT $1, pr.id, 'product', a.result_ext_id, b.result_ext_id, p.label, p.label, $4
         FROM item_proposal_targets a
         JOIN item_proposal_targets b ON b.workspace_id = a.workspace_id
              AND b.proposal_id = a.proposal_id AND b.entity_id <> a.entity_id
         JOIN item_proposals p ON p.workspace_id = a.workspace_id AND p.id = a.proposal_id
         JOIN group_entities ea ON ea.workspace_id = a.workspace_id AND ea.id = a.entity_id
         JOIN group_entities eb ON eb.workspace_id = b.workspace_id AND eb.id = b.entity_id
         JOIN integration_pairs pr ON pr.workspace_id = a.workspace_id
              AND pr.source_connection_id = ea.connection_id AND pr.target_connection_id = eb.connection_id
              AND ea.connection_id <> eb.connection_id
         WHERE a.workspace_id = $1 AND a.proposal_id = $2
           AND a.status IN ('done', 'linked') AND b.status IN ('done', 'linked')
           AND $3 IN (a.entity_id, b.entity_id)
         ON CONFLICT DO NOTHING",
        ws,
        t.proposal_id,
        t.entity_id,
        approver,
    )
    .execute(&mut *db)
    .await?;
    sync(db, ws, t.proposal_id).await
}

/// One entity's template.
pub struct TemplateRow {
    pub entity_id: Uuid,
    pub defaults: Value,
    pub updated_at: DateTime<Utc>,
}

pub async fn template(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
) -> Result<Option<TemplateRow>, sqlx::Error> {
    sqlx::query_as!(
        TemplateRow,
        "SELECT entity_id, defaults, updated_at FROM item_templates
         WHERE workspace_id = $1 AND entity_id = $2",
        ws,
        entity
    )
    .fetch_optional(db)
    .await
}

/// Insert or replace an entity's template; false when the entity is not in `ws`.
pub async fn save_template(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
    defaults: &Value,
    user: Uuid,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query!(
        "INSERT INTO item_templates (workspace_id, entity_id, defaults, updated_by)
         SELECT $1, id, $3, $4 FROM group_entities WHERE workspace_id = $1 AND id = $2
         ON CONFLICT (workspace_id, entity_id) DO UPDATE
         SET defaults = EXCLUDED.defaults, updated_by = EXCLUDED.updated_by, updated_at = now()",
        ws,
        entity,
        defaults,
        user,
    )
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}

/// Whether entity `id` is in `ws`.
pub async fn entity_exists(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM group_entities WHERE workspace_id = $1 AND id = $2) AS "x!""#,
        ws,
        id
    )
    .fetch_one(db)
    .await
}
