//! WF-12 SQL (contracts §16.7): pack rows, the per-account sums (`INSERT … SELECT`), entity checks
//! (balanced, mapped), readiness, staleness, and the read-time totals per group account and
//! currency. Every query filters `workspace_id`; amounts stay `numeric` in SQL.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// One active entity as the job reads it.
#[derive(Debug)]
pub struct EntityRow {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub scope_ref: String,
    pub functional_currency_ref: String,
}

/// Active entities of `ws`, by legal name.
pub async fn active_entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
) -> Result<Vec<EntityRow>, sqlx::Error> {
    sqlx::query_as!(
        EntityRow,
        "SELECT id, connection_id, scope_ref, functional_currency_ref FROM group_entities
         WHERE workspace_id = $1 AND status = 'active' ORDER BY legal_name, id",
        ws,
    )
    .fetch_all(db)
    .await
}

/// The pack of a new group run; returns its id.
pub async fn insert_pack(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    group_run: Uuid,
    period_end: NaiveDate,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO close_packs (workspace_id, group_run_id, period_end) VALUES ($1, $2, $3)
         ON CONFLICT (group_run_id) DO UPDATE SET updated_at = close_packs.updated_at
         RETURNING id",
        ws,
        group_run,
        period_end,
    )
    .fetch_one(db)
    .await
}

/// A pack with its group run status.
#[derive(Debug)]
pub struct PackRow {
    pub id: Uuid,
    pub group_run_id: Uuid,
    pub period_end: NaiveDate,
    pub status: String,
    pub run_status: String,
    pub created_at: DateTime<Utc>,
}

/// The pack of `group_run`.
pub async fn pack(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    group_run: Uuid,
) -> Result<Option<PackRow>, sqlx::Error> {
    sqlx::query_as!(
        PackRow,
        "SELECT p.id, p.group_run_id, p.period_end, p.status, g.status AS run_status, p.created_at
         FROM close_packs p
         JOIN group_runs g ON g.workspace_id = p.workspace_id AND g.id = p.group_run_id
         WHERE p.workspace_id = $1 AND p.group_run_id = $2",
        ws,
        group_run,
    )
    .fetch_optional(db)
    .await
}

