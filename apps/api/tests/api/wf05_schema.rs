//! WF-05 schema (contracts §11.2, §11.9, §11.17): read runs, snapshot records, report rows.

use sqlx::PgPool;
use uuid::Uuid;

use super::approvals_schema::fx;

const CHECK: &str = "23514";
const FK: &str = "23503";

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
         VALUES ($1, 'wf05_report', $2, $3, '{}', $4) RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(target)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        conn: f.conn,
        pair,
        user: f.requester,
    }
}

async fn read_run(pool: &PgPool, w: &W) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose) VALUES ($1, $2, 'wf05_report')
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn record(pool: &PgPool, w: &W, run: Uuid, ext: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'delivery', $4, now(), '{}') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(run)
    .bind(ext)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf05_read_run_status_shapes(pool: PgPool) {
    let w = w(&pool, "wf05a").await;
    let r = read_run(&pool, &w).await;
    let set = |status: &str, reason: Option<&str>, class: Option<&str>, done: bool| {
        sqlx::query(
            "UPDATE ext_read_runs SET status = $2, partial_reason = $3, error_class = $4,
                 finished_at = CASE WHEN $5 THEN now() END WHERE id = $1",
        )
        .bind(r)
        .bind(status.to_owned())
        .bind(reason.map(str::to_owned))
        .bind(class.map(str::to_owned))
        .bind(done)
        .execute(&pool)
    };
    assert_eq!(code(set("partial", None, None, true).await), CHECK);
    assert_eq!(
        code(set("succeeded", Some("row_ceiling"), None, true).await),
        CHECK
    );
    assert_eq!(code(set("failed", None, None, true).await), CHECK);
    assert_eq!(
        code(set("succeeded", None, Some("auth"), true).await),
        CHECK
    );
    assert_eq!(code(set("succeeded", None, None, false).await), CHECK);
    assert_eq!(code(set("running", None, None, true).await), CHECK);
    assert_eq!(
        code(set("partial", Some("row_ceiling"), None, true).await),
        "ok"
    );
    assert_eq!(
        code(set("failed", None, Some("permission"), true).await),
        "ok"
    );
}

#[sqlx::test]
async fn wf05_record_raw_bounded_and_kinds_listed(pool: PgPool) {
    let w = w(&pool, "wf05b").await;
    let r = read_run(&pool, &w).await;
    let ins = |kind: &str, raw: String| {
        sqlx::query(
            "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
                 fetched_at, raw) VALUES ($1, $2, $3, $4, gen_random_uuid()::text, now(), $5::jsonb)",
        )
        .bind(w.ws)
        .bind(w.conn)
        .bind(r)
        .bind(kind.to_owned())
        .bind(raw)
        .execute(&pool)
    };
    let big = format!("{{\"x\":\"{}\"}}", "a".repeat(65_536));
    assert_eq!(code(ins("invoice", big).await), CHECK);
    assert_eq!(code(ins("invoice", "[]".into()).await), CHECK);
    assert_eq!(code(ins("bogus", "{}".into()).await), CHECK);
    for k in [
        "sales_order",
        "invoice",
        "delivery",
        "purchase_order",
        "supplier_price",
    ] {
        assert_eq!(code(ins(k, "{}".into()).await), "ok", "{k}");
    }
}

#[sqlx::test]
async fn wf05_rows_match_state_cardinality(pool: PgPool) {
    let w = w(&pool, "wf05c").await;
    let rr = read_run(&pool, &w).await;
    let left = record(&pool, &w, rr, "1").await;
    let (a, b) = (
        record(&pool, &w, rr, "2").await,
        record(&pool, &w, rr, "3").await,
    );
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from, date_to)
         VALUES ($1, $2, 'fulfilled_without_invoice', '{}', 'UTC', '2026-11-01', '2026-11-07')
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .fetch_one(&pool)
    .await
    .unwrap();
    let row = |state: &str, right: Vec<Uuid>| {
        sqlx::query(
            "INSERT INTO report_rows (workspace_id, run_id, left_record_id, right_record_ids, match_state)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(w.ws)
        .bind(run)
        .bind(left)
        .bind(right)
        .bind(state.to_owned())
        .execute(&pool)
    };
    assert_eq!(code(row("unmatched", vec![a]).await), CHECK);
    assert_eq!(code(row("matched", vec![]).await), CHECK);
    assert_eq!(code(row("ambiguous", vec![a]).await), CHECK);
    assert_eq!(code(row("unmatched", vec![]).await), "ok");
    assert_eq!(code(row("ambiguous", vec![a, b]).await), "ok");
    // §11.17 B1.2-A: one SO with two invoices stays matched
    assert_eq!(code(row("matched", vec![a, b]).await), "ok");
    let bad_dates = sqlx::query(
        "INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from, date_to)
         VALUES ($1, $2, 'rfq_vs_po', '{}', 'UTC', '2026-11-08', '2026-11-07')",
    )
    .bind(w.ws)
    .bind(w.pair)
    .execute(&pool)
    .await;
    assert_eq!(code(bad_dates), CHECK);
}

#[sqlx::test]
async fn wf05_join_rule_template_needs_placeholder(pool: PgPool) {
    let w = w(&pool, "wf05d").await;
    let rule = |t: &str| {
        sqlx::query(
            "INSERT INTO report_join_rules (workspace_id, pair_id, rule_key, template)
             VALUES ($1, $2, 'so_external_id_template', $3)",
        )
        .bind(w.ws)
        .bind(w.pair)
        .bind(t.to_owned())
        .execute(&pool)
    };
    assert_eq!(code(rule("odoo-so").await), CHECK);
    assert_eq!(code(rule("odoo-so-{source_id}").await), "ok");
    let def = sqlx::query(
        "INSERT INTO report_definitions (workspace_id, pair_id, template_key, params, created_by)
         VALUES ($1, $2, 'rfq_vs_po', '[]', $3)",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(w.user)
    .execute(&pool)
    .await;
    assert_eq!(code(def), CHECK);
}

#[sqlx::test]
async fn wf05_other_workspace_refused_by_fk(pool: PgPool) {
    let a = w(&pool, "wf05e").await;
    let b = w(&pool, "wf05f").await;
    let rr = read_run(&pool, &a).await;
    let cross = sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'delivery', '1', now(), '{}')",
    )
    .bind(b.ws)
    .bind(b.conn)
    .bind(rr)
    .execute(&pool)
    .await;
    assert_eq!(code(cross), FK);
    let run = sqlx::query(
        "INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from, date_to)
         VALUES ($1, $2, 'rfq_vs_po', '{}', 'UTC', '2026-11-01', '2026-11-01')",
    )
    .bind(b.ws)
    .bind(a.pair)
    .execute(&pool)
    .await;
    assert_eq!(code(run), FK);
}

#[sqlx::test]
async fn wf05_cross_erp_exceptions_report_allowed(pool: PgPool) {
    let w = w(&pool, "wf05g").await;
    let ins = sqlx::query(
        "INSERT INTO scheduled_reports (workspace_id, user_id, report, frequency, hour, next_run_at)
         VALUES ($1, $2, 'cross_erp_exceptions', 'daily', 7, now())",
    )
    .bind(w.ws)
    .bind(w.user)
    .execute(&pool)
    .await;
    assert_eq!(code(ins), "ok");
}
