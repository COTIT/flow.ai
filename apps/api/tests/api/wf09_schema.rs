//! WF-09 schema (contracts §16.2–16.7): Y1 entities, Y4 group runs, IC recon tables, case anchors.

use sqlx::PgPool;
use uuid::Uuid;

use super::approvals_schema::fx;

const CHECK: &str = "23514";
const FK: &str = "23503";
const UNIQUE: &str = "23505";
const RESTRICT: &str = "23001";
const HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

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
    user: Uuid,
    a: Uuid,
    b: Uuid,
}

async fn entity(pool: &PgPool, ws: Uuid, conn: Uuid, scope: &str, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         VALUES ($1, $2, $3, 'E ' || $3, 'USD', $4) RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .bind(scope)
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let a = entity(pool, f.ws, f.conn, "1", f.requester).await;
    let b = entity(pool, f.ws, f.conn, "2", f.requester).await;
    W {
        ws: f.ws,
        conn: f.conn,
        user: f.requester,
        a,
        b,
    }
}

async fn read_run(pool: &PgPool, w: &W) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf09_ic_recon') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn group_run(pool: &PgPool, w: &W, hash: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO group_runs (workspace_id, workflow_key, as_of, params, params_hash, requested_by)
         VALUES ($1, 'wf09_ic_recon', '2026-10-31', '{}', $2, $3) RETURNING id",
    )
    .bind(w.ws)
    .bind(hash)
    .bind(w.user)
    .fetch_one(pool)
    .await
}

async fn record(
    pool: &PgPool,
    w: &W,
    run: Uuid,
    kind: &str,
    ext: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, $4, $5, now(), '{}') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(run)
    .bind(kind)
    .bind(ext)
    .fetch_one(pool)
    .await
}

async fn case(
    pool: &PgPool,
    w: &W,
    pair: Option<Uuid>,
    group: Option<Uuid>,
    run: Uuid,
    reason: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, group_run_id, entity_id,
             subject_ref, reason, read_run_id, evidence)
         VALUES ($1, 'wf09_ic_recon', $2, $3, $4, 'ic:' || gen_random_uuid(), $5, $6, '{}') RETURNING id",
    )
    .bind(w.ws)
    .bind(pair)
    .bind(group)
    .bind(w.a)
    .bind(reason)
    .bind(run)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf09_kinds_purpose_and_reasons_accepted(pool: PgPool) {
    let w = w(&pool, "wf09kinds").await;
    let run = read_run(&pool, &w).await;
    for k in ["gl_line", "account", "partner", "invoice"] {
        assert_eq!(code(record(&pool, &w, run, k, "1").await), "ok", "{k}");
    }
    // A kind no workflow adds stays refused (WF-12 legitimately adds `tb_line`).
    assert_eq!(code(record(&pool, &w, run, "not_a_kind", "2").await), CHECK);
    let g = group_run(&pool, &w, HASH).await.unwrap();
    for r in ["ic_unmatched", "ic_currency_differs", "ic_unverifiable"] {
        assert_eq!(
            code(case(&pool, &w, None, Some(g), run, r).await),
            "ok",
            "{r}"
        );
    }
    // A reason no workflow adds stays refused (WF-10 legitimately adds `in_transit_late`).
    assert_eq!(
        code(case(&pool, &w, None, Some(g), run, "not_a_reason").await),
        CHECK
    );
}

#[sqlx::test]
async fn wf09_case_needs_exactly_one_anchor(pool: PgPool) {
    let w = w(&pool, "wf09anchor").await;
    let f_pair: Uuid =
        sqlx::query_scalar("SELECT id FROM integration_pairs WHERE workspace_id = $1 LIMIT 1")
            .bind(w.ws)
            .fetch_one(&pool)
            .await
            .unwrap();
    let run = read_run(&pool, &w).await;
    let g = group_run(&pool, &w, HASH).await.unwrap();
    assert_eq!(
        code(case(&pool, &w, None, None, run, "ic_unmatched").await),
        CHECK
    );
    assert_eq!(
        code(case(&pool, &w, Some(f_pair), Some(g), run, "ic_unmatched").await),
        CHECK
    );
}

