//! WF-08 engine tests (PLAN-WF08-DISPATCH §7) against the doc-copied fake Odoo.

use std::str::FromStr;

use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    check,
    fake_odoo::{self, Db, Move, Picking, Shared},
    repo,
};
use crate::{error::AppError, integrations::providers::odoo, workflows::wf05_report::LIMITS};

pub(super) fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

pub(super) struct T {
    pub pool: PgPool,
    pub ws: Uuid,
    pub user: Uuid,
    pub approver: Uuid,
    pub pair: repo::Pair,
    pub od: Shared,
    pub oc: odoo::Client,
}

pub(super) async fn t(pool: PgPool, db: Db) -> T {
    let (ws, user, approver, pair_id): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('req@x.io', 'R', 'X', 'h') RETURNING id),
              a AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('apr@x.io', 'A', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'w8', id FROM a RETURNING id),
              m AS (INSERT INTO workspace_members (workspace_id, user_id)
                    SELECT w.id, x.id FROM w, (SELECT id FROM u UNION ALL SELECT id FROM a) x),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'odoo', 'o', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              p AS (INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
                        target_connection_id, config, created_by, status)
                    SELECT s.workspace_id, 'wf08_dispatch', s.id, s.id, '{}', u.id, 'active'
                    FROM s, u RETURNING workspace_id, id)
         SELECT p.workspace_id, u.id, a.id, p.id FROM p, u, a",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let pair = repo::pair(&pool, ws, pair_id).await.unwrap().unwrap();
    let (oc, od) = fake_odoo::start(db).await;
    T {
        pool,
        ws,
        user,
        approver,
        pair,
        od,
        oc,
    }
}

impl T {
    pub async fn check(&self, order: &str) -> Result<Uuid, AppError> {
        check(
            &self.pool,
            self.ws,
            &self.pair,
            super::Erp::Odoo(&self.oc),
            order,
            self.user,
            &LIMITS,
        )
        .await
    }

    pub async fn plan(&self, id: Uuid) -> (repo::Plan, Vec<repo::Line>) {
        (
            repo::get(&self.pool, self.ws, id).await.unwrap().unwrap(),
            repo::lines(&self.pool, self.ws, id).await.unwrap(),
        )
    }
}

fn reason_code(e: AppError) -> &'static str {
    match e {
        AppError::Reason { code, .. } => code,
        other => panic!("expected a reason, got {other:?}"),
    }
}

#[sqlx::test]
async fn wf08_options_split_80_56_24(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let id = t.check("S00042").await.unwrap();
    let (p, lines) = t.plan(id).await;
    assert_eq!(p.status, "proposed");
    assert_eq!(p.order_name, "S00042");
    assert_eq!(p.picking_name.as_deref(), Some("WH/OUT/00012"));
    assert!(p.blocked_reasons.is_empty());
    assert_eq!(p.options, ["split", "wait"]);
    assert_eq!(
        (p.open_qty, p.ship_now_qty, p.backorder_qty),
        (d("80"), d("56"), d("24"))
    );
    assert_eq!(
        p.expected_at.unwrap().to_rfc3339(),
        "2026-12-03T08:00:00+00:00",
        "24 due Thursday comes from forecast_expected_date"
    );
    assert_eq!(
        p.promised_at.unwrap().to_rfc3339(),
        "2026-12-01T09:00:00+00:00"
    );
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    assert_eq!((l.reserved_qty, l.free_now_qty), (d("0"), d("56")));
    assert_eq!(l.product_label, "Product 9");
    // Reads only.
    let calls = t.od.lock().unwrap().calls.clone();
    assert!(
        calls
            .iter()
            .all(|c| c.ends_with("/search_read") || c.ends_with("/read")),
        "{calls:?}"
    );
}

