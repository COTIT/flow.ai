//! WF-08 dispatch schema (contracts §14): single-ERP pairs, plans, lines, write steps, widened keys.

use sqlx::PgPool;
use uuid::Uuid;

use super::approvals_schema::fx;

const CHECK: &str = "23514";
const FK: &str = "23503";
const UNIQUE: &str = "23505";
const RESTRICT: &str = "23001";
const FP: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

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
    approver: Uuid,
    run: Uuid,
}

async fn pair(pool: &PgPool, ws: Uuid, conn: Uuid, user: Uuid) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by)
         VALUES ($1, 'wf08_dispatch', $2, $2, '{}', $3) RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .bind(user)
    .fetch_one(pool)
    .await
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let pair = pair(pool, f.ws, f.conn, f.requester).await.unwrap();
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf08_dispatch') RETURNING id",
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
        approver: f.approver,
        run,
    }
}

async fn plan(pool: &PgPool, w: &W, order: &str, status: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id,
             status, options, option)
         VALUES ($1, $2, $3, 'S1', $4, $5, '{ship_all,wait}',
             CASE WHEN $5 IN ('pending_approval','executing') THEN 'ship_all' END)
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(order)
    .bind(w.run)
    .bind(status)
    .fetch_one(pool)
    .await
}

async fn request(pool: &PgPool, w: &W, subject: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status, decided_by, decided_at)
         VALUES ($1, 'wf08_dispatch', $2, $3, 1, $4, '{}', 0, 'XXX', 0, 'integration.approve', $5,
             'approved', $6, now())
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(subject)
    .bind(FP)
    .bind(w.user)
    .bind(w.approver)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn execution(pool: &PgPool, w: &W, req: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
             correlation_id, status)
         VALUES ($1, $2, 'wf08_dispatch', 'vz-' || replace(gen_random_uuid()::text, '-', ''), 'queued')
         RETURNING id",
    )
    .bind(w.ws)
    .bind(req)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf08_key_accepted_on_every_list(pool: PgPool) {
    let w = w(&pool, "wf08keys").await;
    let req = request(&pool, &w, "odoo:c:sale.order:1").await;
    let exec = execution(&pool, &w, req).await;
    sqlx::query(
        "INSERT INTO exchange_expectations (workspace_id, workflow_key, correlation_id, execution_id,
             source_ref, target_kind, target_external_id, due_at)
         VALUES ($1, 'wf08_dispatch', 'vz-' || replace(gen_random_uuid()::text, '-', ''), $2,
             'odoo:c:sale.order:1', 'stock.picking', '7', now())",
    )
    .bind(w.ws)
    .bind(exec)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO approval_policies (workspace_id, workflow_key, currency_ref, threshold_minor,
             created_by)
         VALUES ($1, 'wf08_dispatch', 'XXX', 0, $2)",
    )
    .bind(w.ws)
    .bind(w.user)
    .execute(&pool)
    .await
    .unwrap();
    for kind in ["delivery_move", "product_stock", "sales_order"] {
        sqlx::query(
            "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
                 fetched_at, raw)
             VALUES ($1, $2, $3, $4, '1', now(), '{}')",
        )
        .bind(w.ws)
        .bind(w.conn)
        .bind(w.run)
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Lists still refuse unknown values.
    let bad = sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'nonsense', '1', now(), '{}')",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(w.run)
    .execute(&pool)
    .await;
    assert_eq!(code(bad), CHECK);
}

#[sqlx::test]
async fn wf08_pair_target_is_source_only_for_dispatch(pool: PgPool) {
    let w = w(&pool, "wf08target").await;
    let r = sqlx::query(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by)
         VALUES ($1, 'wf01_purchase', $2, $2, '{}', $3)",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(w.user)
    .execute(&pool)
    .await;
    assert_eq!(code(r), CHECK);
    // One single-ERP dispatch pair per source connection (integration_pairs_key).
    assert_eq!(code(pair(&pool, w.ws, w.conn, w.user).await), UNIQUE);
}

#[sqlx::test]
async fn wf08_one_open_plan_per_order(pool: PgPool) {
    let w = w(&pool, "wf08open").await;
    plan(&pool, &w, "odoo:c:sale.order:1", "proposed")
        .await
        .unwrap();
    assert_eq!(
        code(plan(&pool, &w, "odoo:c:sale.order:1", "proposed").await),
        UNIQUE
    );
    assert_eq!(
        code(plan(&pool, &w, "odoo:c:sale.order:1", "pending_approval").await),
        UNIQUE
    );
    // Terminal plans do not block a new one.
    plan(&pool, &w, "odoo:c:sale.order:2", "superseded")
        .await
        .unwrap();
    plan(&pool, &w, "odoo:c:sale.order:2", "proposed")
        .await
        .unwrap();
}

