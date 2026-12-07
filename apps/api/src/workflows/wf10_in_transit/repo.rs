//! WF-10 SQL: rules, run setup, the in-transit lines (link, item match, quantities and state in one
//! `INSERT … SELECT`), cases, and the run view. Every query filters `workspace_id`.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{InTransitLine, InTransitRule, RuleInput};

/// The workspace's rules, by shipping then receiving entity name.
pub async fn rules(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<InTransitRule>, sqlx::Error> {
    sqlx::query_as!(
        InTransitRule,
        "SELECT r.id, r.entity_id, r.counterparty_entity_id, r.link_rule, r.template, r.window_days
         FROM in_transit_rules r
         JOIN group_entities a ON a.workspace_id = r.workspace_id AND a.id = r.entity_id
         JOIN group_entities b ON b.workspace_id = r.workspace_id AND b.id = r.counterparty_entity_id
         WHERE r.workspace_id = $1
         ORDER BY a.legal_name, b.legal_name, r.id",
        ws,
    )
    .fetch_all(db)
    .await
}

/// Per input direction (in order): both entities are this workspace's, and each names the other
/// as a counterparty (Y1) both ways.
pub struct Check {
    pub known: bool,
    pub declared: bool,
}

pub async fn check(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    a: &[Uuid],
    b: &[Uuid],
) -> Result<Vec<Check>, sqlx::Error> {
    sqlx::query_as!(
        Check,
        r#"SELECT (ea.id IS NOT NULL AND eb.id IS NOT NULL) AS "known!",
                  (ca.id IS NOT NULL AND cb.id IS NOT NULL) AS "declared!"
           FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY AS x(a, b, i)
           LEFT JOIN group_entities ea ON ea.workspace_id = $1 AND ea.id = x.a
           LEFT JOIN group_entities eb ON eb.workspace_id = $1 AND eb.id = x.b
           LEFT JOIN group_entity_counterparties ca ON ca.workspace_id = $1 AND ca.entity_id = x.a
                AND ca.counterparty_entity_id = x.b
           LEFT JOIN group_entity_counterparties cb ON cb.workspace_id = $1 AND cb.entity_id = x.b
                AND cb.counterparty_entity_id = x.a
           ORDER BY x.i"#,
        ws,
        a,
        b,
    )
    .fetch_all(db)
    .await
}

/// Full replace: directions left out are removed (with their past lines), the rest upserted.
pub async fn replace_rules(
    tx: &mut PgConnection,
    ws: Uuid,
    rows: &[RuleInput],
    user: Uuid,
) -> Result<(), sqlx::Error> {
    let a: Vec<Uuid> = rows.iter().map(|r| r.entity_id).collect();
    let b: Vec<Uuid> = rows.iter().map(|r| r.counterparty_entity_id).collect();
    let link: Vec<String> = rows.iter().map(|r| r.link_rule.clone()).collect();
    let tpl: Vec<Option<String>> = rows.iter().map(|r| r.template.clone()).collect();
    let days: Vec<i16> = rows.iter().map(|r| r.window_days).collect();
    sqlx::query!(
        "DELETE FROM in_transit_rules
         WHERE workspace_id = $1
           AND (entity_id, counterparty_entity_id) NOT IN (SELECT * FROM unnest($2::uuid[], $3::uuid[]))",
        ws,
        &a,
        &b,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO in_transit_rules (workspace_id, entity_id, counterparty_entity_id, link_rule,
             template, window_days, created_by)
         SELECT $1, x.a, x.b, x.l, x.t, x.d, $7
         FROM unnest($2::uuid[], $3::uuid[], $4::text[], $5::text[], $6::smallint[]) AS x(a, b, l, t, d)
         ON CONFLICT (workspace_id, entity_id, counterparty_entity_id) DO UPDATE
         SET link_rule = excluded.link_rule, template = excluded.template,
             window_days = excluded.window_days, updated_at = now()",
        ws,
        &a,
        &b,
        &link,
        &tpl as &[Option<String>],
        &days,
        user,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Each entity on a rule the run covers (`entity` = only its rules), with why it is skipped.
pub async fn targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Option<Uuid>,
) -> Result<Vec<(Uuid, Option<String>)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT e.id,
                  CASE WHEN e.status <> 'active' THEN 'entity_paused'
                       WHEN c.status NOT IN ('active', 'degraded') THEN 'connection_inactive'
                       WHEN c.provider IN ('office', 'zoho_inventory') THEN 'not_supported' END AS reason
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           WHERE e.workspace_id = $1
             AND EXISTS (SELECT 1 FROM in_transit_rules r
                         WHERE r.workspace_id = $1 AND e.id IN (r.entity_id, r.counterparty_entity_id)
                           AND ($2::uuid IS NULL OR $2 IN (r.entity_id, r.counterparty_entity_id)))
           ORDER BY e.legal_name, e.id"#,
        ws,
        entity,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.reason)).collect())
}

