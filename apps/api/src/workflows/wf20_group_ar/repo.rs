//! WF-20 SQL. Every query filters `workspace_id`. Matching (unapplied payment = open invoice of
//! the same confirmed group customer in another entity, same currency), case text, ageing buckets
//! and totals are all Postgres `numeric`; Rust passes the text through.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{GroupArBuckets, GroupArCurrency, GroupArInvoice, GroupArItem, GroupArPayment};

/// A WF-20 group run and its question.
pub struct Run {
    pub id: Uuid,
    pub status: String,
    pub party_id: Option<Uuid>,
    pub as_of: Option<NaiveDate>,
    /// An entity's unapplied amount comes from a not-yet-proven field (G9: Odoo, NetSuite, Zoho).
    pub unproven: bool,
}

pub async fn run(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as!(
        Run,
        r#"SELECT g.id, g.status, (g.params->>'party_id')::uuid AS party_id, g.as_of,
                  EXISTS (SELECT 1 FROM group_run_sources s
                          JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
                          JOIN integration_connections c ON c.workspace_id = e.workspace_id
                               AND c.id = e.connection_id
                          WHERE s.workspace_id = g.workspace_id AND s.group_run_id = g.id
                            AND s.status <> 'skipped'
                            AND c.provider IN ('odoo', 'netsuite', 'zoho_inventory')) AS "unproven!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.id = $2 AND g.workflow_key = 'wf20_group_ar'"#,
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Entities with confirmed customer links (of `party`, or of any group customer), and why one is
/// not read (Office: no payments port yet, `not_supported`).
pub async fn targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Option<Uuid>,
) -> Result<Vec<(Uuid, Option<String>)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT e.id,
                  CASE WHEN e.status <> 'active' THEN 'entity_paused'
                       WHEN c.status NOT IN ('active', 'degraded') THEN 'connection_inactive'
                       WHEN c.provider = 'office' THEN 'not_supported' END AS skipped
           FROM group_entities e
           JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
           WHERE e.workspace_id = $1
             AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                         AND l.kind = 'customer' AND l.status = 'confirmed' AND l.entity_id = e.id
                         AND ($2::uuid IS NULL OR l.party_id = $2))
           ORDER BY e.legal_name, e.id"#,
        ws,
        party
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.skipped)).collect())
}

/// A running source to read: entity, connection, scope and the confirmed customer ids there.
pub struct Pending {
    pub entity_id: Uuid,
    pub connection_id: Uuid,
    pub scope_ref: String,
    pub customers: Vec<String>,
}

pub async fn pending(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    party: Option<Uuid>,
) -> Result<Vec<Pending>, sqlx::Error> {
    sqlx::query_as!(
        Pending,
        r#"SELECT e.id AS entity_id, e.connection_id, e.scope_ref,
                  coalesce(array_agg(DISTINCT l.ext_id) FILTER (WHERE l.id IS NOT NULL), '{}')
                      AS "customers!"
           FROM group_run_sources s
           JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
           LEFT JOIN group_party_links l ON l.workspace_id = s.workspace_id AND l.entity_id = e.id
                AND l.kind = 'customer' AND l.status = 'confirmed'
                AND ($3::uuid IS NULL OR l.party_id = $3)
           WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status = 'running'
           GROUP BY e.id, e.connection_id, e.scope_ref
           ORDER BY e.id"#,
        ws,
        run,
        party
    )
    .fetch_all(db)
    .await
}

