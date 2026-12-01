//! Y4 group runs (contracts §16.4): one multi-entity answer, one read run per entity. `start`
//! dedupes a running question by `params_hash` (sha256 in SQL); `finish` sets the run status
//! from its sources in SQL. Shared by every wave-2 read workflow.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgExecutor;
use utoipa::ToSchema;
use uuid::Uuid;

/// One entity's part of a group run: its data age and why it is missing, if it is.
#[derive(Debug, Serialize, ToSchema)]
pub struct GroupRunSource {
    pub entity_id: Uuid,
    pub entity_label: String,
    /// `running`, `succeeded`, `partial`, `failed` or `skipped`.
    pub status: String,
    /// `entity_paused`, `connection_inactive`, `not_supported`, `row_ceiling`, `page_limit`, `read_failed`.
    #[schema(required = true)]
    pub reason: Option<String>,
    /// When this entity's data was read (the read run's finish).
    #[schema(required = true)]
    pub as_of: Option<DateTime<Utc>>,
}

/// Start a run, or return the one already running for the same question. `true` = new.
pub async fn start(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    key: &str,
    as_of: Option<NaiveDate>,
    params: &Value,
    user: Option<Uuid>,
) -> Result<(Uuid, bool), sqlx::Error> {
    let row = sqlx::query!(
        r#"WITH h AS (SELECT encode(sha256(convert_to($2 || $4::jsonb::text, 'UTF8')), 'hex') AS hash),
                ins AS (INSERT INTO group_runs (workspace_id, workflow_key, as_of, params, params_hash,
                            requested_by)
                        SELECT $1, $2, $3, $4, h.hash, $5 FROM h
                        ON CONFLICT (workspace_id, workflow_key, params_hash) WHERE status = 'running'
                        DO NOTHING RETURNING id)
           SELECT id AS "id!", true AS "new!" FROM ins
           UNION ALL
           SELECT g.id, false FROM group_runs g, h
           WHERE g.workspace_id = $1 AND g.workflow_key = $2 AND g.params_hash = h.hash
             AND g.status = 'running' AND NOT EXISTS (SELECT 1 FROM ins)
           LIMIT 1"#,
        ws,
        key,
        as_of,
        params,
        user,
    )
    .fetch_one(db)
    .await?;
    Ok((row.id, row.new))
}

/// Add one entity to a run: `running`, or `skipped` with its reason.
pub async fn add_source(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    entity: Uuid,
    skipped: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO group_run_sources (workspace_id, group_run_id, entity_id, status, reason)
         VALUES ($1, $2, $3, CASE WHEN $4::text IS NULL THEN 'running' ELSE 'skipped' END, $4)
         ON CONFLICT (group_run_id, entity_id) DO NOTHING",
        ws,
        run,
        entity,
        skipped,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Close one running source with its read run; `fetched_at` = the read run's finish.
pub async fn finish_source(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
    entity: Uuid,
    read_run: Option<Uuid>,
    status: &str,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE group_run_sources s SET status = $5, reason = $6, read_run_id = $4,
             fetched_at = (SELECT coalesce(r.finished_at, now()) FROM ext_read_runs r
                           WHERE r.workspace_id = $1 AND r.id = $4)
         WHERE s.workspace_id = $1 AND s.group_run_id = $2 AND s.entity_id = $3
           AND s.status = 'running'",
        ws,
        run,
        entity,
        read_run,
        status,
        reason,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Finish the run from its sources: all succeeded → succeeded; some data → partial; none → failed.
pub async fn finish(db: impl PgExecutor<'_>, ws: Uuid, run: Uuid) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!(
        r#"WITH s AS (SELECT CASE WHEN bool_and(status = 'succeeded') THEN 'succeeded'
                                  WHEN bool_or(status IN ('succeeded', 'partial')) THEN 'partial'
                                  ELSE 'failed' END AS st
                      FROM group_run_sources WHERE workspace_id = $1 AND group_run_id = $2)
           UPDATE group_runs g SET status = s.st, finished_at = now(), updated_at = now(),
               error_class = CASE WHEN s.st = 'failed' THEN coalesce(
                   (SELECT r.error_class FROM group_run_sources x
                    JOIN ext_read_runs r ON r.workspace_id = x.workspace_id AND r.id = x.read_run_id
                    WHERE x.workspace_id = $1 AND x.group_run_id = $2 AND r.error_class IS NOT NULL
                    LIMIT 1), 'unknown') END
           FROM s WHERE g.workspace_id = $1 AND g.id = $2 AND g.status = 'running'
           RETURNING g.status"#,
        ws,
        run,
    )
    .fetch_one(db)
    .await
}