/// The entity's status, `None` when it is not this workspace's.
pub async fn entity_status(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT status FROM group_entities WHERE workspace_id = $1 AND id = $2",
        ws,
        entity,
    )
    .fetch_optional(db)
    .await
}

/// A WF-10 group run and its question.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub status: String,
    pub as_of: NaiveDate,
    pub entity_id: Option<Uuid>,
}

/// The run, `None` for unknown, foreign or another workflow's id.
pub async fn run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        r#"SELECT id, status, as_of AS "as_of!", (params->>'entity_id')::uuid AS entity_id
           FROM group_runs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf10_in_transit'"#,
        ws,
        gr,
    )
    .fetch_optional(db)
    .await
}

/// One running source to read: its scope and the partner ids of its rules' counterparties (as
/// its own ERP knows them), shipping (`out`) and receiving (`inn`); `sayla_out` / `sayla_in` = one
/// of those rules is `sayla_link`.
#[derive(Debug)]
pub struct Pending {
    pub entity_id: Uuid,
    pub connection_id: Uuid,
    pub scope_ref: String,
    pub out: Vec<String>,
    pub inn: Vec<String>,
    pub sayla_out: bool,
    pub sayla_in: bool,
}

pub async fn pending(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: &RunRow,
) -> Result<Vec<Pending>, sqlx::Error> {
    sqlx::query_as!(
        Pending,
        r#"SELECT s.entity_id, e.connection_id, e.scope_ref,
                  coalesce((SELECT array_agg(DISTINCT gc.partner_ext_id)
                            FROM in_transit_rules r
                            JOIN group_entity_counterparties gc ON gc.workspace_id = r.workspace_id
                                 AND gc.entity_id = r.entity_id
                                 AND gc.counterparty_entity_id = r.counterparty_entity_id
                            WHERE r.workspace_id = $1 AND r.entity_id = s.entity_id
                              AND ($3::uuid IS NULL OR $3 IN (r.entity_id, r.counterparty_entity_id))),
                           '{}') AS "out!",
                  coalesce((SELECT array_agg(DISTINCT gc.partner_ext_id)
                            FROM in_transit_rules r
                            JOIN group_entity_counterparties gc ON gc.workspace_id = r.workspace_id
                                 AND gc.entity_id = r.counterparty_entity_id
                                 AND gc.counterparty_entity_id = r.entity_id
                            WHERE r.workspace_id = $1 AND r.counterparty_entity_id = s.entity_id
                              AND ($3::uuid IS NULL OR $3 IN (r.entity_id, r.counterparty_entity_id))),
                           '{}') AS "inn!",
                  EXISTS (SELECT 1 FROM in_transit_rules r
                          WHERE r.workspace_id = $1 AND r.entity_id = s.entity_id
                            AND r.link_rule = 'sayla_link'
                            AND ($3::uuid IS NULL OR $3 IN (r.entity_id, r.counterparty_entity_id)))
                      AS "sayla_out!",
                  EXISTS (SELECT 1 FROM in_transit_rules r
                          WHERE r.workspace_id = $1 AND r.counterparty_entity_id = s.entity_id
                            AND r.link_rule = 'sayla_link'
                            AND ($3::uuid IS NULL OR $3 IN (r.entity_id, r.counterparty_entity_id)))
                      AS "sayla_in!"
           FROM group_run_sources s
           JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
           WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status = 'running'
           ORDER BY e.legal_name, e.id"#,
        ws,
        run.id,
        run.entity_id,
    )
    .fetch_all(db)
    .await
}

