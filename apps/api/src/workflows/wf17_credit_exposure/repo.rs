//! WF-17 SQL. Every query filters `workspace_id`. Exposure = open invoices + open orders of the
//! party's confirmed records, summed per entity and currency at run end (`store_lines`) and
//! compared with the group limit at read time (`per_currency`), all in Postgres `numeric`.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{CreditExposureCurrency, CreditExposureEntity, CreditLimit};

/// A WF-17 group run and its party.
pub struct Run {
    pub id: Uuid,
    pub status: String,
    pub party_id: Uuid,
}

pub async fn run(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as!(
        Run,
        r#"SELECT id, status, (params->>'party_id')::uuid AS "party_id!"
           FROM group_runs
           WHERE workspace_id = $1 AND id = $2 AND workflow_key = 'wf17_credit_exposure'"#,
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// The party's latest run (the WF-08 credit line).
pub async fn latest_run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Uuid,
) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as!(
        Run,
        r#"SELECT id, status, (params->>'party_id')::uuid AS "party_id!"
           FROM group_runs
           WHERE workspace_id = $1 AND workflow_key = 'wf17_credit_exposure'
             AND params->>'party_id' = $2::uuid::text
           ORDER BY created_at DESC, id DESC LIMIT 1"#,
        ws,
        party
    )
    .fetch_optional(db)
    .await
}

/// Entities with the party's confirmed records, and why one is not read (Office: no open-balance
/// port yet, `not_supported`).
pub async fn targets(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Uuid,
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
                         AND l.party_id = $2 AND l.entity_id = e.id AND l.status = 'confirmed')
           ORDER BY e.legal_name, e.id"#,
        ws,
        party
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.skipped)).collect())
}

/// Exposure lines of a finished read: per entity and currency, the confirmed records' open
/// invoices and open orders (ERPNext orders less `per_billed`), `fresh` = source succeeded. An
/// entity without data now carries its last fresh lines, `fresh = false` (never assumed zero).
pub async fn store_lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    party: Uuid,
) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO credit_exposure_lines (workspace_id, group_run_id, party_id, entity_id,
               currency_ref, open_invoices, open_orders, fresh)
           SELECT $1, $2, $3, s.entity_id, r.currency_ref,
                  coalesce(sum(r.amount) FILTER (WHERE r.kind = 'invoice'), 0),
                  coalesce(sum(r.amount * (100 - least(coalesce((r.raw->>'per_billed')::numeric, 0), 100))
                               / 100) FILTER (WHERE r.kind = 'sales_order'), 0),
                  s.status = 'succeeded'
           FROM group_run_sources s
           JOIN ext_records r ON r.workspace_id = s.workspace_id AND r.read_run_id = s.read_run_id
           WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status IN ('succeeded', 'partial')
             AND r.kind IN ('invoice', 'sales_order') AND r.currency_ref IS NOT NULL
             AND r.amount IS NOT NULL
             AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                         AND l.party_id = $3 AND l.entity_id = s.entity_id
                         AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id)
           GROUP BY s.entity_id, r.currency_ref, s.status
           UNION ALL
           SELECT $1, $2, $3, s.entity_id, l.currency_ref, l.open_invoices, l.open_orders, false
           FROM group_run_sources s
           CROSS JOIN LATERAL (
               SELECT x.group_run_id FROM credit_exposure_lines x
               WHERE x.workspace_id = $1 AND x.party_id = $3 AND x.entity_id = s.entity_id
                 AND x.fresh AND x.group_run_id <> $2
               ORDER BY x.created_at DESC LIMIT 1) last
           JOIN credit_exposure_lines l ON l.workspace_id = $1 AND l.group_run_id = last.group_run_id
                AND l.entity_id = s.entity_id
           WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.status IN ('failed', 'skipped')"#,
        ws,
        run,
        party
    )
    .execute(db)
    .await?
    .rows_affected())
}

