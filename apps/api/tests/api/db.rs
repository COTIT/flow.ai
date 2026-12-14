//! Request pool: per-connection timeouts, migrations on a plain connection, and one
//! workspace waiting on a lock never starving the others.

use crate::common;

use std::time::{Duration, Instant};

use axum::http::{Method, StatusCode};
use common::{send, signup};
use serde_json::json;
use sqlx::PgPool;
use sayla_360_api::{build_app, db, mail::Mailer};

/// Every request connection carries the statement, idle-in-transaction and lock limits.
#[sqlx::test]
async fn timeouts_apply_to_every_connection(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let app_pool = db::connect(base, 3).await.unwrap();
    let mut held = Vec::new();
    for _ in 0..3 {
        let mut c = app_pool.acquire().await.unwrap();
        let statement: String = sqlx::query_scalar("SHOW statement_timeout")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        let idle: String = sqlx::query_scalar("SHOW idle_in_transaction_session_timeout")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        let lock: String = sqlx::query_scalar("SHOW lock_timeout")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(
            (statement.as_str(), idle.as_str(), lock.as_str()),
            ("30s", "1min", "10s")
        );
        held.push(c);
    }
}

async fn limits(pool: &PgPool) -> (String, String, String) {
    let mut c = pool.acquire().await.unwrap();
    sqlx::query_as(
        "SELECT current_setting('statement_timeout'), current_setting('lock_timeout'),
                current_setting('idle_in_transaction_session_timeout')",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap()
}

/// Job connections: a 5 min statement cap (a chunk lowers it), lock and idle caps kept.
/// Control connection (ticks, renewals): short caps, its statements are tiny.
#[sqlx::test]
async fn job_and_control_pools_cap_their_statements(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let jobs = db::jobs(base.clone(), 2).await.unwrap();
    let control = db::background(base).await.unwrap();
    assert_eq!(
        limits(&jobs).await,
        ("5min".into(), "10s".into(), "1min".into())
    );
    assert_eq!(
        limits(&control).await,
        ("15s".into(), "5s".into(), "1min".into())
    );
}

/// Boot migrations fill an empty database through their own connection.
#[sqlx::test(migrations = false)]
async fn migrations_fill_an_empty_database(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let first = db::migrate(&base).await.unwrap();
    let (applied, newest): (i64, i64) =
        sqlx::query_as("SELECT count(*), max(version) FROM _sqlx_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(applied > 10, "{applied}");
    assert_eq!(first.applied, applied);
    assert_eq!(first.version, Some(newest));
    assert_eq!(
        first.to_string(),
        format!("applied {applied} migrations, now at {newest}")
    );

    // A second run (the deploy's `migrate` with nothing new) says so instead of "applied".
    let again = db::migrate(&base).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(
        again.to_string(),
        format!("migrations up to date ({newest})")
    );
}

/// Every CHECK constraint, as Postgres prints it.
async fn check_defs(pool: &PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT conrelid::regclass::text, conname::text, pg_get_constraintdef(oid) FROM pg_constraint
         WHERE contype = 'c' AND connamespace = 'public'::regnamespace ORDER BY 1, 2",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Wave-2 down migrations (shared lists widened by OR) each cut only their own values, so they
/// revert in any order the table dependencies allow, leave every list exactly as before wave 2,
/// and apply again afterwards. Then sqlx's own LIFO undo goes back past WF-08 (lists as before
/// it) and up again.
#[sqlx::test(migrations = false)]
async fn wave2_downs_revert_in_any_order(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let migrator = sqlx::migrate!();
    // The gate and CI pre-migrate template1, so this database may start fully migrated.
    sqlx::raw_sql(
        "DROP EXTENSION IF EXISTS pg_trgm CASCADE;
         DROP SCHEMA IF EXISTS assistant_checkpoint CASCADE;
         DROP SCHEMA public CASCADE; CREATE SCHEMA public;",
    )
    .execute(&pool)
    .await
    .unwrap();
    migrator.run_to(20261201220000, &pool).await.unwrap();
    let before_wf08 = check_defs(&pool).await;
    migrator.run_to(20261202020000, &pool).await.unwrap();
    let before_wave2 = check_defs(&pool).await;
    migrator.run(&pool).await.unwrap();

    // WF-09 owns group runs (dropped last); WF-10, WF-15 and WF-17 reference WF-11's parties;
    // WF-13 references WF-09's entities; WF-19 references WF-09's entities and WF-11's parties;
    // WF-18 only widens lists (any order); WF-16 and WF-21 reference WF-09's entities; WF-20
    // references WF-09's group runs and WF-11's parties; WF-22 references WF-09's entities and
    // ORs onto WF-15's pair rule (either may go first).
    let (wf09, wf11, wf10, wf12, wf14, wf17, wf13, wf15, wf18, wf19, wf16, wf20, wf21, wf22) = (
        20261203010000,
        20261203020000,
        20261204010000,
        20261204020000,
        20261204030000,
        20261204040000,
        20261205010000,
        20261205020000,
        20261205030000,
        20261205040000,
        20261206010000,
        20261206020000,
        20261206030000,
        20261207010000,
    );
    for order in [
        [
            wf22, wf21, wf20, wf16, wf19, wf18, wf17, wf15, wf14, wf13, wf12, wf10, wf11, wf09,
        ],
        [
            wf13, wf14, wf19, wf21, wf17, wf20, wf15, wf22, wf18, wf10, wf12, wf11, wf16, wf09,
        ],
        [
            wf12, wf10, wf17, wf14, wf16, wf15, wf13, wf19, wf20, wf11, wf18, wf22, wf21, wf09,
        ],
        [
            wf10, wf12, wf22, wf21, wf14, wf17, wf13, wf19, wf15, wf20, wf11, wf16, wf18, wf09,
        ],
    ] {
        let mut conn = pool.acquire().await.unwrap();
        // Undo all later migrations in SQLx order before permuting wave 2.
        let later = migrator
            .iter()
            .rev()
            .filter(|m| m.version > wf22 && m.migration_type.is_down_migration())
            .map(|m| m.version);
        for version in later.chain(order) {
            let down = migrator
                .iter()
                .find(|m| m.version == version && m.migration_type.is_down_migration())
                .unwrap();
            conn.revert("_sqlx_migrations", down)
                .await
                .unwrap_or_else(|e| panic!("{order:?} revert {version}: {e}"));
        }
        assert_eq!(check_defs(&pool).await, before_wave2, "{order:?}");
        migrator.run(&pool).await.unwrap();
    }

    migrator.undo(&pool, 20261201220000).await.unwrap();
    assert_eq!(check_defs(&pool).await, before_wf08);
    migrator.run(&pool).await.unwrap();
}

/// Workspace A's numbering lock is held elsewhere: twelve A creates (more than sqlx's old
/// default pool of 10) give up with 503 inside the 5s lock timeout, while workspace B's
/// create goes straight through.
#[sqlx::test]
async fn one_workspace_waiting_never_starves_the_others(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let app_pool = db::connect(base, 20).await.unwrap();
    let (mailer, _) = Mailer::capture();
    let app = build_app(common::state(app_pool, mailer));
    let (ada, ws_a) = signup(&app, "ada@example.com", "acme").await;
    let (bob, ws_b) = signup(&app, "bob@example.com", "bobco").await;

    let mut holder = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('relations.relation_number|' || $1, 0))",
    )
    .bind(&ws_a)
    .execute(&mut *holder)
    .await
    .unwrap();

    let create = |token: String, ws: String| {
        let app = app.clone();
        tokio::spawn(async move {
            let started = Instant::now();
            let uri = format!("/v1/workspace/{ws}/relations");
            let body = json!({ "company_name": "C", "type": "business" });
            let (status, res) = send(&app, Method::POST, &uri, Some(body), Some(&token)).await;
            (status, res, started.elapsed())
        })
    };
    let waiting: Vec<_> = (0..12).map(|_| create(ada.clone(), ws_a.clone())).collect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (status, res, took) = create(bob.clone(), ws_b.clone()).await.unwrap();
    assert_eq!(status, StatusCode::CREATED, "{res}");
    assert!(took < Duration::from_secs(2), "B waited {took:?}");

    for w in waiting {
        let (status, res, took) = w.await.unwrap();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{res}");
        assert_eq!(
            res,
            json!({ "message": "The record is busy, please try again." })
        );
        assert!(took < Duration::from_secs(8), "A waited {took:?}");
    }
    holder.rollback().await.unwrap();
    let (status, res, _) = create(ada, ws_a).await.unwrap();
    assert_eq!(status, StatusCode::CREATED, "{res}");
}

/// Every request connection busy: the next request answers 503 after the 5s acquire timeout
/// instead of hanging.
#[sqlx::test]
async fn exhausted_pool_answers_503_fast(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let app_pool = db::connect(base, 2).await.unwrap();
    let (mailer, _) = Mailer::capture();
    let app = build_app(common::state(app_pool.clone(), mailer));
    let (ada, ws) = signup(&app, "ada@example.com", "acme").await;
    let _a = app_pool.acquire().await.unwrap();
    let _b = app_pool.acquire().await.unwrap();

    let started = Instant::now();
    let uri = format!("/v1/workspace/{ws}/relations");
    let body = json!({ "company_name": "C", "type": "business" });
    let (status, res) = send(&app, Method::POST, &uri, Some(body), Some(&ada)).await;
    let took = started.elapsed();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{res}");
    assert_eq!(
        res,
        json!({ "message": "The server is busy, please try again." })
    );
    assert!(
        took >= db::ACQUIRE_TIMEOUT && took < Duration::from_secs(8),
        "{took:?}"
    );
}

/// /healthz has its own one-connection pool: a full request pool doesn't fail the health
/// check (which would get the container pulled from Traefik during a flood).
#[sqlx::test]
async fn healthz_answers_while_the_request_pool_is_full(pool: PgPool) {
    let base = (*pool.connect_options()).clone();
    let app_pool = db::connect(base.clone(), 2).await.unwrap();
    let (mailer, _) = Mailer::capture();
    let mut state = common::state(app_pool.clone(), mailer);
    state.health_db = db::health(base).await.unwrap();
    let app = build_app(state);
    let _a = app_pool.acquire().await.unwrap();
    let _b = app_pool.acquire().await.unwrap();

    let started = Instant::now();
    let (status, body) = send(&app, Method::GET, "/healthz", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(started.elapsed() < Duration::from_secs(2));
}

/// Boot retries the migration connection (Postgres restarting, or the old color still holding
/// the role's slots) for a while instead of crash-looping on the first refusal.
#[sqlx::test]
async fn migrate_retries_then_gives_up(pool: PgPool) {
    let unreachable = (*pool.connect_options()).clone().port(1);
    let started = Instant::now();
    let res = db::migrate_within(&unreachable, Duration::from_millis(500)).await;
    assert!(res.is_err());
    assert!(
        started.elapsed() >= Duration::from_millis(400),
        "{:?}",
        started.elapsed()
    );
}