#[sqlx::test]
async fn wf08_options_ship_all_when_enough(pool: PgPool) {
    let mut db = Db::deck();
    db.free.insert(9, d("100"));
    let t = t(pool, db).await;
    let (p, lines) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(p.options, ["ship_all"]);
    assert_eq!(
        (lines[0].ship_now_qty, lines[0].backorder_qty),
        (d("80"), d("0"))
    );
    assert_eq!(lines[0].expected_at, None);
}

#[sqlx::test]
async fn wf08_reserved_counts_toward_ship_now(pool: PgPool) {
    let mut db = Db::deck();
    db.moves.get_mut(&100).unwrap().reserved = d("50");
    db.free.insert(9, d("6"));
    let t = t(pool, db).await;
    let (p, lines) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(p.options, ["split", "wait"]);
    let l = &lines[0];
    assert_eq!(
        (
            l.reserved_qty,
            l.free_now_qty,
            l.ship_now_qty,
            l.backorder_qty
        ),
        (d("50"), d("6"), d("56"), d("24"))
    );
}

#[sqlx::test]
async fn wf08_options_wait_only_when_none_free(pool: PgPool) {
    let mut db = Db::deck();
    db.free.insert(9, d("0"));
    let t = t(pool, db).await;
    let (p, _) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(p.options, ["wait"]);
    assert_eq!(p.ship_now_qty, d("0"));
}

#[sqlx::test]
async fn wf08_two_lines_same_product_share_free_stock(pool: PgPool) {
    let mut db = Db::deck();
    db.moves.insert(
        101,
        Move {
            picking: 12,
            product: 9,
            demand: d("30"),
            reserved: d("0"),
            picked: false,
            expected: Some("2026-12-04 08:00:00"),
        },
    );
    db.free.insert(9, d("90.5"));
    let t = t(pool, db).await;
    let (p, lines) = t.plan(t.check("S00042").await.unwrap()).await;
    // move 100 takes 80, move 101 gets the 10.5 left: free stock is never counted twice.
    let got: Vec<_> = lines
        .iter()
        .map(|l| (l.ship_now_qty, l.backorder_qty))
        .collect();
    assert_eq!(got, [(d("80"), d("0")), (d("10.5"), d("19.5"))]);
    assert_eq!(p.ship_now_qty, d("90.5"));
    assert_eq!(p.options, ["split", "wait"]);
}

#[sqlx::test]
async fn wf08_blocked_multi_step_route(pool: PgPool) {
    let mut db = Db::deck();
    db.pickings.insert(
        11,
        Picking {
            name: "WH/PICK/00011".into(),
            state: "assigned",
            code: "internal",
            backorder_id: None,
        },
    );
    let t = t(pool, db).await;
    let (p, _) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(p.blocked_reasons, ["multi_step_route"]);
    assert!(p.options.is_empty());
}

#[sqlx::test]
async fn wf08_blocked_picked_lines(pool: PgPool) {
    let mut db = Db::deck();
    db.moves.get_mut(&100).unwrap().picked = true;
    let t = t(pool, db).await;
    let (p, _) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(p.blocked_reasons, ["picked_lines"]);
}

#[sqlx::test]
async fn wf08_blocked_order_not_confirmed(pool: PgPool) {
    let mut db = Db::deck();
    db.order_state = "draft";
    db.pickings.clear();
    db.moves.clear();
    let t = t(pool, db).await;
    let (p, lines) = t.plan(t.check("S00042").await.unwrap()).await;
    assert_eq!(
        p.blocked_reasons,
        ["order_not_confirmed", "no_open_delivery"]
    );
    assert!(lines.is_empty());
    assert!(p.options.is_empty());
}

#[sqlx::test]
async fn wf08_order_not_found_readable(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    assert_eq!(
        reason_code(t.check("S99999").await.unwrap_err()),
        "order_not_found"
    );
}

#[sqlx::test]
async fn wf08_odoo_down_readable(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    t.od.lock().unwrap().errors.push_back((
        "sale.order/search_read".into(),
        503,
        serde_json::json!({}),
    ));
    assert_eq!(
        reason_code(t.check("S00042").await.unwrap_err()),
        "erp_unreachable"
    );
}