#[sqlx::test]
async fn wf09_entity_rules(pool: PgPool) {
    let w = w(&pool, "wf09ent").await;
    let dup = sqlx::query(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by) VALUES ($1, $2, '1', 'x', 'USD', $3)",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(w.user)
    .execute(&pool)
    .await;
    assert_eq!(code(dup), UNIQUE);
    let paused = sqlx::query("UPDATE group_entities SET status = 'gone' WHERE id = $1")
        .bind(w.a)
        .execute(&pool)
        .await;
    assert_eq!(code(paused), CHECK);
    let cp = |e: Uuid, c: Uuid, p: &'static str| {
        sqlx::query(
            "INSERT INTO group_entity_counterparties (workspace_id, entity_id, counterparty_entity_id,
                 partner_ext_id, receivable_account_ref, created_by) VALUES ($1, $2, $3, $4, '11', $5)",
        )
        .bind(w.ws)
        .bind(e)
        .bind(c)
        .bind(p)
        .bind(w.user)
        .execute(&pool)
    };
    assert_eq!(code(cp(w.a, w.a, "7").await), CHECK);
    assert_eq!(code(cp(w.a, w.b, "7").await), "ok");
    assert_eq!(code(cp(w.b, w.a, "7").await), "ok");
    assert_eq!(code(cp(w.a, w.b, "8").await), UNIQUE);
    // another workspace's entity is never a counterparty
    let other = fx(&pool, "wf09ent-other").await;
    let foreign = entity(&pool, other.ws, other.conn, "1", other.requester).await;
    assert_eq!(code(cp(w.a, foreign, "9").await), FK);
}

#[sqlx::test]
async fn wf09_group_run_rules(pool: PgPool) {
    let w = w(&pool, "wf09runs").await;
    let g = group_run(&pool, &w, HASH).await.unwrap();
    assert_eq!(code(group_run(&pool, &w, HASH).await), UNIQUE);
    assert_eq!(code(group_run(&pool, &w, "nothex").await), CHECK);
    let bad = sqlx::query("UPDATE group_runs SET status = 'succeeded' WHERE id = $1")
        .bind(g)
        .execute(&pool)
        .await;
    assert_eq!(
        code(bad),
        CHECK,
        "finished_at must come with a final status"
    );
    sqlx::query("UPDATE group_runs SET status = 'succeeded', finished_at = now() WHERE id = $1")
        .bind(g)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        code(group_run(&pool, &w, HASH).await),
        "ok",
        "finished run frees the key"
    );
    let src = |status: &'static str, reason: Option<&'static str>| {
        sqlx::query(
            "INSERT INTO group_run_sources (workspace_id, group_run_id, entity_id, status, reason)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(w.ws)
        .bind(g)
        .bind(w.a)
        .bind(status)
        .bind(reason)
        .execute(&pool)
    };
    assert_eq!(code(src("skipped", None).await), CHECK);
    assert_eq!(code(src("succeeded", Some("row_ceiling")).await), CHECK);
    assert_eq!(code(src("skipped", Some("not_supported")).await), "ok");
    assert_eq!(code(src("running", None).await), UNIQUE);
}

#[sqlx::test]
async fn wf09_recon_lines_fixed_and_entity_in_use(pool: PgPool) {
    let w = w(&pool, "wf09lines").await;
    let g = group_run(&pool, &w, HASH).await.unwrap();
    let run = read_run(&pool, &w).await;
    let rec = record(&pool, &w, run, "gl_line", "5").await.unwrap();
    let r: Uuid = sqlx::query_scalar(
        "INSERT INTO ic_recon_runs (workspace_id, group_run_id, entity_id, counterparty_entity_id,
             period_end) VALUES ($1, $2, $3, $4, '2026-10-31') RETURNING id",
    )
    .bind(w.ws)
    .bind(g)
    .bind(w.a)
    .bind(w.b)
    .fetch_one(&pool)
    .await
    .unwrap();
    let line = |result: &'static str, no: Option<i32>| {
        sqlx::query(
            "INSERT INTO ic_recon_lines (workspace_id, run_id, side, record_id, currency_ref, amount,
                 doc_date, result, match_no) VALUES ($1, $2, 'a', $3, 'USD', 10.50, '2026-10-01', $4, $5)",
        )
        .bind(w.ws)
        .bind(r)
        .bind(rec)
        .bind(result)
        .bind(no)
        .execute(&pool)
    };
    assert_eq!(code(line("matched", None).await), CHECK);
    assert_eq!(code(line("unmatched", Some(1)).await), CHECK);
    assert_eq!(code(line("unmatched", None).await), "ok");
    let upd = sqlx::query("UPDATE ic_recon_lines SET amount = 1 WHERE run_id = $1")
        .bind(r)
        .execute(&pool)
        .await;
    assert_eq!(code(upd), RESTRICT);
    let gone = sqlx::query("DELETE FROM group_entities WHERE id = $1")
        .bind(w.a)
        .execute(&pool)
        .await;
    assert_eq!(code(gone), FK, "an entity with history cannot be deleted");
}
