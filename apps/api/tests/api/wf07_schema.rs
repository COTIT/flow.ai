//! WF-07 schema (contracts §11.11): definitions, frozen published versions, runs, run steps,
//! run-anchored events.

use sqlx::PgPool;
use uuid::Uuid;

use super::approvals_schema::fx;

const CHECK: &str = "23514";
const FK: &str = "23503";
const UNIQUE: &str = "23505";
const RESTRICT: &str = "23001";

fn code(r: Result<impl Sized, sqlx::Error>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e
            .as_database_error()
            .and_then(|d| d.code())
            .map(|c| c.into_owned())
            .unwrap_or_default(),
    }
}

const HASH: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

async fn definition(pool: &PgPool, ws: Uuid, user: Uuid, key: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO workflow_definitions (workspace_id, key, title, created_by)
         VALUES ($1, $2, 'Wholesale', $3) RETURNING id",
    )
    .bind(ws)
    .bind(key)
    .bind(user)
    .fetch_one(pool)
    .await
}

async fn version(
    pool: &PgPool,
    ws: Uuid,
    def: Uuid,
    n: i32,
    author: Uuid,
    publisher: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO workflow_definition_versions (workspace_id, definition_id, version, spec,
             spec_hash, validation, created_by, published_by, published_at)
         VALUES ($1, $2, $3, '{\"v\":1}', $4, '{\"ok\":true}', $5, $6,
                 CASE WHEN $6::uuid IS NULL THEN NULL ELSE now() END)
         RETURNING id",
    )
    .bind(ws)
    .bind(def)
    .bind(n)
    .bind(HASH)
    .bind(author)
    .bind(publisher)
    .fetch_one(pool)
    .await
}

async fn run(pool: &PgPool, ws: Uuid, version: Uuid) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO workflow_runs (workspace_id, version_id, trigger_ref, correlation_id)
         VALUES ($1, $2, 'odoo:x:sale.order:1', 'vz-' || replace(gen_random_uuid()::text, '-', ''))
         RETURNING id",
    )
    .bind(ws)
    .bind(version)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf07_published_version_immutable(pool: PgPool) {
    let f = fx(&pool, "a").await;
    let d = definition(&pool, f.ws, f.requester, "wholesale")
        .await
        .unwrap();
    let draft = version(&pool, f.ws, d, 1, f.requester, None).await.unwrap();
    // A draft may still be published (one UPDATE).
    let upd = "UPDATE workflow_definition_versions SET published_by = $2, published_at = now()
               WHERE id = $1";
    assert_eq!(
        code(
            sqlx::query(upd)
                .bind(draft)
                .bind(f.approver)
                .execute(&pool)
                .await
        ),
        "ok"
    );
    for sql in [
        "UPDATE workflow_definition_versions SET spec = '{\"v\":2}' WHERE id = $1",
        "DELETE FROM workflow_definition_versions WHERE id = $1",
    ] {
        assert_eq!(
            code(sqlx::query(sql).bind(draft).execute(&pool).await),
            RESTRICT,
            "{sql}"
        );
    }
}

#[sqlx::test]
async fn wf07_publisher_differs_from_author_and_shapes(pool: PgPool) {
    let f = fx(&pool, "a").await;
    let d = definition(&pool, f.ws, f.requester, "wholesale")
        .await
        .unwrap();
    assert_eq!(
        code(version(&pool, f.ws, d, 1, f.requester, Some(f.requester)).await),
        CHECK
    );
    assert_eq!(
        code(version(&pool, f.ws, d, 0, f.requester, None).await),
        CHECK
    );
    version(&pool, f.ws, d, 1, f.requester, None).await.unwrap();
    assert_eq!(
        code(version(&pool, f.ws, d, 1, f.requester, None).await),
        UNIQUE
    );
    for bad in ["Wholesale", "1x", "a-b", ""] {
        assert_eq!(
            code(definition(&pool, f.ws, f.requester, bad).await),
            CHECK,
            "{bad}"
        );
    }
    assert_eq!(
        code(definition(&pool, f.ws, f.requester, "wholesale").await),
        UNIQUE
    );
}

