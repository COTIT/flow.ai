//! WF-10 schema (contracts §16.2, §16.7): in-transit rules and lines, widened purpose / run / case
//! keys and reasons. The down migration cuts only WF-10's own OR terms.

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
         VALUES ($1, $2, 'wf10_in_transit') RETURNING id",
    )
    .bind(f.ws)
    .bind(f.conn)
    .fetch_one(pool)
    .await
    .unwrap();
    let gr: Uuid = sqlx::query_scalar(
        "INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash)
         VALUES ($1, 'wf10_in_transit', '{}', repeat('a', 64)) RETURNING id",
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

async fn rule(
    pool: &PgPool,
    w: &W,
    (a, b): (Uuid, Uuid),
    link: &str,
    template: Option<&str>,
    days: i16,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO in_transit_rules (workspace_id, entity_id, counterparty_entity_id, link_rule,
             template, window_days)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(w.ws)
    .bind(a)
    .bind(b)
    .bind(link)
    .bind(template)
    .bind(days)
    .fetch_one(pool)
    .await
}

async fn ship(pool: &PgPool, w: &W, ext: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'delivery_move', $4, now(), '{}') RETURNING id",
    )
    .bind(w.ws)
    .bind(w.conn)
    .bind(w.rr)
    .bind(ext)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn line(
    pool: &PgPool,
    w: &W,
    rule: Uuid,
    ship: Uuid,
    receipts: Vec<Uuid>,
    state: &str,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(
        "INSERT INTO in_transit_lines (workspace_id, group_run_id, rule_id, ship_record_id,
             receipt_record_ids, shipped_on, shipped_qty, received_qty, open_qty, days_in_transit, state)
         VALUES ($1, $2, $3, $4, $5, '2026-11-20', 10, 0, 10, 3, $6)",
    )
    .bind(w.ws)
    .bind(w.gr)
    .bind(rule)
    .bind(ship)
    .bind(receipts)
    .bind(state)
    .execute(pool)
    .await
}

#[sqlx::test]
async fn wf10_purpose_run_and_case_keys_accepted(pool: PgPool) {
    let w = w(&pool, "wf10a").await;
    for reason in ["in_transit_late", "in_transit_over_received"] {
        let case = sqlx::query(
            "INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
                 reason, read_run_id, evidence)
             VALUES ($1, 'wf10_in_transit', $2, $3, 'transit:x:21', $4, $5, '{}')",
        )
        .bind(w.ws)
        .bind(w.gr)
        .bind(w.b)
        .bind(reason)
        .bind(w.rr)
        .execute(&pool)
        .await;
        assert_eq!(code(case), "ok", "{reason}");
    }
    let other = sqlx::query(
        "INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
             reason, read_run_id, evidence)
         VALUES ($1, 'wf10_in_transit', $2, $3, 'transit:x:22', 'duplicate_bill_x', $4, '{}')",
    )
    .bind(w.ws)
    .bind(w.gr)
    .bind(w.b)
    .bind(w.rr)
    .execute(&pool)
    .await;
    assert_eq!(code(other), CHECK);
}

#[sqlx::test]
async fn wf10_rule_checks(pool: PgPool) {
    let w = w(&pool, "wf10b").await;
    let pair = (w.a, w.b);
    assert_eq!(
        code(rule(&pool, &w, pair, "ref_template", Some("IC {shipment}"), 7).await),
        "ok"
    );
    // one rule per direction; the other direction is its own rule
    assert_eq!(
        code(rule(&pool, &w, pair, "erpnext_reference", None, 7).await),
        UNIQUE
    );
    assert_eq!(
        code(rule(&pool, &w, (w.b, w.a), "erpnext_reference", None, 7).await),
        "ok"
    );
    let w2 = self::w(&pool, "wf10c").await;
    let p2 = (w2.a, w2.b);
    // template iff ref_template, and it names {shipment}; window 1..365; distinct entities
    for (link, tpl, days) in [
        ("ref_template", None, 7),
        ("erpnext_reference", Some("{shipment}"), 7),
        ("ref_template", Some("no placeholder"), 7),
        ("sayla_link", None, 0),
        ("sayla_link", None, 366),
        ("guess", None, 7),
    ] {
        assert_eq!(
            code(rule(&pool, &w2, p2, link, tpl, days).await),
            CHECK,
            "{link} {tpl:?} {days}"
        );
    }
    assert_eq!(
        code(rule(&pool, &w2, (w2.a, w2.a), "sayla_link", None, 7).await),
        CHECK
    );
    let d: i16 = sqlx::query_scalar(
        "INSERT INTO in_transit_rules (workspace_id, entity_id, counterparty_entity_id, link_rule)
         VALUES ($1, $2, $3, 'sayla_link') RETURNING window_days",
    )
    .bind(w2.ws)
    .bind(w2.a)
    .bind(w2.b)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(d, 7, "D-W07 default");
}

#[sqlx::test]
async fn wf10_line_checks(pool: PgPool) {
    let w = w(&pool, "wf10d").await;
    let r = rule(&pool, &w, (w.a, w.b), "sayla_link", None, 7)
        .await
        .unwrap();
    let s1 = ship(&pool, &w, "1").await;
    let s2 = ship(&pool, &w, "2").await;
    let s3 = ship(&pool, &w, "3").await;
    assert_eq!(code(line(&pool, &w, r, s1, vec![], "open").await), "ok");
    assert_eq!(code(line(&pool, &w, r, s1, vec![], "open").await), UNIQUE);
    // ambiguous needs two or more receipts
    assert_eq!(
        code(line(&pool, &w, r, s2, vec![s3], "ambiguous").await),
        CHECK
    );
    assert_eq!(
        code(line(&pool, &w, r, s2, vec![s1, s3], "ambiguous").await),
        "ok"
    );
    assert_eq!(code(line(&pool, &w, r, s3, vec![], "lost").await), CHECK);
    let upd = sqlx::query("UPDATE in_transit_lines SET state = 'received' WHERE workspace_id = $1")
        .bind(w.ws)
        .execute(&pool)
        .await;
    assert_ne!(code(upd), "ok", "lines are never updated");
}

#[sqlx::test]
async fn wf10_other_workspace_refused(pool: PgPool) {
    let w = w(&pool, "wf10e").await;
    let other = self::w(&pool, "wf10z").await;
    // another workspace's entity cannot sit in this workspace's rule
    assert_eq!(
        code(rule(&pool, &w, (w.a, other.b), "sayla_link", None, 7).await),
        FK
    );
    let r = rule(&pool, &w, (w.a, w.b), "sayla_link", None, 7)
        .await
        .unwrap();
    // nor its shipment record in this workspace's line
    let s = ship(&pool, &other, "9").await;
    assert_eq!(code(line(&pool, &w, r, s, vec![], "open").await), FK);
}