#[sqlx::test]
async fn wf08_new_check_supersedes_open_plan(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let first = t.check("S00042").await.unwrap();
    let second = t.check("S00042").await.unwrap();
    assert_ne!(first, second);
    assert_eq!(t.plan(first).await.0.status, "superseded");
    assert_eq!(t.plan(second).await.0.status, "proposed");
    // A plan waiting for approval is not replaced.
    sqlx::query(
        "UPDATE dispatch_plans SET status = 'pending_approval', option = 'split' WHERE id = $1",
    )
    .bind(second)
    .execute(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        reason_code(t.check("S00042").await.unwrap_err()),
        "dispatch_in_progress"
    );
}

#[sqlx::test]
async fn wf08_other_workspace_plan_invisible(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let id = t.check("S00042").await.unwrap();
    assert!(
        repo::get(&t.pool, Uuid::now_v7(), id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo::lines(&t.pool, Uuid::now_v7(), id)
            .await
            .unwrap()
            .is_empty()
    );
    let _ = (t.approver,);
}

// ---- execute / reconcile (D5) ----

use super::execute::{execute, reconcile};
use crate::workflows::{dispatch, wf01_purchase::execute::Job};

impl T {
    /// Check S00042, submit `option` as the requester, approve as the approver (decide's
    /// transaction shape: request approved, execution queued, dispatch arm). Returns
    /// (plan, execution).
    pub async fn approved(&self, option: &str) -> (Uuid, Uuid) {
        let plan = self.check("S00042").await.unwrap();
        let mut tx = self.pool.begin().await.unwrap();
        super::submit(&mut tx, self.ws, plan, option, self.user)
            .await
            .unwrap();
        let exec: Uuid = sqlx::query_scalar(
            "WITH r AS (UPDATE approval_requests SET status = 'approved', decided_by = $2,
                            decided_at = now()
                        WHERE workspace_id = $1 AND id = (SELECT approval_request_id FROM dispatch_plans
                                                          WHERE id = $3) RETURNING id)
             INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key,
                 correlation_id, status)
             SELECT $1, r.id, 'wf08_dispatch', 'vz-' || replace(gen_random_uuid()::text, '-', ''),
                 'queued' FROM r RETURNING id",
        )
        .bind(self.ws)
        .bind(self.approver)
        .bind(plan)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        dispatch::enqueue_execution(&mut tx, self.ws, "wf08_dispatch", exec)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        (plan, exec)
    }

    fn job(&self, exec: Uuid) -> Job {
        Job {
            ws: self.ws,
            execution_id: exec,
            token: Uuid::now_v7(),
            attempt: 1,
            max_attempts: 5,
        }
    }

    pub async fn run(&self, exec: Uuid) {
        execute(&self.pool, &self.job(exec), Ok(&self.oc), &LIMITS)
            .await
            .unwrap();
    }

    pub async fn exec_row(&self, exec: Uuid) -> (String, Option<String>, Option<String>) {
        sqlx::query_as("SELECT status, reason, error_detail FROM workflow_executions WHERE id = $1")
            .bind(exec)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    pub fn writes(&self) -> Vec<String> {
        self.od
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| !c.ends_with("/search_read") && !c.ends_with("/read"))
            .cloned()
            .collect()
    }

    async fn expectation(&self, exec: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM exchange_expectations WHERE execution_id = $1")
            .bind(exec)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn wf08_approved_split_calls_assign_split_note_once(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    assert_eq!(t.plan(plan).await.0.status, "executing");
    assert!(t.writes().is_empty(), "nothing written before the job runs");
    t.run(exec).await;
    assert_eq!(
        t.writes(),
        [
            "stock.picking/action_assign",
            "stock.picking/action_split_transfer",
            "sale.order/message_post"
        ]
    );
    assert_eq!(t.exec_row(exec).await.0, "succeeded");
    let (p, _) = t.plan(plan).await;
    assert_eq!(p.status, "done");
    let r = p.result.unwrap();
    assert_eq!(r["pick_list_name"], "WH/OUT/00012");
    assert_eq!(r["backorder_name"], "WH/OUT/00013");
    assert_eq!(r["note_posted"], true);
    {
        let db = t.od.lock().unwrap();
        assert_eq!(
            (db.moves[&100].demand, db.moves[&100].reserved),
            (d("56"), d("56"))
        );
        let bo = db.moves.values().find(|m| m.picking == 13).unwrap();
        assert_eq!((bo.demand, bo.reserved), (d("24"), d("0")));
        let note = &db.messages[0].1;
        assert!(
            note.contains("56 Units reserved on pick list WH/OUT/00012"),
            "{note}"
        );
        assert!(
            note.contains("Backorder WH/OUT/00013 holds 24 Units, expected 2026-12-03"),
            "{note}"
        );
        assert!(note.contains("Sayla"), "{note}");
    }
    assert_eq!(t.expectation(exec).await, "met");
    // Every step has its own intent row with a final outcome.
    let steps: Vec<(String, String)> = sqlx::query_as(
        "SELECT step, outcome FROM dispatch_write_steps WHERE execution_id = $1 ORDER BY write_intent_at",
    )
    .bind(exec)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        steps,
        [
            ("reserve".into(), "done".into()),
            ("split".into(), "done".into()),
            ("note".into(), "done".into())
        ]
    );
}

