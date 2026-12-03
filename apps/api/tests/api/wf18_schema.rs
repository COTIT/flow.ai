//! WF-18 schema (contracts §16.2, §16.6, §16.7): widened purpose / run / case keys and reason,
//! append-only `bank_change_callbacks` with the one allowed number source.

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
    user: Uuid,
    case: Uuid,
}

async fn w(pool: &PgPool, name: &str) -> W {
    let f = fx(pool, name).await;
    let (case,): (Uuid,) = sqlx::query_as(
        "WITH e AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    VALUES ($1, $2, '1', 'Retail', 'KES', $3) RETURNING id),
              rr AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                     VALUES ($1, $2, 'wf18_bank_change') RETURNING id),
              gr AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
                     VALUES ($1, 'wf18_bank_change', '{}', repeat('a', 64)) RETURNING id)
         INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
             reason, read_run_id, evidence)
         SELECT $1, 'wf18_bank_change', gr.id, e.id, 'bank:' || e.id || ':41:51',
                'bank_details_changed', rr.id, '{}'
         FROM e, rr, gr RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .bind(f.requester)
    .fetch_one(pool)
    .await
    .unwrap();
    W {
        ws: f.ws,
        user: f.approver,
        case,
    }
}

async fn callback(
    pool: &PgPool,
    ws: Uuid,
    case: Uuid,
    user: Uuid,
    source: &str,
    contact: &str,
    outcome: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO bank_change_callbacks (workspace_id, case_id, recorded_by, called_at,
             number_source, contact_name, outcome)
         VALUES ($1, $2, $3, now(), $4, $5, $6) RETURNING id",
    )
    .bind(ws)
    .bind(case)
    .bind(user)
    .bind(source)
    .bind(contact)
    .bind(outcome)
    .fetch_one(pool)
    .await
}

#[sqlx::test]
async fn wf18_keys_reason_and_callback_rules(pool: PgPool) {
    let w = w(&pool, "wf18a").await;
    let ok = callback(
        &pool,
        w.ws,
        w.case,
        w.user,
        "previous_master_data",
        "Jane at Mwanzo",
        "confirmed",
    )
    .await;
    assert_eq!(code(ok), "ok");
    // the number must come from the previous master data; outcome and contact are checked
    let cb = |src, contact, outcome| callback(&pool, w.ws, w.case, w.user, src, contact, outcome);
    assert_eq!(code(cb("vendor_email", "Jane", "confirmed").await), CHECK);
    assert_eq!(
        code(cb("previous_master_data", "Jane", "maybe").await),
        CHECK
    );
    assert_eq!(
        code(cb("previous_master_data", "", "no_answer").await),
        CHECK
    );
    // append-only
    let upd =
        sqlx::query("UPDATE bank_change_callbacks SET outcome = 'refused' WHERE workspace_id = $1")
            .bind(w.ws)
            .execute(&pool)
            .await;
    assert_ne!(code(upd), "ok");
    let del = sqlx::query("DELETE FROM bank_change_callbacks WHERE workspace_id = $1")
        .bind(w.ws)
        .execute(&pool)
        .await;
    assert_ne!(code(del), "ok");
}

#[sqlx::test]
async fn wf18_other_workspace_refused(pool: PgPool) {
    let w = w(&pool, "wf18b").await;
    let other = self::w(&pool, "wf18z").await;
    // a callback can only sit on a case of its own workspace
    let r = callback(
        &pool,
        other.ws,
        w.case,
        other.user,
        "previous_master_data",
        "Jane",
        "confirmed",
    )
    .await;
    assert_eq!(code(r), FK);
}
