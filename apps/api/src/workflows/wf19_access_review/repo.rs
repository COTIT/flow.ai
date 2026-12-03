//! WF-19 SQL: rights and conflict rules (full replace), conflict lines of a run (confirmed persons'
//! active grants only), cases, and the run view. Every query filters `workspace_id`.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{AccessGrantRef, AccessRight, AccessRule, RightInput, RuleInput};

/// One line per confirmed person holding both rights of a rule through active grants of this
/// run's reads (any entities, one or several).
pub async fn fill_lines(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH g AS (
               SELECT l.party_id, ag.right_id, x.id AS record_id, s.entity_id
               FROM group_run_sources s
               JOIN ext_records x ON x.workspace_id = s.workspace_id AND x.read_run_id = s.read_run_id
                    AND x.kind = 'user_grant' AND x.state = 'active'
               JOIN access_right_grants ag ON ag.workspace_id = s.workspace_id AND ag.entity_id = s.entity_id
                    AND ag.grant_ext_id = substr(x.ext_id, char_length(x.parent_ext_id) + 2)
               JOIN group_party_links l ON l.workspace_id = s.workspace_id AND l.kind = 'person'
                    AND l.status = 'confirmed' AND l.entity_id = s.entity_id AND l.ext_id = x.parent_ext_id
               WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.read_run_id IS NOT NULL)
           INSERT INTO access_review_lines (workspace_id, group_run_id, person_party_id, rule_id,
               record_ids, entity_ids)
           SELECT $1, $2, g.party_id, r.id, array_agg(DISTINCT g.record_id), array_agg(DISTINCT g.entity_id)
           FROM access_conflict_rules r
           JOIN g ON g.right_id IN (r.right_a_id, r.right_b_id)
           WHERE r.workspace_id = $1
           GROUP BY g.party_id, r.id
           HAVING count(DISTINCT g.right_id) = 2
           ON CONFLICT DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// One `access_conflict` case per line (open once per subject), on the first entity of the
/// line by name, citing that entity's read run.
pub async fn open_cases(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
               reason, read_run_id, evidence)
           SELECT $1, 'wf19_access_review', $2, first.entity_id,
                  'access:' || a.person_party_id || ':' || a.rule_id, 'access_conflict', first.read_run_id,
                  jsonb_build_object('record_ids', to_jsonb(a.record_ids),
                      'summary', concat_ws(' · ', p.label, r.label),
                      'entity_count', cardinality(a.entity_ids))
           FROM access_review_lines a
           JOIN group_parties p ON p.workspace_id = a.workspace_id AND p.id = a.person_party_id
           JOIN access_conflict_rules r ON r.workspace_id = a.workspace_id AND r.id = a.rule_id
           CROSS JOIN LATERAL (
               SELECT s.entity_id, s.read_run_id
               FROM group_run_sources s
               JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
               WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.entity_id = ANY (a.entity_ids)
                 AND s.read_run_id IS NOT NULL
               ORDER BY e.legal_name, e.id LIMIT 1) first
           WHERE a.workspace_id = $1 AND a.group_run_id = $2
           ON CONFLICT (workspace_id, workflow_key, subject_ref, reason)
               WHERE status IN ('open', 'awaiting_correction') DO NOTHING"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// System move to `resolved_verified` for open WF-19 cases this run no longer shows. Call only
/// after a fully succeeded run (a missing entity proves nothing).
pub async fn resolve_gone(tx: &mut PgConnection, ws: Uuid, gr: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH gone AS (
               UPDATE review_cases rc SET status = 'resolved_verified', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf19_access_review'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND NOT EXISTS (
                     SELECT 1 FROM access_review_lines a
                     WHERE a.workspace_id = $1 AND a.group_run_id = $2
                       AND rc.subject_ref = 'access:' || a.person_party_id || ':' || a.rule_id)
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'resolve_verified', 'system' FROM gone"#,
        ws,
        gr,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// A WF-19 group run.
#[derive(Debug)]
pub struct RunRow {
    pub id: Uuid,
    pub status: String,
    /// A NetSuite entity is part of the group (its roles read is UNVERIFIED, W2-L12).
    pub has_netsuite: bool,
}

/// The run, `None` for unknown, foreign or another workflow's id.
pub async fn run(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Option<RunRow>, sqlx::Error> {
    sqlx::query_as!(
        RunRow,
        r#"SELECT g.id, g.status,
                  EXISTS (SELECT 1 FROM group_run_sources s
                          JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
                          JOIN integration_connections c ON c.workspace_id = e.workspace_id
                               AND c.id = e.connection_id
                          WHERE s.workspace_id = g.workspace_id AND s.group_run_id = g.id
                            AND c.provider = 'netsuite') AS "has_netsuite!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.id = $2 AND g.workflow_key = 'wf19_access_review'"#,
        ws,
        gr,
    )
    .fetch_optional(db)
    .await
}

/// Person links waiting for a person.
pub async fn suggested_links(db: impl PgExecutor<'_>, ws: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM group_party_links
           WHERE workspace_id = $1 AND kind = 'person' AND status = 'suggested'"#,
        ws,
    )
    .fetch_one(db)
    .await
}

/// One grant inside a line (from its `user_grant` record).
#[derive(Debug, Deserialize)]
pub struct GrantRow {
    pub entity_id: Uuid,
    pub grant_ext_id: String,
    pub user_ext_id: String,
}

/// One line as shown.
#[derive(Debug)]
pub struct LineRow {
    pub person_party_id: Uuid,
    pub person_label: String,
    pub rule_id: Uuid,
    pub rule_label: String,
    pub grants: Value,
    pub case_id: Option<Uuid>,
}

/// Lines of a run with their grants and the latest case of each subject.
pub async fn lines(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    gr: Uuid,
) -> Result<Vec<LineRow>, sqlx::Error> {
    sqlx::query_as!(
        LineRow,
        r#"SELECT a.person_party_id, p.label AS person_label, a.rule_id, r.label AS rule_label,
                  coalesce((SELECT jsonb_agg(jsonb_build_object('entity_id', s.entity_id,
                                'grant_ext_id', substr(x.ext_id, char_length(x.parent_ext_id) + 2),
                                'user_ext_id', x.parent_ext_id) ORDER BY s.entity_id, x.ext_id)
                            FROM ext_records x
                            JOIN group_run_sources s ON s.workspace_id = x.workspace_id
                                 AND s.group_run_id = a.group_run_id AND s.read_run_id = x.read_run_id
                            WHERE x.workspace_id = a.workspace_id AND x.id = ANY (a.record_ids)), '[]')
                      AS "grants!",
                  (SELECT rc.id FROM review_cases rc
                   WHERE rc.workspace_id = a.workspace_id AND rc.workflow_key = 'wf19_access_review'
                     AND rc.subject_ref = 'access:' || a.person_party_id || ':' || a.rule_id
                   ORDER BY rc.created_at DESC LIMIT 1) AS case_id
           FROM access_review_lines a
           JOIN group_parties p ON p.workspace_id = a.workspace_id AND p.id = a.person_party_id
           JOIN access_conflict_rules r ON r.workspace_id = a.workspace_id AND r.id = a.rule_id
           WHERE a.workspace_id = $1 AND a.group_run_id = $2
           ORDER BY p.label, r.label
           LIMIT 500"#,
        ws,
        gr,
    )
    .fetch_all(db)
    .await
}

/// Runs of `ws`, newest first, with the total.
#[derive(Debug)]
pub struct SummaryRow {
    pub group_run_id: Uuid,
    pub status: String,
    pub conflicts: i64,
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
        r#"SELECT g.id AS group_run_id, g.status,
                  (SELECT count(*) FROM access_review_lines a
                   WHERE a.workspace_id = g.workspace_id AND a.group_run_id = g.id) AS "conflicts!",
                  g.created_at, count(*) OVER () AS "total!"
           FROM group_runs g
           WHERE g.workspace_id = $1 AND g.workflow_key = 'wf19_access_review'
           ORDER BY g.created_at DESC, g.id DESC
           LIMIT $2 OFFSET $3"#,
        ws,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// The workspace's rights with their grants, by label.
pub async fn rights(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<AccessRight>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT r.id, r.label,
                  coalesce((SELECT jsonb_agg(jsonb_build_object('entity_id', g.entity_id,
                                'grant_ext_id', g.grant_ext_id) ORDER BY g.entity_id, g.grant_ext_id)
                            FROM access_right_grants g
                            WHERE g.workspace_id = r.workspace_id AND g.right_id = r.id), '[]') AS "grants!"
           FROM access_rights r WHERE r.workspace_id = $1 ORDER BY lower(r.label)"#,
        ws,
    )
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|r| {
            let grants: Vec<AccessGrantRef> =
                serde_json::from_value(r.grants).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            Ok(AccessRight {
                id: r.id,
                label: r.label,
                grants,
            })
        })
        .collect()
}

/// The workspace's conflict rules.
pub async fn rules(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<AccessRule>, sqlx::Error> {
    sqlx::query_as!(
        AccessRule,
        "SELECT id, right_a_id, right_b_id, label FROM access_conflict_rules
         WHERE workspace_id = $1 ORDER BY lower(label), id",
        ws,
    )
    .fetch_all(db)
    .await
}

/// Entity ids in `ids` that are not this workspace's.
pub async fn foreign_entities(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT x.id AS "id!" FROM unnest($2::uuid[]) AS x(id)
           WHERE NOT EXISTS (SELECT 1 FROM group_entities e WHERE e.workspace_id = $1 AND e.id = x.id)"#,
        ws,
        ids,
    )
    .fetch_all(db)
    .await
}

/// Full replace: rights by label (a kept label keeps its id), all grants, rules by right pair.
/// Open cases of a removed rule are superseded.
pub async fn replace(
    tx: &mut PgConnection,
    ws: Uuid,
    rights: &[RightInput],
    rules: &[RuleInput],
) -> Result<(), sqlx::Error> {
    let labels: Vec<String> = rights.iter().map(|r| r.label.clone()).collect();
    sqlx::query!(
        "DELETE FROM access_rights WHERE workspace_id = $1
           AND lower(label) <> ALL (SELECT lower(x) FROM unnest($2::text[]) AS x)",
        ws,
        &labels,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO access_rights (workspace_id, label)
         SELECT $1, x FROM unnest($2::text[]) AS x
         ON CONFLICT (workspace_id, lower(label)) DO UPDATE SET label = excluded.label, updated_at = now()",
        ws,
        &labels,
    )
    .execute(&mut *tx)
    .await?;
    let (gl, (ge, gx)): (Vec<String>, (Vec<Uuid>, Vec<String>)) = rights
        .iter()
        .flat_map(|r| {
            r.grants
                .iter()
                .map(|(e, g)| (r.label.clone(), (*e, g.clone())))
        })
        .unzip();
    sqlx::query!(
        "DELETE FROM access_right_grants WHERE workspace_id = $1",
        ws
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO access_right_grants (workspace_id, right_id, entity_id, grant_ext_id)
         SELECT $1, r.id, x.e, x.g
         FROM unnest($2::text[], $3::uuid[], $4::text[]) AS x(l, e, g)
         JOIN access_rights r ON r.workspace_id = $1 AND lower(r.label) = lower(x.l)",
        ws,
        &gl,
        &ge,
        &gx,
    )
    .execute(&mut *tx)
    .await?;
    let (ra, (rb, rl)): (Vec<String>, (Vec<String>, Vec<String>)) = rules
        .iter()
        .map(|r| (r.right_a.clone(), (r.right_b.clone(), r.label.clone())))
        .unzip();
    let kept: Vec<Uuid> = sqlx::query_scalar!(
        r#"INSERT INTO access_conflict_rules (workspace_id, right_a_id, right_b_id, label)
           SELECT $1, least(a.id, b.id), greatest(a.id, b.id), x.l
           FROM unnest($2::text[], $3::text[], $4::text[]) AS x(a, b, l)
           JOIN access_rights a ON a.workspace_id = $1 AND lower(a.label) = lower(x.a)
           JOIN access_rights b ON b.workspace_id = $1 AND lower(b.label) = lower(x.b)
           ON CONFLICT (workspace_id, right_a_id, right_b_id)
               DO UPDATE SET label = excluded.label, updated_at = now()
           RETURNING id"#,
        ws,
        &ra,
        &rb,
        &rl,
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM access_conflict_rules WHERE workspace_id = $1 AND id <> ALL ($2::uuid[])",
        ws,
        &kept,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"WITH moved AS (
               UPDATE review_cases rc SET status = 'superseded', updated_at = now()
               WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf19_access_review'
                 AND rc.status IN ('open', 'awaiting_correction')
                 AND NOT EXISTS (SELECT 1 FROM access_conflict_rules r WHERE r.workspace_id = $1
                                 AND r.id::text = split_part(rc.subject_ref, ':', 3))
               RETURNING rc.id)
           INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind)
           SELECT $1, id, 'supersede', 'system' FROM moved"#,
        ws,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