/// Matches of a finished read: each unapplied payment of a confirmed group customer against the
/// open invoices of the same customer in other entities, same currency, open = unapplied (SQL).
pub async fn store_matches(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    party: Option<Uuid>,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH d AS (
               SELECT r.id, r.kind, upper(r.currency_ref) AS cur, r.amount, r.qty, s.entity_id, l.party_id
               FROM group_run_sources s
               JOIN ext_records r ON r.workspace_id = s.workspace_id AND r.read_run_id = s.read_run_id
                    AND r.kind IN ('invoice', 'payment')
               JOIN group_party_links l ON l.workspace_id = s.workspace_id AND l.entity_id = s.entity_id
                    AND l.kind = 'customer' AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id
               WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.read_run_id IS NOT NULL
                 AND r.currency_ref IS NOT NULL AND ($3::uuid IS NULL OR l.party_id = $3))
           INSERT INTO group_ar_matches (workspace_id, group_run_id, payment_record_id,
               invoice_record_ids, customer_party_id, state)
           SELECT $1, $2, p.id, array_agg(i.id ORDER BY i.id), p.party_id,
                  CASE WHEN count(*) > 1 THEN 'ambiguous' ELSE 'single' END
           FROM d p
           JOIN d i ON i.kind = 'invoice' AND i.party_id = p.party_id AND i.entity_id <> p.entity_id
                AND i.cur = p.cur AND i.amount = p.qty
           WHERE p.kind = 'payment' AND p.qty > 0
           GROUP BY p.id, p.party_id
           ON CONFLICT DO NOTHING"#,
        ws,
        run,
        party
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One `payment_other_entity` case per `single` match (open once per subject), on the entity that
/// received the payment, citing its read run.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, run: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf20_group_ar', $2, sp.entity_id, 'pay:' || sp.entity_id || ':' || p.ext_id,
                  'payment_other_entity', sp.read_run_id,
                  jsonb_build_object('record_ids', jsonb_build_array(p.id, i.id),
                      'party_id', m.customer_party_id,
                      'summary', concat('Payment ', coalesce(p.raw->>'name', p.ext_id), ' (', p.qty::text,
                          ' ', p.currency_ref, ') probably for ', ei.legal_name, '''s invoice ',
                          coalesce(i.raw->>'name', i.ext_id)))
           FROM group_ar_matches m
           JOIN ext_records p ON p.workspace_id = m.workspace_id AND p.id = m.payment_record_id
           JOIN group_run_sources sp ON sp.workspace_id = m.workspace_id AND sp.group_run_id = m.group_run_id
                AND sp.read_run_id = p.read_run_id
           JOIN ext_records i ON i.workspace_id = m.workspace_id AND i.id = m.invoice_record_ids[1]
           JOIN group_run_sources si ON si.workspace_id = m.workspace_id AND si.group_run_id = m.group_run_id
                AND si.read_run_id = i.read_run_id
           JOIN group_entities ei ON ei.workspace_id = m.workspace_id AND ei.id = si.entity_id
           WHERE m.workspace_id = $1 AND m.group_run_id = $2 AND m.state = 'single'
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        run,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for open WF-20 cases (of `party`, or all) this run no longer
/// shows. Call only after a fully succeeded run (a missing entity proves nothing).
pub async fn resolve_gone(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    party: Option<Uuid>,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf20_group_ar'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND ($3::uuid IS NULL OR rc.evidence->>'party_id' = $3::text)
                 AND NOT EXISTS (
                     SELECT 1 FROM group_ar_matches m
                     JOIN ext_records p ON p.workspace_id = m.workspace_id AND p.id = m.payment_record_id
                     JOIN group_run_sources s ON s.workspace_id = m.workspace_id
                          AND s.group_run_id = m.group_run_id AND s.read_run_id = p.read_run_id
                     WHERE m.workspace_id = $1 AND m.group_run_id = $2
                       AND rc.subject_ref = 'pay:' || s.entity_id || ':' || p.ext_id)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM gone"#,
        ws,
        run,
        party
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One match as shown.
pub struct MatchRow {
    pub party_id: Uuid,
    pub party_label: String,
    pub state: String,
    pub payment: Value,
    pub invoices: Value,
    pub case_id: Option<Uuid>,
}

/// Matches of a run with their documents and the latest case of each payment.
pub async fn matches(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<MatchRow>, sqlx::Error> {
    sqlx::query_as!(
        MatchRow,
        r#"SELECT m.customer_party_id AS party_id, gp.label AS party_label, m.state,
                  jsonb_build_object('entity_id', sp.entity_id, 'record_id', p.id, 'ext_id', p.ext_id,
                      'label', coalesce(p.raw->>'name', p.ext_id), 'amount', coalesce(p.amount, p.qty)::text,
                      'unapplied', p.qty::text, 'currency_ref', p.currency_ref) AS "payment!",
                  (SELECT jsonb_agg(jsonb_build_object('entity_id', si.entity_id, 'record_id', i.id,
                              'ext_id', i.ext_id, 'label', coalesce(i.raw->>'name', i.ext_id),
                              'open', i.amount::text) ORDER BY i.ext_id)
                   FROM ext_records i
                   JOIN group_run_sources si ON si.workspace_id = i.workspace_id
                        AND si.group_run_id = m.group_run_id AND si.read_run_id = i.read_run_id
                   WHERE i.workspace_id = m.workspace_id AND i.id = ANY (m.invoice_record_ids)) AS "invoices!",
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = m.workspace_id AND rc.workflow_key = 'wf20_group_ar'
                     AND rc.subject_ref = 'pay:' || sp.entity_id || ':' || p.ext_id
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM group_ar_matches m
           JOIN group_parties gp ON gp.workspace_id = m.workspace_id AND gp.id = m.customer_party_id
           JOIN ext_records p ON p.workspace_id = m.workspace_id AND p.id = m.payment_record_id
           JOIN group_run_sources sp ON sp.workspace_id = m.workspace_id AND sp.group_run_id = m.group_run_id
                AND sp.read_run_id = p.read_run_id
           WHERE m.workspace_id = $1 AND m.group_run_id = $2
           ORDER BY gp.label, p.ext_id
           LIMIT 500"#,
        ws,
        run,
    )
    .fetch_all(db)
    .await
}

/// Typed payment and invoices of a match row.
pub fn match_docs(r: &MatchRow) -> Result<(GroupArPayment, Vec<GroupArInvoice>), sqlx::Error> {
    let p =
        serde_json::from_value(r.payment.clone()).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let i =
        serde_json::from_value(r.invoices.clone()).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    Ok((p, i))
}

/// The latest run with data (succeeded or partial) covering `party` (its own or an every-customer run).
pub async fn latest_finished(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Uuid,
) -> Result<Option<(Uuid, Option<NaiveDate>)>, sqlx::Error> {
    let r = sqlx::query!(
        r#"SELECT id, as_of FROM group_runs
           WHERE workspace_id = $1 AND workflow_key = 'wf20_group_ar' AND status IN ('succeeded', 'partial')
             AND (params->>'party_id' IS NULL OR params->>'party_id' = $2::uuid::text)
           ORDER BY created_at DESC, id DESC LIMIT 1"#,
        ws,
        party
    )
    .fetch_optional(db)
    .await?;
    Ok(r.map(|r| (r.id, r.as_of)))
}

/// `party`'s statement from run `run` at `as_of`: open invoices of its confirmed records per
/// currency, aged by due date (else invoice date) into 0-30 / 31-60 / 61-90 / 91+ days (SQL).
pub async fn statement(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    party: Uuid,
    as_of: NaiveDate,
) -> Result<Vec<GroupArCurrency>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"WITH it AS (
               SELECT s.entity_id, r.ext_id, coalesce(r.raw->>'name', r.ext_id) AS label, r.doc_date,
                      (r.raw->>'due_date')::date AS due_date, upper(r.currency_ref) AS cur, r.amount,
                      $4::date - coalesce((r.raw->>'due_date')::date, r.doc_date, $4::date) AS days
               FROM group_run_sources s
               JOIN ext_records r ON r.workspace_id = s.workspace_id AND r.read_run_id = s.read_run_id
                    AND r.kind = 'invoice'
               WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND r.amount > 0
                 AND r.currency_ref IS NOT NULL AND (r.doc_date IS NULL OR r.doc_date <= $4::date)
                 AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                             AND l.party_id = $3 AND l.entity_id = s.entity_id AND l.kind = 'customer'
                             AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id))
           SELECT cur AS "currency_ref!",
                  coalesce(sum(amount) FILTER (WHERE days <= 30), 0)::text AS "b0!",
                  coalesce(sum(amount) FILTER (WHERE days BETWEEN 31 AND 60), 0)::text AS "b31!",
                  coalesce(sum(amount) FILTER (WHERE days BETWEEN 61 AND 90), 0)::text AS "b61!",
                  coalesce(sum(amount) FILTER (WHERE days > 90), 0)::text AS "b91!",
                  sum(amount)::text AS "total!",
                  jsonb_agg(jsonb_build_object('entity_id', entity_id, 'ext_id', ext_id, 'label', label,
                      'doc_date', doc_date, 'due_date', due_date, 'open', amount::text, 'days', days)
                      ORDER BY days DESC, label) AS "items!"
           FROM it GROUP BY cur ORDER BY cur"#,
        ws,
        run,
        party,
        as_of
    )
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            let items: Vec<GroupArItem> =
                serde_json::from_value(r.items).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            Ok(GroupArCurrency {
                currency_ref: r.currency_ref,
                buckets: GroupArBuckets {
                    d0_30: r.b0,
                    d31_60: r.b31,
                    d61_90: r.b61,
                    d91: r.b91,
                },
                total: r.total,
                items,
            })
        })
        .collect()
}

/// One line of the `group_customer_statement` mail: a customer's open total and buckets in one
/// currency, from the latest finished every-customer run.
pub struct MailLine {
    pub party_label: String,
    pub currency_ref: String,
    pub total: String,
    pub overdue: String,
    pub as_of: DateTime<Utc>,
}

/// Mail lines (at most 50 customers), largest past-due first.
pub async fn mail_lines(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<MailLine>, sqlx::Error> {
    sqlx::query_as!(
        MailLine,
        r#"WITH g AS (SELECT id, coalesce(as_of, current_date) AS d, coalesce(finished_at, created_at) AS t
                      FROM group_runs
                      WHERE workspace_id = $1 AND workflow_key = 'wf20_group_ar' AND status IN ('succeeded', 'partial')
                        AND params->>'party_id' IS NULL
                      ORDER BY created_at DESC, id DESC LIMIT 1),
                it AS (SELECT l.party_id, upper(r.currency_ref) AS cur, r.amount,
                              g.d - coalesce((r.raw->>'due_date')::date, r.doc_date, g.d) AS days, g.t
                       FROM g
                       JOIN group_run_sources s ON s.workspace_id = $1 AND s.group_run_id = g.id
                       JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = s.read_run_id
                            AND r.kind = 'invoice'
                       JOIN group_party_links l ON l.workspace_id = $1 AND l.entity_id = s.entity_id
                            AND l.kind = 'customer' AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id
                       WHERE r.amount > 0 AND r.currency_ref IS NOT NULL)
           SELECT p.label AS party_label, it.cur AS "currency_ref!", sum(it.amount)::text AS "total!",
                  coalesce(sum(it.amount) FILTER (WHERE it.days > 0), 0)::text AS "overdue!",
                  max(it.t) AS "as_of!"
           FROM it JOIN group_parties p ON p.workspace_id = $1 AND p.id = it.party_id
           GROUP BY p.label, p.id, it.cur
           ORDER BY coalesce(sum(it.amount) FILTER (WHERE it.days > 0), 0) DESC, p.label, it.cur
           LIMIT 50"#,
        ws
    )
    .fetch_all(db)
    .await
}