#[sqlx::test]
async fn wf08_ship_all_skips_split(pool: PgPool) {
    let mut db = Db::deck();
    db.free.insert(9, d("100"));
    let t = t(pool, db).await;
    let (plan, exec) = t.approved("ship_all").await;
    t.run(exec).await;
    assert_eq!(
        t.writes(),
        ["stock.picking/action_assign", "sale.order/message_post"]
    );
    assert_eq!(t.plan(plan).await.0.status, "done");
    assert!(
        t.od.lock().unwrap().messages[0]
            .1
            .contains("80 Units reserved")
    );
}

#[sqlx::test]
async fn wf08_reserve_not_needed_when_reserved(pool: PgPool) {
    let mut db = Db::deck();
    db.moves.get_mut(&100).unwrap().reserved = d("80");
    let t = t(pool, db).await;
    let (_, exec) = t.approved("ship_all").await;
    t.run(exec).await;
    assert_eq!(t.writes(), ["sale.order/message_post"]);
    let outcome: String = sqlx::query_scalar(
        "SELECT outcome FROM dispatch_write_steps WHERE execution_id = $1 AND step = 'reserve'",
    )
    .bind(exec)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(outcome, "not_needed");
}

#[sqlx::test]
async fn wf08_concurrent_execute_one_call_each(pool: PgPool) {
    let t = std::sync::Arc::new(t(pool, Db::deck()).await);
    let (plan, exec) = t.approved("split").await;
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let t = t.clone();
        set.spawn(async move { t.run(exec).await });
    }
    while set.join_next().await.is_some() {}
    // Test tokens hold no job lease, so each runner may take over mid-write; the taker hands the
    // execution to wf08_reconcile (W1) and the owner's finish is fenced out. The rail runs that job.
    let reconciles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'wf08_reconcile' AND payload->>'execution_id' = $1::text",
    )
    .bind(exec)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    if reconciles > 0 {
        reconcile(&t.pool, &t.job(exec), Ok(&t.oc), &LIMITS)
            .await
            .unwrap();
    }
    assert_eq!(t.writes().len(), 3, "{:?}", t.writes());
    assert_eq!(t.plan(plan).await.0.status, "done");
}

#[sqlx::test]
async fn wf08_precheck_change_cancels_and_supersedes(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    t.od.lock().unwrap().free.insert(9, d("40"));
    t.run(exec).await;
    assert!(t.writes().is_empty());
    assert_eq!(t.exec_row(exec).await.0, "cancelled");
    assert_eq!(t.plan(plan).await.0.status, "superseded");
    let req: String = sqlx::query_scalar(
        "SELECT r.status FROM approval_requests r JOIN dispatch_plans d ON d.approval_request_id = r.id
         WHERE d.id = $1",
    )
    .bind(plan)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(req, "invalidated");
    // A fresh check is allowed now.
    t.check("S00042").await.unwrap();
}

