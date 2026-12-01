//! WF-12 schema (contracts §16.2, §16.7): Y5 group chart + maps, close packs, widened
//! kind/purpose/run key, checks and cross-workspace refusal.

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
    entity: Uuid,
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let entity = sqlx::query_scalar(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         VALUES ($1, $2, '1', 'HQ', 'KES', $3) RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        conn: f.conn,
        entity,
    }
}

async fn account(pool: &PgPool, ws: Uuid, code: &str, class: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO group_accounts (workspace_id, code, name, class) VALUES ($1, $2, 'Cash', $3)
         RETURNING id",
    )
    .bind(ws)
    .bind(code)
    .bind(class)
    .fetch_one(pool)
    .await
}

async fn map(pool: &PgPool, ws: Uuid, entity: Uuid, ext: &str, acc: Uuid) -> String {
    code(
        sqlx::query(
            "INSERT INTO group_account_maps (workspace_id, entity_id, account_ext_id, group_account_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(ws)
        .bind(entity)
        .bind(ext)
        .bind(acc)
        .execute(pool)
        .await,
    )
}

async fn pack(pool: &PgPool, ws: Uuid) -> Uuid {
    sqlx::query_scalar(
        "WITH g AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
                    VALUES ($1, 'wf12_close_pack', '{}', repeat('b', 64)) RETURNING id)
         INSERT INTO close_packs (workspace_id, group_run_id, period_end)
         SELECT $1, g.id, '2026-10-31' FROM g RETURNING id",
    )
    .bind(ws)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf12_tb_kind_purpose_and_run_key_accepted(pool: PgPool) {
    let w = w(&pool, "wf12a").await;
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
         VALUES ($1, $2, 'wf12_close_pack') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rec = sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'tb_line', '1000', now(), '{}')",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(rr)
    .execute(&pool)
    .await;
    assert_eq!(code(rec), "ok");
    let p = pack(&pool, w.ws).await;
    let status: String = sqlx::query_scalar("SELECT status FROM close_packs WHERE id = $1")
        .bind(p)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "collecting");
}

#[sqlx::test]
async fn wf12_group_chart_and_map_checks(pool: PgPool) {
    let w = w(&pool, "wf12b").await;
    let cash = account(&pool, w.ws, "1000", "asset").await.unwrap();
    assert_eq!(code(account(&pool, w.ws, "1000", "asset").await), UNIQUE);
    assert_eq!(code(account(&pool, w.ws, "1100", "revenue").await), CHECK);
    assert_eq!(code(account(&pool, w.ws, "", "asset").await), CHECK);
    assert_eq!(map(&pool, w.ws, w.entity, "121", cash).await, "ok");
    assert_eq!(
        map(&pool, w.ws, w.entity, "121", cash).await,
        UNIQUE,
        "one group account per entity account"
    );
    // a mapped group account cannot be deleted (409 entity_in_use upstream)
    let del = sqlx::query("DELETE FROM group_accounts WHERE id = $1")
        .bind(cash)
        .execute(&pool)
        .await;
    assert_eq!(code(del), FK);
}

#[sqlx::test]
async fn wf12_pack_rows_checks(pool: PgPool) {
    let w = w(&pool, "wf12c").await;
    let p = pack(&pool, w.ws).await;
    let ent = |status: &str| {
        sqlx::query(
            "INSERT INTO close_pack_entities (workspace_id, pack_id, entity_id, status)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(w.ws)
        .bind(p)
        .bind(w.entity)
        .bind(status.to_owned())
    };
    assert_eq!(code(ent("late").execute(&pool).await), CHECK);
    assert_eq!(code(ent("missing").execute(&pool).await), "ok");
    assert_eq!(code(ent("fetched").execute(&pool).await), UNIQUE);
    let line = |debit: &str, credit: &str| {
        sqlx::query(
            "INSERT INTO close_pack_lines (workspace_id, pack_id, entity_id, account_ext_id,
                 currency_ref, debit, credit)
             VALUES ($1, $2, $3, '121', 'KES', $4::numeric, $5::numeric)",
        )
        .bind(w.ws)
        .bind(p)
        .bind(w.entity)
        .bind(debit.to_owned())
        .bind(credit.to_owned())
    };
    assert_eq!(code(line("-1", "0").execute(&pool).await), CHECK);
    assert_eq!(code(line("10.50", "0").execute(&pool).await), "ok");
    assert_eq!(code(line("0", "1").execute(&pool).await), UNIQUE);
    // lines are a snapshot: never updated
    let upd = sqlx::query("UPDATE close_pack_lines SET debit = 1 WHERE pack_id = $1")
        .bind(p)
        .execute(&pool)
        .await;
    assert!(upd.is_err(), "close_pack_lines are append-only");
}

#[sqlx::test]
async fn wf12_other_workspace_refused(pool: PgPool) {
    let w = w(&pool, "wf12d").await;
    let other = w_other(&pool).await;
    let cash = account(&pool, w.ws, "1000", "asset").await.unwrap();
    // another workspace's entity cannot be mapped, nor packed
    assert_eq!(map(&pool, w.ws, other, "121", cash).await, FK);
    let p = pack(&pool, w.ws).await;
    let r = sqlx::query(
        "INSERT INTO close_pack_entities (workspace_id, pack_id, entity_id, status)
         VALUES ($1, $2, $3, 'missing')",
    )
    .bind(w.ws)
    .bind(p)
    .bind(other)
    .execute(&pool)
    .await;
    assert_eq!(code(r), FK);
}

async fn w_other(pool: &PgPool) -> Uuid {
    w(pool, "wf12z").await.entity
}
