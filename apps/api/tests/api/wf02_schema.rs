//! WF-02 schema (contracts §11.3 X3, §11.6): review cases, decisions, tolerances, match runs/lines.

use sqlx::PgPool;
use uuid::Uuid;

use super::approvals_schema::fx;

const CHECK: &str = "23514";
const FK: &str = "23503";
const UNIQUE: &str = "23505";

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

struct W {
    ws: Uuid,
    conn: Uuid,
    pair: Uuid,
    user: Uuid,
    run: Uuid,
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let target: Uuid =
        sqlx::query_scalar("SELECT target_connection_id FROM integration_pairs WHERE id = $1")
            .bind(f.pair)
            .fetch_one(pool)
            .await
            .unwrap();
    let pair: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by)
         VALUES ($1, 'wf02_match', $2, $3, '{}', $4) RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(target)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose) VALUES ($1, $2, 'wf02_match')
         RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        conn: f.conn,
        pair,
        user: f.requester,
        run,
    }
}

async fn case(pool: &PgPool, w: &W, subject: &str, status: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason, status,
             read_run_id, evidence)
         VALUES ($1, 'wf02_match', $2, $3, 'over_billed', $4, $5, '{\"record_ids\":[],\"summary\":\"x\"}')
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(subject)
    .bind(status)
    .bind(w.run)
    .fetch_one(pool)
    .await
}

async fn match_run(pool: &PgPool, w: &W, hash: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status)
         VALUES ($1, $2, 'odoo:c:purchase.order:1', $3, $4, 'running') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(w.run)
    .bind(hash)
    .fetch_one(pool)
    .await
}

async fn line(pool: &PgPool, w: &W, run: Uuid, result: &str, reasons: &[&str]) -> String {
    let reasons: Vec<String> = reasons.iter().map(|s| s.to_string()).collect();
    code(
        sqlx::query(
            "INSERT INTO match_lines (workspace_id, run_id, po_line_ref, ordered_qty, received_qty,
                 billed_qty, currency_ref, control, result, reasons, record_ids)
             VALUES ($1, $2, $3, 10, 10, 10, 'EUR', 'received', $4, $5, '{}')",
        )
        .bind(w.ws)
        .bind(run)
        .bind(format!("l-{result}-{}", reasons.len()))
        .bind(result)
        .bind(&reasons)
        .execute(pool)
        .await,
    )
}

#[sqlx::test]
async fn wf02_one_open_case_per_subject_reason(pool: PgPool) {
    let w = w(&pool, "a").await;
    case(&pool, &w, "s1", "open").await.unwrap();
    assert_eq!(
        code(case(&pool, &w, "s1", "awaiting_correction").await),
        UNIQUE
    );
    // terminal cases do not block a new open one
    case(&pool, &w, "s2", "accepted").await.unwrap();
    case(&pool, &w, "s2", "open").await.unwrap();
    assert_eq!(code(case(&pool, &w, "s3", "closed").await), CHECK);
}

#[sqlx::test]
async fn wf02_decisions_append_only_and_actor_shape(pool: PgPool) {
    let w = w(&pool, "a").await;
    let c = case(&pool, &w, "s1", "open").await.unwrap();
    let ins = |decision: &'static str,
               kind: &'static str,
               user: Option<Uuid>,
               reason: Option<&'static str>| {
        let pool = pool.clone();
        let (ws, run) = (w.ws, w.run);
        async move {
            code(
                sqlx::query(
                    "INSERT INTO review_case_decisions (workspace_id, case_id, decision, actor_kind,
                         actor_user_id, reason, snapshot_seen) VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(ws)
                .bind(c)
                .bind(decision)
                .bind(kind)
                .bind(user)
                .bind(reason)
                .bind(run)
                .execute(&pool)
                .await,
            )
        }
    };
    assert_eq!(ins("accept", "user", Some(w.user), Some("ok")).await, "ok");
    assert_eq!(ins("resolve_verified", "system", None, None).await, "ok");
    assert_eq!(ins("accept", "system", None, Some("x")).await, CHECK);
    assert_eq!(
        ins("resolve_verified", "user", Some(w.user), Some("x")).await,
        CHECK
    );
    assert_eq!(ins("accept", "user", None, Some("x")).await, CHECK);
    assert_eq!(ins("accept", "user", Some(w.user), None).await, CHECK);
    let upd = sqlx::query("UPDATE review_case_decisions SET reason = 'z' WHERE case_id = $1")
        .bind(c)
        .execute(&pool)
        .await;
    assert!(upd.is_err());
    let del = sqlx::query("DELETE FROM review_case_decisions WHERE case_id = $1")
        .bind(c)
        .execute(&pool)
        .await;
    assert!(del.is_err());
}

#[sqlx::test]
async fn wf02_tolerances_non_negative_and_unique(pool: PgPool) {
    let w = w(&pool, "a").await;
    let ins = |cur: &'static str, pct: &'static str| {
        let pool = pool.clone();
        let (ws, pair) = (w.ws, w.pair);
        async move {
            code(
                sqlx::query(
                    "INSERT INTO match_tolerances (workspace_id, pair_id, currency_ref, qty_pct)
                     VALUES ($1, $2, $3, $4::numeric)",
                )
                .bind(ws)
                .bind(pair)
                .bind(cur)
                .bind(pct)
                .execute(&pool)
                .await,
            )
        }
    };
    assert_eq!(ins("EUR", "2").await, "ok");
    assert_eq!(ins("EUR", "1").await, UNIQUE);
    assert_eq!(ins("USD", "-1").await, CHECK);
}

#[sqlx::test]
async fn wf02_match_run_hash_unique_and_line_reasons(pool: PgPool) {
    let w = w(&pool, "a").await;
    let h = "a".repeat(64);
    let run = match_run(&pool, &w, &h).await.unwrap();
    assert_eq!(code(match_run(&pool, &w, &h).await), UNIQUE);
    assert_eq!(code(match_run(&pool, &w, "nothex").await), CHECK);
    assert_eq!(line(&pool, &w, run, "matched", &[]).await, "ok");
    assert_eq!(
        line(&pool, &w, run, "mismatch", &["over_billed"]).await,
        "ok"
    );
    assert_eq!(line(&pool, &w, run, "mismatch", &[]).await, CHECK);
    assert_eq!(
        line(&pool, &w, run, "matched", &["over_billed"]).await,
        CHECK
    );
    assert_eq!(
        line(&pool, &w, run, "awaiting_receipt", &["bogus"]).await,
        CHECK
    );
    let failed = sqlx::query("UPDATE match_runs SET status = 'failed' WHERE id = $1")
        .bind(run)
        .execute(&pool)
        .await;
    assert_eq!(code(failed), CHECK, "failed needs error_class");
}

#[sqlx::test]
async fn wf02_other_workspace_refused_by_fk(pool: PgPool) {
    let a = w(&pool, "a").await;
    let b = w(&pool, "b").await;
    let r = sqlx::query(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason,
             read_run_id, evidence) VALUES ($1, 'wf02_match', $2, 's', 'over_billed', $3, '{}')",
    )
    .bind(b.ws)
    .bind(a.pair)
    .bind(b.run)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    let r = sqlx::query(
        "INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status)
         VALUES ($1, $2, 'p', $3, $4, 'running')",
    )
    .bind(b.ws)
    .bind(b.pair)
    .bind(a.run)
    .bind("b".repeat(64))
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    let _ = a.conn;
}