#[sqlx::test]
async fn wf07_runs_and_steps(pool: PgPool) {
    let f = fx(&pool, "a").await;
    let d = definition(&pool, f.ws, f.requester, "w").await.unwrap();
    let v = version(&pool, f.ws, d, 1, f.requester, Some(f.approver))
        .await
        .unwrap();
    let r = run(&pool, f.ws, v).await.unwrap();
    let step = |no: i32, status: &'static str| {
        sqlx::query(
            "INSERT INTO workflow_run_steps (workspace_id, run_id, step_no, step_key, status)
             VALUES ($1, $2, $3, 's', $4)",
        )
        .bind(f.ws)
        .bind(r)
        .bind(no)
        .bind(status)
    };
    assert_eq!(code(step(0, "pending").execute(&pool).await), "ok");
    assert_eq!(code(step(0, "pending").execute(&pool).await), UNIQUE);
    assert_eq!(code(step(1, "paused").execute(&pool).await), CHECK);
    assert_eq!(
        code(
            sqlx::query("UPDATE workflow_runs SET status = 'paused' WHERE id = $1")
                .bind(r)
                .execute(&pool)
                .await
        ),
        CHECK
    );
    // A run-only event is valid; an event with no anchor is not.
    let ev = |run: Option<Uuid>| {
        sqlx::query(
            "INSERT INTO workflow_events (workspace_id, run_id, kind, payload, actor_kind)
             VALUES ($1, $2, 'run_step', '{}', 'system')",
        )
        .bind(f.ws)
        .bind(run)
    };
    assert_eq!(code(ev(Some(r)).execute(&pool).await), "ok");
    assert_eq!(code(ev(None).execute(&pool).await), CHECK);
}

#[sqlx::test]
async fn wf07_other_workspace_rows_refused(pool: PgPool) {
    let a = fx(&pool, "a").await;
    let b = fx(&pool, "b").await;
    let d = definition(&pool, a.ws, a.requester, "w").await.unwrap();
    // Version, run and event of workspace B cannot point at A's rows.
    assert_eq!(
        code(version(&pool, b.ws, d, 1, b.requester, None).await),
        FK
    );
    let v = version(&pool, a.ws, d, 1, a.requester, Some(a.approver))
        .await
        .unwrap();
    assert_eq!(code(run(&pool, b.ws, v).await), FK);
    let r = run(&pool, a.ws, v).await.unwrap();
    let ev = sqlx::query(
        "INSERT INTO workflow_events (workspace_id, run_id, kind, payload, actor_kind)
         VALUES ($1, $2, 'run_step', '{}', 'system')",
    )
    .bind(b.ws)
    .bind(r)
    .execute(&pool)
    .await;
    assert_eq!(code(ev), FK);
}

#[sqlx::test]
async fn wf07_widened_lists(pool: PgPool) {
    let f = fx(&pool, "a").await;
    let target: Uuid =
        sqlx::query_scalar("SELECT target_connection_id FROM integration_pairs WHERE id = $1")
            .bind(f.pair)
            .fetch_one(&pool)
            .await
            .unwrap();
    let pair = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by)
         VALUES ($1, 'wf07_custom', $2, $3, '{}', $4) RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(target)
    .bind(f.requester)
    .fetch_one(&pool)
    .await;
    assert!(pair.is_ok(), "{pair:?}");
    let inc = sqlx::query(
        "INSERT INTO workflow_incidents (workspace_id, kind, subject_ref, status, detail, category)
         VALUES ($1, 'waiting_data', 'wf07:x:1', 'open', '{}', 'missing')",
    )
    .bind(f.ws)
    .execute(&pool)
    .await;
    assert_eq!(code(inc), "ok");
    let map = sqlx::query(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
         VALUES ($1, $2, 'customer', '10', '20', $3)",
    )
    .bind(f.ws)
    .bind(pair.unwrap())
    .bind(f.requester)
    .execute(&pool)
    .await;
    assert_eq!(code(map), "ok");
}