#[sqlx::test]
async fn wf08_reservation_differs_blocks_before_split(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    t.od.lock().unwrap().assign_limit = Some(d("50"));
    t.run(exec).await;
    assert_eq!(t.writes(), ["stock.picking/action_assign"]);
    let (status, reason, detail) = t.exec_row(exec).await;
    assert_eq!(
        (status.as_str(), reason.as_deref()),
        ("blocked", Some("reservation_differs"))
    );
    assert!(
        detail
            .unwrap()
            .starts_with("Odoo reserved a different quantity")
    );
    assert_eq!(t.plan(plan).await.0.status, "failed");
}

#[sqlx::test]
async fn wf08_split_user_error_fails_readable(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    t.od.lock().unwrap().errors.push_back((
        "stock.picking/action_split_transfer".into(),
        422,
        serde_json::json!({"name": "odoo.exceptions.UserError", "message": "WH/OUT/00012: Nothing to split."}),
    ));
    t.run(exec).await;
    let (status, reason, detail) = t.exec_row(exec).await;
    assert_eq!(
        (status.as_str(), reason.as_deref()),
        ("blocked", Some("validation_rejected"))
    );
    assert!(detail.unwrap().contains("Nothing to split"));
    assert_eq!(t.plan(plan).await.0.status, "failed");
    assert_eq!(t.expectation(exec).await, "failed");
    assert!(!t.writes().iter().any(|w| w.ends_with("message_post")));
}

#[sqlx::test]
async fn wf08_access_error_blocks_permission(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (_, exec) = t.approved("split").await;
    t.od.lock().unwrap().errors.push_back((
        "stock.picking/action_assign".into(),
        403,
        serde_json::json!({"name": "odoo.exceptions.AccessError", "message": "You are not allowed."}),
    ));
    t.run(exec).await;
    let (status, reason, _) = t.exec_row(exec).await;
    assert_eq!(
        (status.as_str(), reason.as_deref()),
        ("blocked", Some("permission_denied"))
    );
}

#[sqlx::test]
async fn wf08_timeout_after_split_reconciles_no_resend(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    t.od.lock().unwrap().late = Some("stock.picking/action_split_transfer".into());
    t.run(exec).await;
    assert_eq!(t.exec_row(exec).await.0, "awaiting_reconciliation");
    // A second execute never sends again (W1).
    t.run(exec).await;
    assert_eq!(
        t.writes(),
        [
            "stock.picking/action_assign",
            "stock.picking/action_split_transfer"
        ]
    );
    reconcile(&t.pool, &t.job(exec), Ok(&t.oc), &LIMITS)
        .await
        .unwrap();
    assert_eq!(
        t.writes(),
        [
            "stock.picking/action_assign",
            "stock.picking/action_split_transfer",
            "sale.order/message_post"
        ]
    );
    assert_eq!(t.exec_row(exec).await.0, "succeeded");
    let (p, _) = t.plan(plan).await;
    assert_eq!(p.result.unwrap()["backorder_name"], "WH/OUT/00013");
}

#[sqlx::test]
async fn wf08_reconcile_finds_note_no_second_post(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (plan, exec) = t.approved("split").await;
    t.od.lock().unwrap().late = Some("sale.order/message_post".into());
    t.run(exec).await;
    assert_eq!(t.exec_row(exec).await.0, "awaiting_reconciliation");
    reconcile(&t.pool, &t.job(exec), Ok(&t.oc), &LIMITS)
        .await
        .unwrap();
    assert_eq!(t.od.lock().unwrap().messages.len(), 1);
    assert_eq!(t.plan(plan).await.0.status, "done");
}

