//! WF-06 schema (contracts §11.10, §11.19): replenishment proposals and the widened key lists.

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
    user: Uuid,
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let pair: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by)
         SELECT workspace_id, 'wf06_replenish', source_connection_id, target_connection_id, '{}',
                created_by
         FROM integration_pairs WHERE id = $1 RETURNING id",
    )
    .bind(f.pair)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        pair,
        user: f.requester,
    }
}

/// Insert a proposal; `status`, `reasons`, `qty`, `rfq` vary per test.
async fn proposal(
    pool: &PgPool,
    w: &W,
    op: &str,
    status: &str,
    reasons: &[&str],
    qty: &str,
    rfq: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let reasons: Vec<String> = reasons.iter().map(|s| s.to_string()).collect();
    sqlx::query_scalar(
        "INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref, product_ref,
             location_ref, qty, uom_ref, rationale, status, blocked_reasons, result_rfq_ref)
         VALUES ($1, $2, $3, 'odoo:c:product.product:3', 'odoo:c:stock.location:5',
             $4::numeric, 'odoo:c:uom.uom:1', '{}', $5, $6, $7)
         RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(op)
    .bind(qty)
    .bind(status)
    .bind(&reasons)
    .bind(rfq)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf06_proposal_checks(pool: PgPool) {
    let w = w(&pool, "a").await;
    assert_eq!(
        code(proposal(&pool, &w, "o1", "draft", &[], "0", None).await),
        CHECK
    );
    assert_eq!(
        code(proposal(&pool, &w, "o2", "blocked", &[], "1", None).await),
        CHECK
    );
    assert_eq!(
        code(proposal(&pool, &w, "o3", "draft", &["unmapped"], "1", None).await),
        CHECK
    );
    assert_eq!(
        code(proposal(&pool, &w, "o4", "blocked", &["nope"], "1", None).await),
        CHECK
    );
    assert_eq!(
        code(proposal(&pool, &w, "o5", "done", &[], "1", None).await),
        CHECK
    );
    assert_eq!(
        code(proposal(&pool, &w, "o6", "paused", &[], "1", None).await),
        CHECK
    );
    let ok = proposal(
        &pool,
        &w,
        "o7",
        "blocked",
        &["missing_supplier", "unmapped"],
        "0.5",
        None,
    );
    assert_eq!(code(ok.await), "ok");
    assert_eq!(
        code(
            proposal(
                &pool,
                &w,
                "o8",
                "done",
                &[],
                "1",
                Some("odoo:c:purchase.order:11")
            )
            .await
        ),
        "ok"
    );
    assert_eq!(
        code(proposal(&pool, &w, "o9", "failed", &[], "1", None).await),
        "ok"
    );
}

#[sqlx::test]
async fn wf06_one_open_proposal_per_orderpoint(pool: PgPool) {
    let w = w(&pool, "a").await;
    proposal(&pool, &w, "op", "draft", &[], "1", None)
        .await
        .unwrap();
    for s in ["draft", "pending_approval", "approved", "executing"] {
        assert_eq!(
            code(proposal(&pool, &w, "op", s, &[], "1", None).await),
            UNIQUE,
            "{s}"
        );
    }
    let b = proposal(&pool, &w, "op", "blocked", &["unmapped"], "1", None);
    assert_eq!(code(b.await), UNIQUE);
    for s in ["rejected", "superseded", "failed"] {
        assert_eq!(
            code(proposal(&pool, &w, "op", s, &[], "1", None).await),
            "ok",
            "{s}"
        );
    }
}

#[sqlx::test]
async fn wf06_other_workspace_refused_by_fk(pool: PgPool) {
    let a = w(&pool, "a").await;
    let b = w(&pool, "b").await;
    let r = sqlx::query(
        "INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref, product_ref,
             location_ref, qty, uom_ref, rationale)
         VALUES ($1, $2, 'o', 'p', 'l', 1, 'u', '{}')",
    )
    .bind(b.ws)
    .bind(a.pair)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
    let id = proposal(&pool, &b, "o", "draft", &[], "1", None)
        .await
        .unwrap();
    let req: Uuid = sqlx::query_scalar(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status)
         VALUES ($1, 'wf06_replenish', $2, 'o', 1, repeat('a', 64), '{}', 0, 'XXX', 0,
             'integration.approve', $3, 'pending') RETURNING id",
    )
    .bind(a.ws)
    .bind(a.pair)
    .bind(a.user)
    .fetch_one(&pool)
    .await
    .unwrap();
    let r = sqlx::query("UPDATE replenish_proposals SET approval_request_id = $2 WHERE id = $1")
        .bind(id)
        .bind(req)
        .execute(&pool)
        .await;
    assert_eq!(code(r), FK);
}

#[sqlx::test]
async fn wf06_key_accepted_on_workflow_tables(pool: PgPool) {
    let w = w(&pool, "a").await;
    let req: Uuid = sqlx::query_scalar(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status)
         VALUES ($1, 'wf06_replenish', $2, 'o', 1, repeat('a', 64), '{}', 0, 'XXX', 0,
             'integration.approve', $3, 'pending') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.pair)
    .bind(w.user)
    .fetch_one(&pool)
    .await
    .unwrap();
    let exec: Uuid = sqlx::query_scalar(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
             correlation_id, status)
         VALUES ($1, $2, 'wf06_replenish', 'vz-' || repeat('b', 32), 'queued') RETURNING id",
    )
    .bind(w.ws)
    .bind(req)
    .fetch_one(&pool)
    .await
    .unwrap();
    let r = sqlx::query(
        "INSERT INTO exchange_expectations (workspace_id, workflow_key, correlation_id,
             execution_id, source_ref, target_kind, target_external_id, due_at)
         VALUES ($1, 'wf06_replenish', 'vz-' || repeat('b', 32), $2, 'o',
             'stock.warehouse.orderpoint', '1', now())",
    )
    .bind(w.ws)
    .bind(exec)
    .execute(&pool)
    .await;
    assert_eq!(code(r), "ok");
    let r = sqlx::query(
        "INSERT INTO approval_policies (workspace_id, workflow_key, currency_ref, threshold_minor, created_by)
         VALUES ($1, 'wf06_replenish', 'EUR', 0, $2)",
    )
    .bind(w.ws)
    .bind(w.user)
    .execute(&pool)
    .await;
    assert_eq!(code(r), "ok");
}