/// Sources of a run with entity labels, by label.
pub async fn sources(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    run: Uuid,
) -> Result<Vec<GroupRunSource>, sqlx::Error> {
    sqlx::query_as!(
        GroupRunSource,
        "SELECT s.entity_id, e.legal_name AS entity_label, s.status, s.reason, s.fetched_at AS as_of
         FROM group_run_sources s
         JOIN group_entities e ON e.workspace_id = s.workspace_id AND e.id = s.entity_id
         WHERE s.workspace_id = $1 AND s.group_run_id = $2
         ORDER BY e.legal_name, s.entity_id",
        ws,
        run,
    )
    .fetch_all(db)
    .await
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    /// Workspace, connection, two entities.
    async fn fx(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
        sqlx::query_as(
            "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('g@x.io', 'G', 'R', 'x') RETURNING id),
                  w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'g', id FROM u RETURNING id),
                  c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                        SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
                  a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                            functional_currency_ref, created_by)
                        SELECT c.workspace_id, c.id, '1', 'A', 'USD', u.id FROM c, u RETURNING id),
                  b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                            functional_currency_ref, created_by)
                        SELECT c.workspace_id, c.id, '2', 'B', 'USD', u.id FROM c, u RETURNING id)
             SELECT c.workspace_id, c.id, a.id, b.id FROM c, a, b",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn read_run(pool: &PgPool, ws: Uuid, conn: Uuid, status: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at,
                 error_class)
             VALUES ($1, $2, 'wf09_ic_recon', $3, now(), CASE WHEN $3 = 'failed' THEN 'auth' END)
             RETURNING id",
        )
        .bind(ws)
        .bind(conn)
        .bind(status)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn start_dedupes_running_question(pool: PgPool) {
        let (ws, ..) = fx(&pool).await;
        let p = json!({"entity_id": "x", "period_end": "2026-10-31"});
        let (a, new) = start(&pool, ws, "wf09_ic_recon", None, &p, None)
            .await
            .unwrap();
        assert!(new);
        let (b, new) = start(&pool, ws, "wf09_ic_recon", None, &p, None)
            .await
            .unwrap();
        assert_eq!((a, new), (b, false));
        let (c, new) = start(&pool, ws, "wf09_ic_recon", None, &json!({"other": 1}), None)
            .await
            .unwrap();
        assert!(new && c != a);
        finish(&pool, ws, a).await.unwrap();
        let (d, new) = start(&pool, ws, "wf09_ic_recon", None, &p, None)
            .await
            .unwrap();
        assert!(new && d != a, "a finished run frees the question");
    }

    #[sqlx::test]
    async fn finish_status_from_sources(pool: PgPool) {
        let (ws, conn, ea, eb) = fx(&pool).await;
        let p = |n: i32| json!({ "n": n });
        // all succeeded
        let (r, _) = start(&pool, ws, "wf09_ic_recon", None, &p(1), None)
            .await
            .unwrap();
        for e in [ea, eb] {
            add_source(&pool, ws, r, e, None).await.unwrap();
            let rr = read_run(&pool, ws, conn, "succeeded").await;
            finish_source(&pool, ws, r, e, Some(rr), "succeeded", None)
                .await
                .unwrap();
        }
        assert_eq!(finish(&pool, ws, r).await.unwrap(), "succeeded");
        let src = sources(&pool, ws, r).await.unwrap();
        assert_eq!(src.len(), 2);
        assert!(
            src.iter().all(|s| s.as_of.is_some()),
            "each entity's data age"
        );
        // one succeeded, one skipped → partial
        let (r, _) = start(&pool, ws, "wf09_ic_recon", None, &p(2), None)
            .await
            .unwrap();
        add_source(&pool, ws, r, ea, None).await.unwrap();
        add_source(&pool, ws, r, eb, Some("not_supported"))
            .await
            .unwrap();
        let rr = read_run(&pool, ws, conn, "succeeded").await;
        finish_source(&pool, ws, r, ea, Some(rr), "succeeded", None)
            .await
            .unwrap();
        assert_eq!(finish(&pool, ws, r).await.unwrap(), "partial");
        let src = sources(&pool, ws, r).await.unwrap();
        let b = src.iter().find(|s| s.entity_id == eb).unwrap();
        assert_eq!(
            (b.status.as_str(), b.reason.as_deref()),
            ("skipped", Some("not_supported"))
        );
        // none → failed with the read run's class
        let (r, _) = start(&pool, ws, "wf09_ic_recon", None, &p(3), None)
            .await
            .unwrap();
        add_source(&pool, ws, r, ea, None).await.unwrap();
        let rr = read_run(&pool, ws, conn, "failed").await;
        finish_source(&pool, ws, r, ea, Some(rr), "failed", Some("read_failed"))
            .await
            .unwrap();
        assert_eq!(finish(&pool, ws, r).await.unwrap(), "failed");
        let class: Option<String> =
            sqlx::query_scalar("SELECT error_class FROM group_runs WHERE id = $1")
                .bind(r)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(class.as_deref(), Some("auth"));
    }

    #[sqlx::test]
    async fn other_workspace_never_touched(pool: PgPool) {
        let (ws, _, ea, _) = fx(&pool).await;
        let (r, _) = start(&pool, ws, "wf09_ic_recon", None, &json!({}), None)
            .await
            .unwrap();
        add_source(&pool, ws, r, ea, None).await.unwrap();
        let other = Uuid::now_v7();
        assert!(sources(&pool, other, r).await.unwrap().is_empty());
        assert!(
            finish(&pool, other, r).await.is_err(),
            "no row in another workspace"
        );
        finish_source(&pool, other, r, ea, None, "succeeded", None)
            .await
            .unwrap();
        let src = sources(&pool, ws, r).await.unwrap();
        assert_eq!(
            src[0].status, "running",
            "another workspace changed nothing"
        );
    }
}