#[sqlx::test]
async fn wf08_plan_checks(pool: PgPool) {
    let w = w(&pool, "wf08checks").await;
    let run = |sql: &'static str| {
        let pool = pool.clone();
        let (ws, pair, rr) = (w.ws, w.pair, w.run);
        async move {
            sqlx::query(sql)
                .bind(ws)
                .bind(pair)
                .bind(rr)
                .execute(&pool)
                .await
        }
    };
    // pending approval needs a write option
    let r = run("INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id, status, options, option)
                 VALUES ($1, $2, 'o:1', 'S', $3, 'pending_approval', '{wait}', 'wait')").await;
    assert_eq!(code(r), CHECK);
    // done needs a result
    let r = run("INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id, status, options, option)
                 VALUES ($1, $2, 'o:2', 'S', $3, 'done', '{split}', 'split')").await;
    assert_eq!(code(r), CHECK);
    // unknown option / blocked reason
    let r = run("INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id, status, options)
                 VALUES ($1, $2, 'o:3', 'S', $3, 'proposed', '{ship_some}')").await;
    assert_eq!(code(r), CHECK);
    let r = run("INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id, status, options, blocked_reasons)
                 VALUES ($1, $2, 'o:4', 'S', $3, 'proposed', '{}', '{because}')").await;
    assert_eq!(code(r), CHECK);
    // negative backorder refused
    let p = plan(&pool, &w, "o:5", "proposed").await.unwrap();
    let r = sqlx::query(
        "INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref, product_label,
             uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty, backorder_qty)
         VALUES ($1, $2, 'm1', 'p1', 'P', 'Units', 80, 0, 56, 56, -1)",
    )
    .bind(w.ws)
    .bind(p)
    .execute(&pool)
    .await;
    assert_eq!(code(r), CHECK);
}

#[sqlx::test]
async fn wf08_write_step_set_once(pool: PgPool) {
    let w = w(&pool, "wf08steps").await;
    let req = request(&pool, &w, "odoo:c:sale.order:9").await;
    let exec = execution(&pool, &w, req).await;
    let step = |s: &'static str| {
        let pool = pool.clone();
        let ws = w.ws;
        async move {
            sqlx::query(
                "INSERT INTO dispatch_write_steps (workspace_id, execution_id, attempt_no, step) VALUES ($1, $2, 1, $3)",
            )
            .bind(ws)
            .bind(exec)
            .bind(s)
            .execute(&pool)
            .await
        }
    };
    step("reserve").await.unwrap();
    assert_eq!(code(step("reserve").await), UNIQUE);
    assert_eq!(code(step("ship").await), CHECK);
    let set = |outcome: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "UPDATE dispatch_write_steps SET outcome = $2, sent_at = now()
                 WHERE execution_id = $1 AND step = 'reserve'",
            )
            .bind(exec)
            .bind(outcome)
            .execute(&pool)
            .await
        }
    };
    set("done").await.unwrap();
    assert_eq!(code(set("ambiguous").await), RESTRICT);
    let del = sqlx::query("DELETE FROM dispatch_write_steps WHERE execution_id = $1")
        .bind(exec)
        .execute(&pool)
        .await;
    assert_eq!(code(del), RESTRICT);
}

#[sqlx::test]
async fn wf08_cross_workspace_fk_refused(pool: PgPool) {
    let a = w(&pool, "wf08a").await;
    let b = w(&pool, "wf08b").await;
    // plan in A pointing at B's pair
    let r = sqlx::query(
        "INSERT INTO dispatch_plans (workspace_id, pair_id, order_ref, order_name, read_run_id, status, options)
         VALUES ($1, $2, 'o:1', 'S', $3, 'proposed', '{}')",
    )
    .bind(a.ws)
    .bind(b.pair)
    .bind(a.run)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    // line in A pointing at B's plan
    let pb = plan(&pool, &b, "o:2", "proposed").await.unwrap();
    let r = sqlx::query(
        "INSERT INTO dispatch_plan_lines (workspace_id, plan_id, move_ref, product_ref, product_label,
             uom_label, open_qty, reserved_qty, free_now_qty, ship_now_qty, backorder_qty)
         VALUES ($1, $2, 'm1', 'p1', 'P', 'Units', 1, 0, 1, 1, 0)",
    )
    .bind(a.ws)
    .bind(pb)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    // write step in A pointing at B's execution
    let req = request(&pool, &b, "o:3").await;
    let exec_b = execution(&pool, &b, req).await;
    let r = sqlx::query(
        "INSERT INTO dispatch_write_steps (workspace_id, execution_id, attempt_no, step) VALUES ($1, $2, 1, 'note')",
    )
    .bind(a.ws)
    .bind(exec_b)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    let _ = (a.approver, b.user);
}
