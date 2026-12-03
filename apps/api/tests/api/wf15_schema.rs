//! WF-15 schema (contracts §16.2, §16.9, §16.10): Y6 one approval → N executions on the shared
//! tables, item templates, proposals and per-entity targets, widened kind / purpose / keys.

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
    requester: Uuid,
    approver: Uuid,
    a: Uuid,
    b: Uuid,
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let ent = |scope: &'static str| {
        sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                 functional_currency_ref, created_by)
             VALUES ($1, $2, $3, 'E ' || $3, 'KES', $4) RETURNING id",
        )
        .bind(f.ws)
        .bind(f.conn)
        .bind(scope)
        .bind(f.requester)
        .fetch_one(pool)
    };
    let a = ent("1").await.unwrap();
    let b = ent("2").await.unwrap();
    W {
        ws: f.ws,
        conn: f.conn,
        pair: f.pair,
        requester: f.requester,
        approver: f.approver,
        a,
        b,
    }
}

async fn request(pool: &PgPool, w: &W, key: &str, pair: Option<Uuid>) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status)
         VALUES ($1, $2, $3, 'wf15:' || gen_random_uuid(), 1, repeat('a', 64), '{}', 0, 'XXX', 0,
             'integration.approve', $4, 'pending')
         RETURNING id",
    )
    .bind(w.ws)
    .bind(key)
    .bind(pair)
    .bind(w.requester)
    .fetch_one(pool)
    .await
}

async fn execution(
    pool: &PgPool,
    w: &W,
    req: Uuid,
    entity: Option<Uuid>,
    step: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
             correlation_id, status, target_entity_id, target_step)
         SELECT $1, $2, workflow_key, 'vz-' || replace(gen_random_uuid()::text, '-', ''), 'queued',
             $3, $4
         FROM approval_requests WHERE id = $2
         RETURNING id",
    )
    .bind(w.ws)
    .bind(req)
    .bind(entity)
    .bind(step)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf15_request_needs_no_pair_others_still_do(pool: PgPool) {
    let w = w(&pool, "a").await;
    assert_eq!(
        code(request(&pool, &w, "wf15_item_onboard", None).await),
        "ok"
    );
    assert_eq!(
        code(request(&pool, &w, "wf01_purchase", None).await),
        CHECK,
        "approval_requests_pair_required"
    );
    assert_eq!(
        code(request(&pool, &w, "wf01_purchase", Some(w.pair)).await),
        "ok"
    );
}

#[sqlx::test]
async fn one_execution_per_request_target_and_step(pool: PgPool) {
    let w = w(&pool, "a").await;
    let req = request(&pool, &w, "wf15_item_onboard", None).await.unwrap();
    let step = Some("item_create");
    assert_eq!(code(execution(&pool, &w, req, Some(w.a), step).await), "ok");
    assert_eq!(code(execution(&pool, &w, req, Some(w.b), step).await), "ok");
    assert_eq!(
        code(execution(&pool, &w, req, Some(w.a), step).await),
        UNIQUE
    );
    assert_eq!(
        code(execution(&pool, &w, req, Some(w.a), Some("Bad step")).await),
        CHECK
    );
    // Wave-1 rows keep one execution per request (both NULL, NULLS NOT DISTINCT).
    let wf01 = request(&pool, &w, "wf01_purchase", Some(w.pair))
        .await
        .unwrap();
    assert_eq!(code(execution(&pool, &w, wf01, None, None).await), "ok");
    assert_eq!(code(execution(&pool, &w, wf01, None, None).await), UNIQUE);
    // Another workspace's entity is refused (composite FK).
    let o = super::wf15_schema::w(&pool, "o").await;
    assert_eq!(
        code(execution(&pool, &w, req, Some(o.a), Some("other")).await),
        FK
    );
}

async fn proposal(pool: &PgPool, w: &W, status: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO item_proposals (workspace_id, label, fields, status, requested_by)
         VALUES ($1, 'Maize flour 2 kg', '{\"code\": \"MF-2KG\"}', $2, $3) RETURNING id",
    )
    .bind(w.ws)
    .bind(status)
    .bind(w.requester)
    .fetch_one(pool)
    .await
}