/// Exposure per currency against the party's group limits: every limit currency and every
/// currency with exposure. `over` (SQL): fresh exposure × 10^decimals > limit → true; within and
/// `complete` (every source succeeded) → false; otherwise null. `run` None = limits only.
pub async fn per_currency(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Option<Uuid>,
    party: Uuid,
    complete: bool,
) -> Result<Vec<CreditExposureCurrency>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"WITH lim AS (SELECT currency_ref, limit_minor, currency_decimals::int AS d
                        FROM group_credit_limits WHERE workspace_id = $1 AND party_id = $3),
                ln AS (SELECT currency_ref, entity_id, open_invoices, open_orders, fresh
                       FROM credit_exposure_lines WHERE workspace_id = $1 AND group_run_id = $2),
                erp AS (SELECT s.entity_id, sum(r.amount)::text AS erp_limit
                        FROM group_run_sources s
                        JOIN ext_records r ON r.workspace_id = s.workspace_id
                             AND r.read_run_id = s.read_run_id AND r.kind = 'partner'
                        WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND r.amount IS NOT NULL
                          AND EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                                      AND l.party_id = $3 AND l.entity_id = s.entity_id
                                      AND l.status = 'confirmed' AND l.ext_id = r.ext_id)
                        GROUP BY s.entity_id),
                cur AS (SELECT currency_ref FROM lim UNION SELECT currency_ref FROM ln),
                agg AS (SELECT c.currency_ref, lim.limit_minor, coalesce(lim.d, 2) AS d,
                               coalesce(sum(ln.open_invoices + ln.open_orders), 0) AS total,
                               coalesce(sum(ln.open_invoices + ln.open_orders) FILTER (WHERE ln.fresh), 0)
                                   AS fresh_total,
                               coalesce(jsonb_agg(jsonb_build_object(
                                   'entity_id', ln.entity_id,
                                   'open_invoices', round(ln.open_invoices, coalesce(lim.d, 2))::text,
                                   'open_orders', round(ln.open_orders, coalesce(lim.d, 2))::text,
                                   'fresh', ln.fresh, 'erp_limit', erp.erp_limit)
                                   ORDER BY ln.entity_id) FILTER (WHERE ln.entity_id IS NOT NULL),
                                   '[]') AS entities
                        FROM cur c
                        LEFT JOIN lim ON lim.currency_ref = c.currency_ref
                        LEFT JOIN ln ON ln.currency_ref = c.currency_ref
                        LEFT JOIN erp ON erp.entity_id = ln.entity_id
                        GROUP BY c.currency_ref, lim.limit_minor, lim.d)
           SELECT currency_ref AS "currency_ref!", limit_minor AS "limit_minor?", d AS "decimals!",
                  round(total, d)::text AS "exposure!",
                  CASE WHEN limit_minor IS NULL THEN NULL
                       WHEN fresh_total * power(10::numeric, d) > limit_minor THEN true
                       WHEN $4 THEN false END AS over,
                  entities AS "entities!"
           FROM agg ORDER BY currency_ref"#,
        ws,
        run,
        party,
        complete
    )
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            let entities: Vec<CreditExposureEntity> =
                serde_json::from_value(r.entities).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            Ok(CreditExposureCurrency {
                currency_ref: r.currency_ref,
                limit_minor: r.limit_minor,
                decimals: r.decimals,
                exposure: r.exposure,
                over: r.over,
                entities,
            })
        })
        .collect()
}

/// The party's group limits, by currency.
pub async fn limits(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    party: Uuid,
) -> Result<Vec<CreditLimit>, sqlx::Error> {
    sqlx::query_as!(
        CreditLimit,
        "SELECT currency_ref, limit_minor, currency_decimals FROM group_credit_limits
         WHERE workspace_id = $1 AND party_id = $2 ORDER BY currency_ref",
        ws,
        party
    )
    .fetch_all(db)
    .await
}

/// Full replace of the party's limits in `tx` (absent currencies removed).
pub async fn replace_limits(
    tx: &mut PgConnection,
    ws: Uuid,
    party: Uuid,
    rows: &[CreditLimit],
    user: Uuid,
) -> Result<(), sqlx::Error> {
    let cur: Vec<String> = rows.iter().map(|r| r.currency_ref.clone()).collect();
    let lim: Vec<i64> = rows.iter().map(|r| r.limit_minor).collect();
    let dec: Vec<i16> = rows.iter().map(|r| r.currency_decimals).collect();
    sqlx::query!(
        "DELETE FROM group_credit_limits WHERE workspace_id = $1 AND party_id = $2
           AND currency_ref <> ALL($3::text[])",
        ws,
        party,
        &cur
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO group_credit_limits (workspace_id, party_id, currency_ref, limit_minor,
             currency_decimals, updated_by)
         SELECT $1, $2, c, l, d, $6 FROM unnest($3::text[], $4::bigint[], $5::smallint[]) AS t (c, l, d)
         ON CONFLICT (workspace_id, party_id, currency_ref) DO UPDATE
         SET limit_minor = EXCLUDED.limit_minor, currency_decimals = EXCLUDED.currency_decimals,
             updated_by = EXCLUDED.updated_by, updated_at = now()",
        ws,
        party,
        &cur,
        &lim,
        &dec,
        user
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The confirmed group customer behind a WF-08 plan's order (the order's customer record in an
/// entity on the plan's connection), if any.
pub async fn plan_party(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    plan: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT l.party_id
         FROM dispatch_plans p
         JOIN ext_read_runs rr ON rr.workspace_id = p.workspace_id AND rr.id = p.read_run_id
         JOIN ext_records r ON r.workspace_id = p.workspace_id AND r.read_run_id = p.read_run_id
              AND r.kind = 'sales_order'
         JOIN group_entities e ON e.workspace_id = p.workspace_id AND e.connection_id = rr.connection_id
         JOIN group_party_links l ON l.workspace_id = p.workspace_id AND l.entity_id = e.id
              AND l.kind = 'customer' AND l.status = 'confirmed' AND l.ext_id = r.parent_ext_id
         WHERE p.workspace_id = $1 AND p.id = $2
         ORDER BY l.party_id LIMIT 1",
        ws,
        plan
    )
    .fetch_optional(db)
    .await
}
