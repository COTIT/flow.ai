//! WF-04 schema (contracts §11.8): stock scopes, checks and check lines; `wf04_stock` widening.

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
    pair: Uuid,
    map: Uuid,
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
         VALUES ($1, 'wf04_stock', $2, $3, '{}', $4) RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(target)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    let map: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
         VALUES ($1, $2, 'product', '1', '20', $3) RETURNING id",
    )
    .bind(f.ws)
    .bind(pair)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose) VALUES ($1, $2, 'wf04_stock')
         RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        pair,
        map,
        run,
    }
}

async fn scope(pool: &PgPool, w: &W, ids: &[&str], ns: &str) -> Result<Uuid, sqlx::Error> {
    let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
    sqlx::query_scalar(
        "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
             netsuite_location_id, label) VALUES ($1, $2, $3, $4, 'Main') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(&ids)
    .bind(ns)
    .fetch_one(pool)
    .await
}

async fn check(pool: &PgPool, w: &W, definition: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO stock_checks (workspace_id, pair_id, odoo_read_run_id, definition,
             freshness_minutes, status) VALUES ($1, $2, $3, $4, 60, 'running') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(w.run)
    .bind(definition)
    .fetch_one(pool)
    .await
}

async fn line(pool: &PgPool, w: &W, c: Uuid, s: Uuid, result: &str, reasons: &[&str]) -> String {
    let reasons: Vec<String> = reasons.iter().map(|s| s.to_string()).collect();
    code(
        sqlx::query(
            "INSERT INTO stock_check_lines (workspace_id, check_id, item_map_id, scope_id, odoo_qty,
                 netsuite_qty, diff, result, reasons) VALUES ($1, $2, $3, $4, 12, 9, 3, $5, $6)",
        )
        .bind(w.ws)
        .bind(c)
        .bind(w.map)
        .bind(s)
        .bind(result)
        .bind(&reasons)
        .execute(pool)
        .await,
    )
}

#[sqlx::test]
async fn wf04_scope_rules(pool: PgPool) {
    let w = w(&pool, "a").await;
    scope(&pool, &w, &["8", "12"], "3").await.unwrap();
    assert_eq!(code(scope(&pool, &w, &["9"], "3").await), UNIQUE);
    assert_eq!(code(scope(&pool, &w, &[], "4").await), CHECK);
    assert_eq!(code(scope(&pool, &w, &["9"], "").await), CHECK);
    let def: bool = sqlx::query_scalar(
        "SELECT expected_equal FROM stock_location_scopes WHERE workspace_id = $1",
    )
    .bind(w.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!def, "D-42: false until the customer sets it");
}

#[sqlx::test]
async fn wf04_check_and_line_rules(pool: PgPool) {
    let w = w(&pool, "a").await;
    let s = scope(&pool, &w, &["8"], "3").await.unwrap();
    assert_eq!(code(check(&pool, &w, "available").await), CHECK);
    let c = check(&pool, &w, "on_hand").await.unwrap();
    assert_eq!(line(&pool, &w, c, s, "discrepancy", &[]).await, "ok");
    assert_eq!(line(&pool, &w, c, s, "equal", &[]).await, UNIQUE);
    let c2 = check(&pool, &w, "on_hand").await.unwrap();
    assert_eq!(line(&pool, &w, c2, s, "bogus", &[]).await, CHECK);
    assert_eq!(
        line(&pool, &w, c2, s, "discrepancy", &["nope"]).await,
        CHECK
    );
    assert_eq!(
        line(&pool, &w, c2, s, "discrepancy", &["item_not_found"]).await,
        "ok"
    );
    let failed = sqlx::query("UPDATE stock_checks SET status = 'failed' WHERE id = $1")
        .bind(c)
        .execute(&pool)
        .await;
    assert_eq!(code(failed), CHECK, "failed needs error_class");
    // a scope with history cannot go (409 scope_in_use); a mapping can (lines cascade, Q3)
    let del = sqlx::query("DELETE FROM stock_location_scopes WHERE id = $1")
        .bind(s)
        .execute(&pool)
        .await;
    assert_eq!(code(del), FK);
    sqlx::query("DELETE FROM integration_mappings WHERE id = $1")
        .bind(w.map)
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn wf04_widened_keys(pool: PgPool) {
    let w = w(&pool, "a").await;
    let r = sqlx::query(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason,
             read_run_id, evidence)
         VALUES ($1, 'wf04_stock', $2, 's', 'stock_discrepancy', $3, '{}')",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(w.run)
    .execute(&pool)
    .await;
    assert_eq!(code(r), "ok");
    let user: Uuid = sqlx::query_scalar("SELECT created_by FROM integration_pairs WHERE id = $1")
        .bind(w.pair)
        .fetch_one(&pool)
        .await
        .unwrap();
    let r = sqlx::query(
        "INSERT INTO integration_mappings (workspace_id, pair_id, entity, source_id, target_id, created_by)
         VALUES ($1, $2, 'stock_location', '8', '3', $3)",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(user)
    .execute(&pool)
    .await;
    assert_eq!(code(r), "ok");
}

#[sqlx::test]
async fn wf04_other_workspace_refused_by_fk(pool: PgPool) {
    let a = w(&pool, "a").await;
    let b = w(&pool, "b").await;
    let sa = scope(&pool, &a, &["8"], "3").await.unwrap();
    let r = sqlx::query(
        "INSERT INTO stock_location_scopes (workspace_id, pair_id, odoo_location_ids,
             netsuite_location_id, label) VALUES ($1, $2, '{8}', '3', 'x')",
    )
    .bind(b.ws)
    .bind(a.pair)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    let cb = check(&pool, &b, "on_hand").await.unwrap();
    // b's check, a's scope
    assert_eq!(line(&pool, &b, cb, sa, "equal", &[]).await, FK);
}