async fn target(
    pool: &PgPool,
    w: &W,
    p: Uuid,
    entity: Uuid,
    status: &str,
    reasons: &[&str],
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO item_proposal_targets (workspace_id, proposal_id, entity_id, fields, status,
             blocked_reasons)
         VALUES ($1, $2, $3, '{}', $4, $5) RETURNING id",
    )
    .bind(w.ws)
    .bind(p)
    .bind(entity)
    .bind(status)
    .bind(reasons)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn proposals_and_targets_hold_their_rules(pool: PgPool) {
    let w = w(&pool, "a").await;
    assert_eq!(code(proposal(&pool, &w, "superseded").await), CHECK);
    let p = proposal(&pool, &w, "draft").await.unwrap();
    for s in [
        "blocked",
        "pending_approval",
        "approved",
        "executing",
        "done",
        "partially_done",
        "failed",
        "rejected",
    ] {
        assert_eq!(code(proposal(&pool, &w, s).await), "ok", "{s}");
    }
    let bad = sqlx::query(
        "INSERT INTO item_proposals (workspace_id, label, fields, status, requested_by)
         VALUES ($1, 'x', '[]', 'draft', $2)",
    )
    .bind(w.ws)
    .bind(w.requester)
    .execute(&pool)
    .await;
    assert_eq!(code(bad), CHECK, "fields is an object");
    assert_eq!(code(target(&pool, &w, p, w.a, "pending", &[]).await), "ok");
    assert_eq!(
        code(target(&pool, &w, p, w.a, "pending", &[]).await),
        UNIQUE
    );
    assert_eq!(
        code(target(&pool, &w, p, w.b, "blocked", &[]).await),
        CHECK,
        "blocked needs a reason"
    );
    assert_eq!(
        code(target(&pool, &w, p, w.b, "pending", &["missing_field:uom"]).await),
        CHECK,
        "a reason only when blocked"
    );
    assert_eq!(
        code(target(&pool, &w, p, w.b, "blocked", &["missing_field:uom"]).await),
        "ok"
    );
    let o = super::wf15_schema::w(&pool, "o").await;
    assert_eq!(
        code(target(&pool, &w, p, o.a, "pending", &[]).await),
        FK,
        "entity of another workspace"
    );
    // Done needs the record id in the ERP.
    let done = sqlx::query("UPDATE item_proposal_targets SET status = 'done' WHERE proposal_id = $1 AND entity_id = $2")
        .bind(p)
        .bind(w.a)
        .execute(&pool)
        .await;
    assert_eq!(code(done), CHECK);
    // Templates: one per entity, an object.
    let tpl = |defaults: &'static str| {
        sqlx::query(
            "INSERT INTO item_templates (workspace_id, entity_id, defaults, updated_by)
             VALUES ($1, $2, $3::jsonb, $4)",
        )
        .bind(w.ws)
        .bind(w.a)
        .bind(defaults)
        .bind(w.approver)
        .execute(&pool)
    };
    assert_eq!(code(tpl("[]").await), CHECK);
    assert_eq!(code(tpl("{\"uom\": \"Units\"}").await), "ok");
    assert_eq!(code(tpl("{}").await), UNIQUE);
}

#[sqlx::test]
async fn item_kind_purpose_and_expectation_key_accepted(pool: PgPool) {
    let w = w(&pool, "a").await;
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf15_item_onboard') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rec = sqlx::query(
        "INSERT INTO ext_records (workspace_id, read_run_id, connection_id, kind, ext_id, item_ref,
             fetched_at, raw)
         VALUES ($1, $2, $3, 'item', '41', 'MF-2KG', now(), '{}')",
    )
    .bind(w.ws)
    .bind(run)
    .bind(w.conn)
    .execute(&pool)
    .await;
    assert_eq!(code(rec), "ok");
    let exp = sqlx::query(
        "INSERT INTO exchange_expectations (workspace_id, workflow_key, correlation_id, source_ref,
             target_kind, target_external_id, due_at)
         VALUES ($1, 'wf15_item_onboard', 'vz-' || repeat('b', 32), 'wf15:x', 'item', 'MF-2KG', now())",
    )
    .bind(w.ws)
    .execute(&pool)
    .await;
    assert_eq!(code(exp), "ok");
}