/// The run's lines: per rule whose two entities were read, each shipped line dated on or before
/// the cut-off to the declared counterparty, its linked receipts (by the rule, dated on or before
/// the cut-off; `sayla_link` = WF-16's `linked` PO → SO row in `external_links` between the
/// receipt's and the shipment's raw `order`), received quantity of the same item (confirmed group
/// item, or same item id on one connection), open quantity and state. Zero links = `open` (nothing booked yet); a rule that
/// cannot link this shipment = `unlinked`; two or more = `ambiguous` (listed, never picked).
pub async fn fill_lines(tx: &mut PgConnection, ws: Uuid, run: &RunRow) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH ru AS (
               SELECT r.id AS rule_id, r.entity_id AS a, r.counterparty_entity_id AS b, r.link_rule,
                      r.template, sa.read_run_id AS ra, sb.read_run_id AS rb, ea.connection_id AS ca,
                      eb.connection_id AS cb, ga.partner_ext_id AS out_p, gb.partner_ext_id AS in_p,
                      (r.link_rule IN ('ref_template', 'sayla_link') OR (r.link_rule = 'erpnext_reference'
                          AND pa.provider = 'erpnext' AND pb.provider = 'erpnext')) AS linkable
               FROM in_transit_rules r
               JOIN group_run_sources sa ON sa.workspace_id = r.workspace_id AND sa.group_run_id = $2
                    AND sa.entity_id = r.entity_id AND sa.status IN ('succeeded', 'partial')
               JOIN group_run_sources sb ON sb.workspace_id = r.workspace_id AND sb.group_run_id = $2
                    AND sb.entity_id = r.counterparty_entity_id AND sb.status IN ('succeeded', 'partial')
               JOIN group_entities ea ON ea.workspace_id = r.workspace_id AND ea.id = r.entity_id
               JOIN group_entities eb ON eb.workspace_id = r.workspace_id AND eb.id = r.counterparty_entity_id
               JOIN integration_connections pa ON pa.workspace_id = r.workspace_id AND pa.id = ea.connection_id
               JOIN integration_connections pb ON pb.workspace_id = r.workspace_id AND pb.id = eb.connection_id
               JOIN group_entity_counterparties ga ON ga.workspace_id = r.workspace_id
                    AND ga.entity_id = r.entity_id AND ga.counterparty_entity_id = r.counterparty_entity_id
               JOIN group_entity_counterparties gb ON gb.workspace_id = r.workspace_id
                    AND gb.entity_id = r.counterparty_entity_id AND gb.counterparty_entity_id = r.entity_id
               WHERE r.workspace_id = $1
                 AND ($4::uuid IS NULL OR $4 IN (r.entity_id, r.counterparty_entity_id))),
           ship AS (
               SELECT ru.*, h.raw->>'name' AS h_name, h.raw->>'icr' AS h_icr,
                      h.raw->>'order' AS h_order, h.doc_date AS shipped_on, m.id AS mid, m.item_ref, m.qty,
                      ru.linkable AND h.raw->>(CASE ru.link_rule WHEN 'sayla_link' THEN 'order'
                                                                 ELSE 'name' END) IS NOT NULL AS can_link
               FROM ru
               JOIN ext_records h ON h.workspace_id = $1 AND h.read_run_id = ru.ra AND h.kind = 'delivery'
                    AND h.parent_ext_id = ru.out_p AND h.doc_date <= $3
               JOIN ext_records m ON m.workspace_id = $1 AND m.read_run_id = ru.ra
                    AND m.kind = 'delivery_move' AND m.parent_ext_id = h.ext_id AND m.qty IS NOT NULL)
           INSERT INTO in_transit_lines (workspace_id, group_run_id, rule_id, ship_record_id,
               receipt_record_ids, item_party_id, shipped_on, shipped_qty, received_qty, open_qty,
               days_in_transit, state)
           SELECT $1, $2, s.rule_id, s.mid, coalesce(l.rids, '{}'), ip.party_id, s.shipped_on, s.qty,
                  q.received, greatest(s.qty - q.received, 0), $3::date - s.shipped_on,
                  CASE WHEN NOT s.can_link THEN 'unlinked'
                       WHEN cardinality(l.rids) > 1 THEN 'ambiguous'
                       WHEN q.received = 0 THEN 'open'
                       WHEN q.received < s.qty THEN 'partly_received'
                       WHEN q.received = s.qty THEN 'received'
                       ELSE 'over_received' END
           FROM ship s
           LEFT JOIN LATERAL (
               SELECT array_agg(r.id ORDER BY r.ext_id) AS rids, min(r.ext_id) AS one
               FROM ext_records r
               CROSS JOIN LATERAL (SELECT coalesce(r.raw->>'ref', '') AS hay,
                                          replace(s.template, '{shipment}', s.h_name) AS needle) t
               CROSS JOIN LATERAL (SELECT position(t.needle IN t.hay) AS pos) p
               WHERE s.can_link AND r.workspace_id = $1 AND r.read_run_id = s.rb AND r.kind = 'receipt'
                 AND r.parent_ext_id = s.in_p AND r.doc_date <= $3
                 AND CASE s.link_rule
                         WHEN 'erpnext_reference' THEN r.raw->>'icr' = s.h_name
                                                       OR s.h_icr = r.raw->>'name'
                         -- WF-16's PO (receiving connection) → SO (shipping connection) link
                         WHEN 'sayla_link' THEN EXISTS (
                             SELECT 1 FROM external_links x
                             WHERE x.workspace_id = $1 AND x.source_connection_id = s.cb
                               AND x.target_connection_id = s.ca AND x.state = 'linked'
                               AND x.source_model = 'purchase_order'
                               AND x.source_id = r.raw->>'order' AND x.target_id = s.h_order)
                         -- the reference names this shipment as a whole word
                         ELSE p.pos > 0 AND substr(t.hay, p.pos + length(t.needle), 1) !~ '[[:alnum:]]'
                              AND substr(t.hay, p.pos - 1, 1) !~ '[[:alnum:]]' END) l ON true
           LEFT JOIN LATERAL (
               SELECT la.party_id FROM group_party_links la
               WHERE la.workspace_id = $1 AND la.kind = 'item' AND la.status = 'confirmed'
                 AND la.entity_id = s.a AND la.ext_id = s.item_ref
               LIMIT 1) ip ON true
           CROSS JOIN LATERAL (
               SELECT coalesce(sum(rl.qty), 0) AS received
               FROM ext_records rl
               WHERE cardinality(l.rids) = 1 AND rl.workspace_id = $1 AND rl.read_run_id = s.rb
                 AND rl.kind = 'receipt_line' AND rl.parent_ext_id = l.one AND rl.qty IS NOT NULL
                 AND ((s.ca = s.cb AND rl.item_ref = s.item_ref)
                      OR EXISTS (SELECT 1 FROM group_party_links lb
                                 WHERE lb.workspace_id = $1 AND lb.party_id = ip.party_id
                                   AND lb.kind = 'item' AND lb.status = 'confirmed'
                                   AND lb.entity_id = s.b AND lb.ext_id = rl.item_ref))) q
           ON CONFLICT (group_run_id, ship_record_id) DO NOTHING"#,
        ws,
        run.id,
        run.as_of,
        run.entity_id,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One case per shipment and reason, on the receiving entity, citing its read run: open or partly
