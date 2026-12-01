//! WF-14 schema (contracts §16.2, §16.7, §16.8): Y7 masked bank values, sealed salt per
//! workspace, duplicate bill candidates, widened kind / purpose / run and case keys.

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
    a: Uuid,
    b: Uuid,
    rr: Uuid,
    gr: Uuid,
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
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf14_vendor_dedupe') RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .fetch_one(pool)
    .await
    .unwrap();
    let gr: Uuid = sqlx::query_scalar(
        "INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
         VALUES ($1, 'wf14_vendor_dedupe', '{}', repeat('a', 64)) RETURNING id",
    )
    .bind(f.ws)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        conn: f.conn,
        a,
        b,
        rr,
        gr,
    }
}

async fn snap(
    pool: &PgPool,
    w: &W,
    entity: Uuid,
    bank: &str,
    last4: &str,
    hash: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO vendor_bank_snapshots (workspace_id, entity_id, partner_ext_id, bank_ext_id,
             read_run_id, last4, number_hash, fetched_at)
         VALUES ($1, $2, '41', $3, $4, $5, $6, now()) RETURNING id",
    )
    .bind(w.ws)
    .bind(entity)
    .bind(bank)
    .bind(w.rr)
    .bind(last4)
    .bind(hash)
    .fetch_one(pool)
    .await
}

async fn vendor(pool: &PgPool, ws: Uuid, kind: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO group_parties (workspace_id, kind, label) VALUES ($1, $2, 'Mavuno') RETURNING id",
    )
    .bind(ws)
    .bind(kind)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn candidate(
    pool: &PgPool,
    w: &W,
    party: Uuid,
    records: usize,
    entities: i16,
) -> Result<Uuid, sqlx::Error> {
    let ids: Vec<Uuid> = (0..records).map(|_| Uuid::now_v7()).collect();
    sqlx::query_scalar(
        "INSERT INTO dup_bill_candidates (workspace_id, group_run_id, vendor_party_id, normalized_ref,
             currency_ref, amount, record_ids, entity_count)
         VALUES ($1, $2, $3, 'INV778', 'KES', 1500.00, $4, $5) RETURNING id",
    )
    .bind(w.ws)
    .bind(w.gr)
    .bind(party)
    .bind(&ids)
    .bind(entities)
    .fetch_one(pool)
    .await
}

const HASH: &str = "4f1c7a9e2b3d4f1c7a9e2b3d4f1c7a9e2b3d4f1c7a9e2b3d4f1c7a9e2b3d4f1c";

#[sqlx::test]
async fn wf14_kind_purpose_run_and_case_keys_accepted(pool: PgPool) {
    let w = w(&pool, "wf14a").await;
    let rec = sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'partner_bank', '51', now(), '{}')",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(w.rr)
    .execute(&pool)
    .await;
    assert_eq!(code(rec), "ok");
    let case = sqlx::query(
        "INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
             reason, read_run_id, evidence)
         VALUES ($1, 'wf14_vendor_dedupe', $2, $3, 'dupbill:x:INV778:KES', 'duplicate_bill', $4, '{}')",
    )
    .bind(w.ws)
    .bind(w.gr)
    .bind(w.a)
    .bind(w.rr)
    .execute(&pool)
    .await;
    assert_eq!(code(case), "ok");
}

#[sqlx::test]
async fn wf14_bank_hash_never_stores_number(pool: PgPool) {
    let w = w(&pool, "wf14b").await;
    assert_eq!(code(snap(&pool, &w, w.a, "51", "1234", HASH).await), "ok");
    // a raw account number in the hash column, a long or lower-case last4: refused
    assert_eq!(
        code(snap(&pool, &w, w.a, "52", "1234", "KE1234567890123456").await),
        CHECK
    );
    assert_eq!(code(snap(&pool, &w, w.a, "53", "71234", HASH).await), CHECK);
    assert_eq!(code(snap(&pool, &w, w.a, "54", "ab12", HASH).await), CHECK);
    // one row per bank record per read; never updated
    assert_eq!(code(snap(&pool, &w, w.b, "51", "1234", HASH).await), UNIQUE);
    let upd =
        sqlx::query("UPDATE vendor_bank_snapshots SET last4 = '9999' WHERE workspace_id = $1")
            .bind(w.ws)
            .execute(&pool)
            .await;
    assert_ne!(code(upd), "ok");
}

#[sqlx::test]
async fn wf14_salt_sealed_one_per_workspace(pool: PgPool) {
    let w = w(&pool, "wf14c").await;
    let put = |key: &'static str, len: usize| {
        sqlx::query(
            "INSERT INTO group_hash_salts (workspace_id, key_id, sealed) VALUES ($1, $2, $3)",
        )
        .bind(w.ws)
        .bind(key)
        .bind(vec![7u8; len])
    };
    assert_eq!(code(put("not-hex", 104).execute(&pool).await), CHECK);
    assert_eq!(
        code(put("0123456789abcdef", 32).execute(&pool).await),
        CHECK
    );
    assert_eq!(
        code(put("0123456789abcdef", 104).execute(&pool).await),
        "ok"
    );
    assert_eq!(
        code(put("0123456789abcdef", 104).execute(&pool).await),
        UNIQUE
    );
}

#[sqlx::test]
async fn wf14_candidate_checks(pool: PgPool) {
    let w = w(&pool, "wf14d").await;
    let v = vendor(&pool, w.ws, "vendor").await;
    let c = vendor(&pool, w.ws, "customer").await;
    assert_eq!(code(candidate(&pool, &w, v, 2, 2).await), "ok");
    assert_eq!(code(candidate(&pool, &w, v, 2, 2).await), UNIQUE);
    assert_eq!(code(candidate(&pool, &w, c, 2, 2).await), FK);
    assert_eq!(code(candidate(&pool, &w, v, 1, 2).await), CHECK);
    assert_eq!(code(candidate(&pool, &w, v, 3, 1).await), CHECK);
}

#[sqlx::test]
async fn wf14_other_workspace_refused(pool: PgPool) {
    let w = w(&pool, "wf14e").await;
    let other = self::w(&pool, "wf14z").await;
    // another workspace's entity or read run cannot hold this workspace's bank snapshot
    assert_eq!(code(snap(&pool, &w, other.a, "51", "1234", HASH).await), FK);
    let v = vendor(&pool, other.ws, "vendor").await;
    assert_eq!(code(candidate(&pool, &w, v, 2, 2).await), FK);
}