/// The pack `id`.
pub async fn pack_by_id(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<PackRow>, sqlx::Error> {
    sqlx::query_as!(
        PackRow,
        "SELECT p.id, p.group_run_id, p.period_end, p.status, g.status AS run_status, p.created_at
         FROM close_packs p
         JOIN group_runs g ON g.workspace_id = p.workspace_id AND g.id = p.group_run_id
         WHERE p.workspace_id = $1 AND p.id = $2",
        ws,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Fill the pack from its finished sources in two `INSERT … SELECT`s: closing debit/credit per
/// entity account and currency (sum of `amount` = debit − credit, zero balances left out, the
/// group account mapped at fill time or NULL), then each entity's status: `missing` (no full
/// read), `unbalanced` (debits ≠ credits in a currency), `unmapped`, else `fetched`.
pub async fn fill(tx: &mut PgConnection, ws: Uuid, pack: &PackRow) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO close_pack_lines (workspace_id, pack_id, entity_id, account_ext_id,
               group_account_id, currency_ref, debit, credit)
           SELECT $1, $2, s.entity_id, x.item_ref, m.group_account_id, x.currency_ref,
                  greatest(sum(x.amount), 0), greatest(-sum(x.amount), 0)
           FROM group_run_sources s
           JOIN ext_records x ON x.workspace_id = s.workspace_id AND x.read_run_id = s.read_run_id
                AND x.kind IN ('gl_line', 'tb_line') AND x.amount IS NOT NULL
                AND x.currency_ref IS NOT NULL AND char_length(x.item_ref) BETWEEN 1 AND 100
           LEFT JOIN group_account_maps m ON m.workspace_id = s.workspace_id
                AND m.entity_id = s.entity_id AND m.account_ext_id = x.item_ref
           WHERE s.workspace_id = $1 AND s.group_run_id = $3 AND s.status = 'succeeded'
           GROUP BY s.entity_id, x.item_ref, m.group_account_id, x.currency_ref
           HAVING sum(x.amount) <> 0
           ON CONFLICT (pack_id, entity_id, account_ext_id, currency_ref) DO NOTHING"#,
        ws,
        pack.id,
        pack.group_run_id,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO close_pack_entities (workspace_id, pack_id, entity_id, read_run_id, status)
           SELECT $1, $2, s.entity_id, s.read_run_id,
                  CASE WHEN s.status <> 'succeeded' THEN 'missing'
                       WHEN EXISTS (SELECT 1 FROM close_pack_lines l
                                    WHERE l.workspace_id = $1 AND l.pack_id = $2 AND l.entity_id = s.entity_id
                                    GROUP BY l.currency_ref HAVING sum(l.debit) <> sum(l.credit))
                            THEN 'unbalanced'
                       WHEN EXISTS (SELECT 1 FROM close_pack_lines l
                                    WHERE l.workspace_id = $1 AND l.pack_id = $2 AND l.entity_id = s.entity_id
                                      AND l.group_account_id IS NULL)
                            THEN 'unmapped'
                       ELSE 'fetched' END
           FROM group_run_sources s
           WHERE s.workspace_id = $1 AND s.group_run_id = $3
           ON CONFLICT (pack_id, entity_id) DO NOTHING"#,
        ws,
        pack.id,
        pack.group_run_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Set the pack `ready` (every entity `fetched`) or `collecting`, then mark earlier packs of the
/// same period `stale` when an entity read in both now shows other balances (the ledger changed
/// after their fetch). Returns the pack's status.
pub async fn settle(
    tx: &mut PgConnection,
    ws: Uuid,
    pack: &PackRow,
) -> Result<String, sqlx::Error> {
    let status = sqlx::query_scalar!(
        r#"UPDATE close_packs p
           SET status = CASE WHEN EXISTS (SELECT 1 FROM close_pack_entities e
                                          WHERE e.workspace_id = $1 AND e.pack_id = p.id)
                              AND NOT EXISTS (SELECT 1 FROM close_pack_entities e
                                              WHERE e.workspace_id = $1 AND e.pack_id = p.id
                                                AND e.status <> 'fetched')
                             THEN 'ready' ELSE 'collecting' END,
               updated_at = now()
           WHERE p.workspace_id = $1 AND p.id = $2
           RETURNING p.status"#,
        ws,
        pack.id,
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        r#"UPDATE close_packs o SET status = 'stale', updated_at = now()
           WHERE o.workspace_id = $1 AND o.period_end = $3 AND o.id <> $2 AND o.status <> 'stale'
             AND o.created_at <= $4
             AND EXISTS (
               SELECT 1 FROM close_pack_entities eo
               JOIN close_pack_entities en ON en.workspace_id = eo.workspace_id AND en.pack_id = $2
                    AND en.entity_id = eo.entity_id AND en.status <> 'missing'
               WHERE eo.workspace_id = $1 AND eo.pack_id = o.id AND eo.status <> 'missing'
                 AND EXISTS (
                   (SELECT account_ext_id, currency_ref, debit, credit FROM close_pack_lines
                    WHERE workspace_id = $1 AND pack_id = o.id AND entity_id = eo.entity_id
                    EXCEPT
                    SELECT account_ext_id, currency_ref, debit, credit FROM close_pack_lines
                    WHERE workspace_id = $1 AND pack_id = $2 AND entity_id = eo.entity_id)
                   UNION ALL
                   (SELECT account_ext_id, currency_ref, debit, credit FROM close_pack_lines
                    WHERE workspace_id = $1 AND pack_id = $2 AND entity_id = eo.entity_id
                    EXCEPT
                    SELECT account_ext_id, currency_ref, debit, credit FROM close_pack_lines
                    WHERE workspace_id = $1 AND pack_id = o.id AND entity_id = eo.entity_id)))"#,
        ws,
        pack.id,
        pack.period_end,
        pack.created_at,
    )
    .execute(&mut *tx)
    .await?;
    Ok(status)
}

/// One entity of a pack as shown.
#[derive(Debug)]
pub struct EntityLine {
    pub entity_id: Uuid,
    pub entity_label: String,
    pub status: String,
    pub as_of: Option<DateTime<Utc>>,
    pub unmapped_accounts: Vec<String>,
}

/// Entities of a pack with their data age and unmapped accounts, by label.
pub async fn entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pack: Uuid,
) -> Result<Vec<EntityLine>, sqlx::Error> {
    sqlx::query_as!(
        EntityLine,
        r#"SELECT e.entity_id, g.legal_name AS entity_label, e.status, s.fetched_at AS as_of,
                  coalesce((SELECT array_agg(l.account_ext_id ORDER BY l.account_ext_id)
                            FROM close_pack_lines l
                            WHERE l.workspace_id = e.workspace_id AND l.pack_id = e.pack_id
                              AND l.entity_id = e.entity_id AND l.group_account_id IS NULL),
                           '{}') AS "unmapped_accounts!"
           FROM close_pack_entities e
           JOIN close_packs p ON p.workspace_id = e.workspace_id AND p.id = e.pack_id
           JOIN group_entities g ON g.workspace_id = e.workspace_id AND g.id = e.entity_id
           LEFT JOIN group_run_sources s ON s.workspace_id = e.workspace_id
                AND s.group_run_id = p.group_run_id AND s.entity_id = e.entity_id
           WHERE e.workspace_id = $1 AND e.pack_id = $2
           ORDER BY g.legal_name, e.entity_id"#,
        ws,
        pack,
    )
    .fetch_all(db)
    .await
}

/// One group trial-balance row: a group account (NULL = unmapped) in one currency.
#[derive(Debug)]
pub struct TotalRow {
    pub group_account_id: Option<Uuid>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub currency_ref: String,
    pub debit: String,
    pub credit: String,
}

/// Group TB at read time: `GROUP BY group account, currency` over `fetched` and `unmapped`
/// entities (an unbalanced entity is shown, not totalled). No conversion between currencies.
pub async fn totals(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    pack: Uuid,
) -> Result<Vec<TotalRow>, sqlx::Error> {
    sqlx::query_as!(
        TotalRow,
        r#"SELECT l.group_account_id, a.code AS "code?", a.name AS "name?", l.currency_ref,
                  sum(l.debit)::text AS "debit!", sum(l.credit)::text AS "credit!"
           FROM close_pack_lines l
           JOIN close_pack_entities e ON e.workspace_id = l.workspace_id AND e.pack_id = l.pack_id
                AND e.entity_id = l.entity_id AND e.status IN ('fetched', 'unmapped')
           LEFT JOIN group_accounts a ON a.workspace_id = l.workspace_id AND a.id = l.group_account_id
           WHERE l.workspace_id = $1 AND l.pack_id = $2
           GROUP BY l.group_account_id, a.code, a.name, l.currency_ref
           ORDER BY a.code NULLS LAST, l.currency_ref"#,
        ws,
        pack,
    )
    .fetch_all(db)
    .await
}

/// One elimination proposal: WF-09 matched balance between two entities in one currency.
#[derive(Debug)]
pub struct EliminationRow {
    pub ic_recon_run_id: Uuid,
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub currency_ref: String,
    pub amount: String,
}

/// Eliminations for `period_end`: the newest finished WF-09 run per entity pair of that period,
/// `matched` lines of side a summed per currency. A list only; nothing is posted (D-W10).
pub async fn eliminations(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    period_end: NaiveDate,
) -> Result<Vec<EliminationRow>, sqlx::Error> {
    sqlx::query_as!(
        EliminationRow,
        r#"WITH r AS (
               SELECT DISTINCT ON (ir.entity_id, ir.counterparty_entity_id)
                      ir.id, ir.group_run_id, ir.entity_id, ir.counterparty_entity_id
               FROM ic_recon_runs ir
               JOIN group_runs g ON g.workspace_id = ir.workspace_id AND g.id = ir.group_run_id
               WHERE ir.workspace_id = $1 AND ir.period_end = $2 AND g.status IN ('succeeded', 'partial')
               ORDER BY ir.entity_id, ir.counterparty_entity_id, g.created_at DESC, ir.id DESC)
           SELECT r.group_run_id AS ic_recon_run_id, r.entity_id, r.counterparty_entity_id,
                  l.currency_ref, sum(l.amount)::text AS "amount!"
           FROM r
           JOIN ic_recon_lines l ON l.workspace_id = $1 AND l.run_id = r.id
                AND l.result = 'matched' AND l.side = 'a'
           GROUP BY r.group_run_id, r.entity_id, r.counterparty_entity_id, l.currency_ref
           ORDER BY r.entity_id, r.counterparty_entity_id, l.currency_ref"#,
        ws,
        period_end,
    )
    .fetch_all(db)
    .await
}

/// Open WF-09 cases of runs for `period_end` (IC differences still to clear).
pub async fn open_ic_cases(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    period_end: NaiveDate,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM review_cases rc
           JOIN group_runs g ON g.workspace_id = rc.workspace_id AND g.id = rc.group_run_id
           WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf09_ic_recon'
             AND rc.status IN ('open', 'awaiting_correction') AND g.as_of = $2"#,
        ws,
        period_end,
    )
    .fetch_one(db)
    .await
}

/// Count of `ws` entities that are active.
pub async fn active_count(db: impl PgExecutor<'_>, ws: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM group_entities WHERE workspace_id = $1 AND status = 'active'"#,
        ws,
    )
    .fetch_one(db)
    .await
}