/// received past the rule's window (`in_transit_late`), more booked than shipped
/// (`in_transit_over_received`). Unlinked and ambiguous lines are listed, not cased.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf10_in_transit', $2, ru.counterparty_entity_id,
                  'transit:' || ru.entity_id || ':' || h.ext_id, c.reason, sb.read_run_id,
                  jsonb_build_object('shipment', h.raw->>'name', 'ship_entity_id', ru.entity_id,
                      'line_ids', jsonb_agg(l.id ORDER BY l.id),
                      'summary', concat_ws(' · ', ea.legal_name, coalesce(h.raw->>'name', h.ext_id)))
           FROM in_transit_lines l
           JOIN in_transit_rules ru ON ru.workspace_id = l.workspace_id AND ru.id = l.rule_id
           CROSS JOIN LATERAL (
               SELECT CASE WHEN l.state = 'over_received' THEN 'in_transit_over_received'
                           WHEN l.state IN ('open', 'partly_received')
                                AND l.days_in_transit > ru.window_days THEN 'in_transit_late' END AS reason) c
           JOIN ext_records m ON m.workspace_id = l.workspace_id AND m.id = l.ship_record_id
           JOIN ext_records h ON h.workspace_id = m.workspace_id AND h.read_run_id = m.read_run_id
                AND h.kind = 'delivery' AND h.ext_id = m.parent_ext_id
           JOIN group_run_sources sb ON sb.workspace_id = l.workspace_id AND sb.group_run_id = l.group_run_id
                AND sb.entity_id = ru.counterparty_entity_id
           JOIN group_entities ea ON ea.workspace_id = ru.workspace_id AND ea.id = ru.entity_id
           WHERE l.workspace_id = $1 AND l.group_run_id = $2 AND c.reason IS NOT NULL
             AND sb.read_run_id IS NOT NULL
           GROUP BY ru.counterparty_entity_id, ru.entity_id, h.ext_id, h.raw, c.reason, sb.read_run_id,
                    ea.legal_name
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for open WF-10 cases on the run's rules that this run no
/// longer shows for the same reason. Call only after a fully succeeded run.
pub async fn resolve_gone(
    tx: &mut PgConnection,
    ws: Uuid,
    run: &RunRow,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf10_in_transit'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND EXISTS (SELECT 1 FROM in_transit_rules r
                             WHERE r.workspace_id = $1 AND r.counterparty_entity_id = rc.entity_id
                               AND rc.subject_ref LIKE 'transit:' || r.entity_id || ':%'
                               AND ($3::uuid IS NULL OR $3 IN (r.entity_id, r.counterparty_entity_id)))
                 AND NOT EXISTS (
                     SELECT 1 FROM in_transit_lines l
                     JOIN in_transit_rules ru ON ru.workspace_id = l.workspace_id AND ru.id = l.rule_id
                     JOIN ext_records m ON m.workspace_id = l.workspace_id AND m.id = l.ship_record_id
                     WHERE l.workspace_id = $1 AND l.group_run_id = $2
                       AND rc.subject_ref = 'transit:' || ru.entity_id || ':' || m.parent_ext_id
                       AND CASE rc.reason
                               WHEN 'in_transit_over_received' THEN l.state = 'over_received'
                               ELSE l.state IN ('open', 'partly_received')
                                    AND l.days_in_transit > ru.window_days END)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM gone"#,
        ws,
        run.id,
        run.entity_id,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Lines per state.