#[sqlx::test]
async fn wf08_reconcile_miss_checks_again(pool: PgPool) {
    let t = t(pool, Db::deck()).await;
    let (_, exec) = t.approved("split").await;
    t.od.lock().unwrap().late = Some("stock.picking/action_split_transfer".into());
    t.run(exec).await;
    // The split did land in the fake; pretend Odoo shows no backorder yet.
    t.od.lock().unwrap().pickings.retain(|id, _| *id != 13);
    assert!(
        reconcile(&t.pool, &t.job(exec), Ok(&t.oc), &LIMITS)
            .await
            .is_err(),
        "retry later"
    );
    assert_eq!(t.exec_row(exec).await.0, "awaiting_reconciliation");
    assert_eq!(t.writes().len(), 2, "never re-sends");
}

/// WF-17 (contracts §16.11 DispatchPlan `credit`): the order's customer is a confirmed group
/// customer with a limit, so the check starts an exposure run; the line shows over the limit and
/// never blocks or changes the plan.
#[sqlx::test]
async fn wf17_over_limit_flags_dispatch_check(pool: PgPool) {
    use crate::workflows::{
        wf11_customer_view::{repo::pending, sources::Source},
        wf17_credit_exposure::{credit_line, finish, read_source},
    };
    let t = t(pool, Db::deck()).await;
    let conn = t.pair.source_connection_id;
    // no group customer yet: no credit line
    let plain = t.check("S00042").await.unwrap();
    let mut c = t.pool.acquire().await.unwrap();
    assert!(credit_line(&mut c, t.ws, plain).await.unwrap().is_none());
    let (entity, party): (Uuid, Uuid) = sqlx::query_as(
        "WITH e AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    VALUES ($1, $2, '1', 'Retail', 'KES', $3) RETURNING id),
              p AS (INSERT INTO group_parties (workspace_id, kind, label)
                    VALUES ($1, 'customer', 'Duka Bora') RETURNING id),
              l AS (INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id,
                        match_basis, status, decided_by, decided_at)
                    SELECT $1, p.id, 'customer', e.id, '7', 'manual', 'confirmed', $3, now() FROM e, p)
         SELECT e.id, p.id FROM e, p",
    )
    .bind(t.ws)
    .bind(conn)
    .bind(t.user)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    let line = credit_line(&mut c, t.ws, plain).await.unwrap().unwrap();
    assert_eq!((line.state.as_str(), line.group_run_id), ("no_limit", None));
    sqlx::query(
        "INSERT INTO group_credit_limits (workspace_id, party_id, currency_ref, limit_minor, currency_decimals)
         VALUES ($1, $2, 'KES', 100000, 2)",
    )
    .bind(t.ws)
    .bind(party)
    .execute(&t.pool)
    .await
    .unwrap();
    let id = t.check("S00042").await.unwrap();
    let (p, _) = t.plan(id).await;
    assert_eq!(p.status, "proposed");
    assert_eq!(
        p.options,
        ["split", "wait"],
        "credit never changes the options"
    );
    assert!(p.blocked_reasons.is_empty());
    let line = credit_line(&mut c, t.ws, id).await.unwrap().unwrap();
    assert_eq!(line.state, "unknown", "still reading");
    let run = line.group_run_id.unwrap();
    let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf17_run'")
        .fetch_one(&t.pool)
        .await
        .unwrap();
    assert_eq!(queued, 1);
    for s in pending(&t.pool, t.ws, run, party).await.unwrap() {
        assert_eq!(s.entity_id, entity);
        read_source(&t.pool, t.ws, run, &s, Ok(&Source::Fake("odoo".into())))
            .await
            .unwrap();
    }
    finish(&t.pool, t.ws, run, party).await.unwrap();
    let line = credit_line(&mut c, t.ws, id).await.unwrap().unwrap();
    // 1000.00 + 1160.50 KES open > 1000.00 KES limit
    assert_eq!(line.state, "over");
    assert_eq!(line.per_currency[0].exposure, "2160.50");
}
