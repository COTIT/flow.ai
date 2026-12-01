//! WF-11 schema (contracts §16.2, §16.5): Y2 group parties and links, widened kind/purpose/run key.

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
    user: Uuid,
    a: Uuid,
    b: Uuid,
}

async fn entity(pool: &PgPool, ws: Uuid, conn: Uuid, scope: &str, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         VALUES ($1, $2, $3, 'E ' || $3, 'KES', $4) RETURNING id",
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
    W {
        ws: f.ws,
        user: f.requester,
        a: entity(pool, f.ws, f.conn, "1", f.requester).await,
        b: entity(pool, f.ws, f.conn, "2", f.requester).await,
    }
}

async fn party(pool: &PgPool, ws: Uuid, kind: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO group_parties (workspace_id, kind, label) VALUES ($1, $2, 'Duka Bora') RETURNING id",
    )
    .bind(ws)
    .bind(kind)
    .fetch_one(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
async fn link(
    pool: &PgPool,
    ws: Uuid,
    party: Uuid,
    entity: Uuid,
    ext: &str,
    basis: &str,
    key: Option<&str>,
    status: &str,
    by: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
             match_key, status, decided_by, decided_at)
         VALUES ($1, $2, 'customer', $3, $4, $5, $6, $7, $8, CASE WHEN $8 IS NULL THEN NULL ELSE now() END)
         RETURNING id",
    )
    .bind(ws)
    .bind(party)
    .bind(entity)
    .bind(ext)
    .bind(basis)
    .bind(key)
    .bind(status)
    .bind(by)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf11_partner_kind_purpose_and_run_key_accepted(pool: PgPool) {
    let f = fx(&pool, "wf11a").await;
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf11_customer_view') RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rec = sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'partner', '7', now(), '{}')",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(rr)
    .execute(&pool)
    .await;
    assert_eq!(code(rec), "ok");
    let run = sqlx::query(
        "INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
         VALUES ($1, 'wf11_customer_view', '{}', repeat('a', 64))",
    )
    .bind(f.ws)
    .execute(&pool)
    .await;
    assert_eq!(code(run), "ok");
}

#[sqlx::test]
async fn wf11_one_ext_id_one_confirmed_party(pool: PgPool) {
    let w = w(&pool, "wf11b").await;
    let p1 = party(&pool, w.ws, "customer").await.unwrap();
    let p2 = party(&pool, w.ws, "customer").await.unwrap();
    let ok = link(
        &pool,
        w.ws,
        p1,
        w.a,
        "7",
        "manual",
        None,
        "confirmed",
        Some(w.user),
    )
    .await;
    assert_eq!(code(ok), "ok");
    // a second confirmed party for the same record is refused; a suggestion is fine
    let taken = link(
        &pool,
        w.ws,
        p2,
        w.a,
        "7",
        "manual",
        None,
        "confirmed",
        Some(w.user),
    )
    .await;
    assert_eq!(code(taken), UNIQUE);
    let sug = link(
        &pool,
        w.ws,
        p2,
        w.a,
        "7",
        "tax_id",
        Some("P051"),
        "suggested",
        None,
    )
    .await;
    assert_eq!(code(sug), "ok");
    // same party + entity + record twice is refused (no duplicate suggestion)
    let dup = link(
        &pool,
        w.ws,
        p2,
        w.a,
        "7",
        "email",
        Some("x"),
        "suggested",
        None,
    )
    .await;
    assert_eq!(code(dup), UNIQUE);
}

#[sqlx::test]
async fn wf11_link_checks(pool: PgPool) {
    let w = w(&pool, "wf11c").await;
    let p = party(&pool, w.ws, "customer").await.unwrap();
    assert_eq!(code(party(&pool, w.ws, "supplier").await), CHECK);
    // manual has no key; key-based has one
    let r = link(
        &pool,
        w.ws,
        p,
        w.a,
        "1",
        "manual",
        Some("k"),
        "confirmed",
        Some(w.user),
    )
    .await;
    assert_eq!(code(r), CHECK);
    let r = link(&pool, w.ws, p, w.a, "1", "tax_id", None, "suggested", None).await;
    assert_eq!(code(r), CHECK);
    // confirmed needs a decider; suggested has none
    let r = link(
        &pool,
        w.ws,
        p,
        w.a,
        "1",
        "tax_id",
        Some("k"),
        "confirmed",
        None,
    )
    .await;
    assert_eq!(code(r), CHECK);
    let r = link(
        &pool,
        w.ws,
        p,
        w.b,
        "1",
        "tax_id",
        Some("k"),
        "suggested",
        Some(w.user),
    )
    .await;
    assert_eq!(code(r), CHECK);
    // link kind must match the party kind
    let r = sqlx::query(
        "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis)
         VALUES ($1, $2, 'vendor', $3, '9', 'manual')",
    )
    .bind(w.ws)
    .bind(p)
    .bind(w.a)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
}

#[sqlx::test]
async fn wf11_other_workspace_refused(pool: PgPool) {
    let w = w(&pool, "wf11d").await;
    let other = w_other(&pool).await;
    let p = party(&pool, w.ws, "customer").await.unwrap();
    // an entity of another workspace cannot be linked
    let r = link(
        &pool,
        w.ws,
        p,
        other,
        "1",
        "manual",
        None,
        "confirmed",
        Some(w.user),
    )
    .await;
    assert_eq!(code(r), FK);
}

async fn w_other(pool: &PgPool) -> Uuid {
    w(pool, "wf11z").await.a
}