pub async fn counts(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT state, count(*) AS "n!" FROM in_transit_lines
           WHERE workspace_id = $1 AND group_run_id = $2 GROUP BY state"#,
        ws,
        gr,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.state, r.n)).collect())
}

/// Up to 500 lines of a run (optionally one state), late first, then longest in transit.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
    state: Option<&str>,
) -> Result<Vec<InTransitLine>, sqlx::Error> {
    sqlx::query_as!(
        InTransitLine,
        r#"SELECT ru.entity_id, ru.counterparty_entity_id,
                  coalesce(h.raw->>'name', h.ext_id) AS "shipment_label!",
                  coalesce(m.raw->>'item', m.item_ref, m.ext_id) AS "item_label!",
                  l.item_party_id, l.shipped_on,
                  trim_scale(l.shipped_qty)::text AS "shipped_qty!",
                  trim_scale(l.received_qty)::text AS "received_qty!",
                  trim_scale(l.open_qty)::text AS "open_qty!",
                  l.days_in_transit,
                  (l.state IN ('open', 'partly_received') AND l.days_in_transit > ru.window_days) AS "late!",
                  l.state,
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = l.workspace_id AND rc.workflow_key = 'wf10_in_transit'
                     AND rc.subject_ref = 'transit:' || ru.entity_id || ':' || h.ext_id
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM in_transit_lines l
           JOIN in_transit_rules ru ON ru.workspace_id = l.workspace_id AND ru.id = l.rule_id
           JOIN ext_records m ON m.workspace_id = l.workspace_id AND m.id = l.ship_record_id
           JOIN ext_records h ON h.workspace_id = m.workspace_id AND h.read_run_id = m.read_run_id
                AND h.kind = 'delivery' AND h.ext_id = m.parent_ext_id
           WHERE l.workspace_id = $1 AND l.group_run_id = $2 AND ($3::text IS NULL OR l.state = $3)
           ORDER BY 11 DESC, l.days_in_transit DESC, 3, l.id
           LIMIT 500"#,
        ws,
        gr,
        state,
    )
    .fetch_all(db)
    .await
}

/// Runs of `ws`, newest first, with the total.
#[derive(Debug)]
pub struct SummaryRow {
    pub group_run_id: Uuid,
    pub status: String,
    pub as_of: NaiveDate,
    pub late: i64,
    pub created_at: DateTime<Utc>,
    pub total: i64,
}

/// One page of runs.
pub async fn list(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<SummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        SummaryRow,
        r#"SELECT g.id AS group_run_id, g.status, g.as_of AS "as_of!",
                  (SELECT count(*) FROM in_transit_lines l
                   JOIN in_transit_rules ru ON ru.workspace_id = l.workspace_id AND ru.id = l.rule_id
                   WHERE l.workspace_id = g.workspace_id AND l.group_run_id = g.id
                     AND l.state IN ('open', 'partly_received')
                     AND l.days_in_transit > ru.window_days) AS "late!",
                  g.created_at, count(*) OVER () AS "total!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.workflow_key = 'wf10_in_transit'
           ORDER BY g.created_at DESC, g.id DESC
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// Workspaces with a rule between two active entities (scheduled fan-out).
pub async fn group_workspaces(db: impl PgExecutor<'_>) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT DISTINCT r.workspace_id FROM in_transit_rules r
         JOIN group_entities a ON a.workspace_id = r.workspace_id AND a.id = r.entity_id
         JOIN group_entities b ON b.workspace_id = r.workspace_id AND b.id = r.counterparty_entity_id
         WHERE a.status = 'active' AND b.status = 'active'"
    )
    .fetch_all(db)
    .await
}
