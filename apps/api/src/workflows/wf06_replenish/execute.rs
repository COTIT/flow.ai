//! `wf06_execute` / `wf06_reconcile` (PLAN-WF02-07 §7.4, contracts §11.10): the WF-01 execution
//! contract reused as is. Claim or take over, W1 gate, pre-checks against a fresh Odoo read,
//! write intent (attempt row + X4 expectation) committed before the one `action_replenish`,
//! fenced outcome, read-back verify (a new or grown draft RFQ line for the product). Reconcile
//! only reads; a miss is never proof of absence, so a second call needs a human grant.

use serde_json::{Value, json};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{WORKFLOW_KEY, odoo_client, read};
use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::odoo,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF06_EXECUTE, WF06_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        recovery::{category, expectations},
        wf01_purchase::execute::Job,
        wf05_report::{
            LIMITS,
            read::{ReadError, Tally},
        },
    },
};

const OWNER_LOST: &str =
    "A run stopped while asking Odoo to reorder. Sayla is checking whether Odoo created it.";
const AMBIGUOUS: &str =
    "Odoo did not answer in time. Sayla is checking whether the request for quotation was created.";
const NOT_SEEN: &str = "Odoo answered, but no new request for quotation line was found yet. Sayla is checking again before anything else happens.";
const REFUSED: &str = "Odoo refused to reorder this rule, for example because the product has no vendor price or buy route. Check the product in Odoo, then scan again.";
const CHANGED_AFTER_SEND: &str = "The reorder rule changed after Sayla asked Odoo to reorder. Sayla is checking Odoo before anything else happens.";

/// `wf06_execute` job: dedupe on the execution id (contracts §11.5).
pub fn job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF06_EXECUTE)
    }
}

/// `wf06_reconcile` job.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf06_reconcile:{execution_id}")),
        max_attempts: 10,
        ..NewJob::new(WF06_RECONCILE)
    }
}

/// Execution + its approved request, proposal, pair and newest attempt.
pub struct Loaded {
    pub id: Uuid,
    pub status: String,
    pub phase: String,
    pub correlation_id: String,
    pub remote_attempts: i16,
    pub decided_by: Option<Uuid>,
    pub required_permission: Option<String>,
    pub proposal_id: Uuid,
    pub orderpoint_ref: String,
    pub product_ref: String,
    pub qty: String,
    pub pair_status: String,
    pub conn: Uuid,
    pub latest_no: Option<i16>,
    pub latest_outcome: Option<String>,
}

impl Loaded {
    pub(super) fn at(&self) -> EventRef {
        EventRef {
            execution_id: Some(self.id),
            ..EventRef::default()
        }
    }

    fn op_id(&self) -> Option<i64> {
        self.orderpoint_ref.rsplit(':').next()?.parse().ok()
    }

    fn product_id(&self) -> Option<i64> {
        self.product_ref.rsplit(':').next()?.parse().ok()
    }
}

/// Load execution `id` of `ws` with its proposal; None when gone or not WF-06.
pub async fn load(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Loaded>, AppError> {
    Ok(sqlx::query_as!(
        Loaded,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.remote_attempts,
                  r.decided_by, r.required_permission,
                  p.id AS proposal_id, p.orderpoint_ref, p.product_ref, p.qty::text AS "qty!",
                  pr.status AS pair_status, pr.source_connection_id AS conn,
                  a.attempt_no AS "latest_no?", a.outcome AS "latest_outcome?"
           FROM workflow_executions e
           JOIN approval_requests r ON r.workspace_id = e.workspace_id AND r.id = e.approval_request_id
           JOIN replenish_proposals p ON p.workspace_id = r.workspace_id AND p.approval_request_id = r.id
           JOIN integration_pairs pr ON pr.workspace_id = r.workspace_id AND pr.id = r.pair_id
           LEFT JOIN LATERAL (SELECT x.attempt_no, x.outcome FROM workflow_execution_attempts x
                              WHERE x.workspace_id = e.workspace_id AND x.execution_id = e.id
                              ORDER BY x.attempt_no DESC LIMIT 1) a ON true
           WHERE e.workspace_id = $1 AND e.id = $2 AND e.workflow_key = 'wf06_replenish'"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

pub(super) fn detail(text: &str) -> String {
    text.chars().take(1000).collect()
}

/// Job entry.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if super::is_office(&ctx.db, j.ws, e.conn).await? {
        return super::office::execute(&ctx.db, &j).await;
    }
    if let Some(c) = super::zoho::client(ctx, j.ws, e.conn).await? {
        let c = c.as_ref().map(|(c, _)| c).map_err(Clone::clone);
        return super::zoho::execute(&ctx.db, &j, c).await;
    }
    let c = odoo_client(ctx, j.ws, e.conn).await?;
    execute(&ctx.db, &j, c.as_ref().map_err(Clone::clone)).await
}

/// Reconcile job entry.
pub async fn run_reconcile(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if let Some(c) = super::zoho::client(ctx, j.ws, e.conn).await? {
        let c = c.as_ref().map(|(c, _)| c).map_err(Clone::clone);
        return super::zoho::reconcile(&ctx.db, &j, c).await;
    }
    let c = odoo_client(ctx, j.ws, e.conn).await?;
    reconcile(&ctx.db, &j, c.as_ref().map_err(Clone::clone)).await
}

/// Claim a queued row, or take over a running one whose owner lease is dead (P-2).
pub(super) async fn own(db: &PgPool, j: &Job) -> Result<bool, AppError> {
    let mut tx = db.begin().await?;
    let how = if executions::claim(&mut *tx, j.ws, j.execution_id, j.token).await? {
        "claim"
    } else if executions::takeover(&mut *tx, j.ws, j.execution_id, j.token).await? {
        "takeover"
    } else {
        return Ok(false);
    };
    let at = EventRef {
        execution_id: Some(j.execution_id),
        ..EventRef::default()
    };
    let payload = json!({"job_attempt": j.attempt});
    events::record(&mut *tx, j.ws, at, how, payload, Actor::System).await?;
    tx.commit().await?;
    Ok(true)
}

/// One execute run. Testable with the fake Odoo.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&odoo::Client, ProviderError>,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    // W1: a call may be in flight or done; never call again, reconcile.
    if e.phase != "prechecking" || (e.latest_no.is_some() && e.latest_outcome.is_none()) {
        return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
    }
    if e.pair_status != "active" {
        return block(db, j, &e, "pair_paused", None, None).await;
    }
    let row = connections::load(db, j.ws, e.conn).await?;
    if let Some(reason) = conn_reason(&row.status) {
        return block(db, j, &e, reason, None, None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => {
            let class = Some(category::code(err.class));
            return block(db, j, &e, "connection_inactive", class, Some(err.detail)).await;
        }
    };
    if !approver_holds(db, j.ws, &e).await? {
        return block(db, j, &e, "approver_revoked", None, None).await;
    }
    let (Some(op), Some(product)) = (e.op_id(), e.product_id()) else {
        return Err(AppError::Internal("wf06 proposal refs unreadable".into()));
    };
    let before = match read_now(db, j.ws, e.conn, c, op, product).await? {
        Ok(run) => run,
        Err(err) => return provider_fail(db, j, &e, err).await,
    };
    if let Some(changed) = changed(db, j.ws, before, &e).await? {
        // I2: once a call may have left, never cancel; reconcile decides.
        if e.remote_attempts > 0 {
            return awaiting(db, j, &e, "conflict", CHANGED_AFTER_SEND, None).await;
        }
        return cancel(db, j, &e, changed).await;
    }
    let attempt = {
        let mut tx = db.begin().await?;
        let grant = if e.remote_attempts > 0 {
            executions::grant_for(&mut *tx, j.ws, e.id, e.remote_attempts + 1).await?
        } else {
            None
        };
        let Some(n) = executions::begin_attempt(&mut tx, j.ws, e.id, j.token, grant).await? else {
            drop(tx);
            return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
        };
        let watch = expectations::New {
            workflow_key: WORKFLOW_KEY,
            correlation_id: &e.correlation_id,
            execution_id: Some(e.id),
            source_ref: &e.orderpoint_ref,
            target_kind: "stock.warehouse.orderpoint",
            target_external_id: &op.to_string(),
        };
        expectations::register(&mut tx, j.ws, &watch).await?;
        let at = EventRef {
            attempt_no: Some(n),
            ..e.at()
        };
        // `before_run`: the RFQ lines verify and reconcile compare against.
        let p = json!({"attempt_no": n, "before_run": before});
        events::record(&mut *tx, j.ws, at, "write_intent", p, Actor::System).await?;
        tx.commit().await?;
        n
    };
    {
        let mut tx = db.begin().await?;
        let sent = Patch {
            phase: Some("write_sent".into()),
            ..Patch::default()
        };
        let running = &[Status::Running];
        if !executions::transition(
            &mut *tx,
            j.ws,
            e.id,
            j.token,
            running,
            Status::Running,
            sent,
        )
        .await?
        {
            return Ok(Step::Done); // lost ownership before sending: no call
        }
        let now = Some(chrono::Utc::now());
        executions::record_attempt_result(&mut *tx, j.ws, e.id, attempt, now, None, None).await?;
        let at = EventRef {
            attempt_no: Some(attempt),
            ..e.at()
        };
        let p = json!({"attempt_no": attempt, "method": "action_replenish", "record": "stock.warehouse.orderpoint"});
        events::record(&mut *tx, j.ws, at, "api_request", p, Actor::System).await?;
        tx.commit().await?;
    }
    let reply = c
        .call(
            "stock.warehouse.orderpoint",
            "action_replenish",
            json!({"ids": [op]}),
        )
        .await;
    after_call(db, j, &e, attempt, reply, c, before).await
}

/// Block reason of a connection status, None when it may be used (WF-06, WF-15).
pub(crate) fn conn_reason(status: &str) -> Option<&'static str> {
    match status {
        "active" | "degraded" => None,
        "unauthorized" => Some("connection_unauthorized"),
        "expired" => Some("connection_expired"),
        _ => Some("connection_inactive"),
    }
}

/// D8 (as WF-01): the approver is still an active member holding the request's permission.
pub(super) async fn approver_holds(db: &PgPool, ws: Uuid, e: &Loaded) -> Result<bool, AppError> {
    let Some(user) = e.decided_by else {
        return Ok(false);
    };
    approver_holds_as(db, ws, user, e.required_permission.as_deref()).await
}

/// D8: `user` is still an active member holding `perm` (WF-06, WF-15).
pub(crate) async fn approver_holds_as(
    db: &PgPool,
    ws: Uuid,
    user: Uuid,
    perm: Option<&str>,
) -> Result<bool, AppError> {
    let Some(perm) = perm else {
        return Ok(false);
    };
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (
             SELECT 1 FROM workspace_members m JOIN workspaces w ON w.id = m.workspace_id
             WHERE m.workspace_id = $1 AND m.user_id = $2 AND m.active AND w.deleted_at IS NULL
               AND (w.created_by_user_id = m.user_id OR EXISTS (
                    SELECT 1 FROM team_members tm
                    JOIN teams t ON t.id = tm.team_id AND t.workspace_id = $1 AND t.deleted_at IS NULL
                    JOIN team_permissions p ON p.team_id = t.id
                    WHERE tm.user_id = m.user_id
                      AND (p.permission IN ('workspace_admin', $3)
                           OR ($3 = 'integration.approve' AND p.permission = 'integration.approve_high'))))
           ) AS "x!""#,
        ws,
        user,
        perm,
    )
    .fetch_one(db)
    .await?)
}

/// Read the orderpoint (any trigger) and the product's open RFQ lines into a new run.
async fn read_now(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    c: &odoo::Client,
    op: i64,
    product: i64,
) -> Result<Result<Uuid, ProviderError>, AppError> {
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let mut t = Tally::default();
    let read = async {
        let mut recs = read::odoo_orderpoints(c, &[op], &LIMITS, &mut t).await?;
        recs.extend(read::odoo_rfq_lines(c, &[product], &LIMITS, &mut t).await?);
        snapshot::insert_records(db, ws, run, chrono::Utc::now(), &recs).await?;
        Ok::<_, ReadError>(())
    };
    match read.await {
        Ok(()) => {
            snapshot::finish(db, ws, run, t.pages, t.rows, End::Succeeded).await?;
            Ok(Ok(run))
        }
        Err(ReadError::Provider(err)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(err.class)).await?;
            Ok(Err(err))
        }
        Err(ReadError::Db(err)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            Err(err.into())
        }
    }
}

/// Pre-check (Q4) against the fresh read: rule gone, no longer manual, other quantity (SQL
/// compare), or a WF-01-linked RFQ for the product now. None = unchanged.
async fn changed(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    e: &Loaded,
) -> Result<Option<&'static str>, AppError> {
    let r = sqlx::query!(
        r#"SELECT o.state AS "trigger?", (o.qty = $3::text::numeric) AS "same_qty?",
                  EXISTS (SELECT 1 FROM ext_records l JOIN external_links el
                            ON el.workspace_id = $1 AND el.source_connection_id = l.connection_id
                           AND el.source_model = 'purchase.order' AND el.source_id = l.parent_ext_id
                          WHERE l.workspace_id = $1 AND l.read_run_id = $2
                            AND l.kind = 'purchase_order_line') AS "linked!"
           FROM (SELECT 1) one
           LEFT JOIN ext_records o ON o.workspace_id = $1 AND o.read_run_id = $2
                                  AND o.kind = 'orderpoint'"#,
        ws,
        run,
        e.qty,
    )
    .fetch_one(db)
    .await?;
    Ok(match (r.trigger.as_deref(), r.same_qty) {
        (None, _) => Some("source_gone"),
        (Some(t), _) if t != "manual" => Some("source_ineligible"),
        (_, Some(false)) => Some("source_changed"),
        _ if r.linked => Some("rfq_linked_to_netsuite_po"),
        _ => None,
    })
}

/// Pre-write: execution `cancelled`, proposal `superseded` (the next scan proposes fresh).
pub(super) async fn cancel(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    reason: &str,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        ..Patch::default()
    };
    let running = &[Status::Running];
    if !executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        running,
        Status::Cancelled,
        patch,
    )
    .await?
    {
        return Ok(Step::Done);
    }
    set_proposal(&mut *tx, j.ws, e.proposal_id, "superseded", None).await?;
    let p = json!({"reason": reason});
    events::record(&mut *tx, j.ws, e.at(), "precheck_failed", p, Actor::System).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Move the proposal of an execution (`executing` → `done` / `failed` / `superseded`).
pub async fn set_proposal(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
    to: &str,
    rfq: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE replenish_proposals SET status = $3, result_rfq_ref = coalesce($4, result_rfq_ref),
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'executing'",
        ws,
        proposal,
        to,
        rfq,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Fenced `running → blocked(reason)` before any write intent, with a `precheck_failed` event.
pub(super) async fn block(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    reason: &str,
    class: Option<&str>,
    text: Option<String>,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        error_class: class.map(str::to_owned),
        error_detail: text.as_deref().map(detail),
        ..Patch::default()
    };
    let running = &[Status::Running];
    if executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        running,
        Status::Blocked,
        patch,
    )
    .await?
    {
        let p = json!({"reason": reason});
        events::record(&mut *tx, j.ws, e.at(), "precheck_failed", p, Actor::System).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Pre-write read failure: Auth/Permission block and mark the connection; else back off.
pub(super) async fn provider_fail(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    err: ProviderError,
) -> Result<Step, AppError> {
    let class = Some(category::code(err.class));
    match err.class {
        ErrorClass::Auth => {
            connections::mark(db, j.ws, e.conn, "unauthorized", Some("auth_failed")).await?;
            block(db, j, e, "connection_unauthorized", class, Some(err.detail)).await
        }
        ErrorClass::Permission => {
            connections::mark(db, j.ws, e.conn, "degraded", Some("permission_denied")).await?;
            block(db, j, e, "permission_denied", class, Some(err.detail)).await
        }
        _ => {
            let mut tx = db.begin().await?;
            let patch = Patch {
                error_class: class.map(str::to_owned),
                error_detail: Some(detail(&err.detail)),
                ..Patch::default()
            };
            let running = &[Status::Running];
            if !executions::transition(
                &mut *tx,
                j.ws,
                e.id,
                j.token,
                running,
                Status::Queued,
                patch.clone(),
            )
            .await?
            {
                return Ok(Step::Done);
            }
            if j.attempt >= j.max_attempts {
                let failed = Patch {
                    reason: Some("attempts_exhausted".into()),
                    ..patch
                };
                let queued = &[Status::Queued];
                executions::transition(
                    &mut *tx,
                    j.ws,
                    e.id,
                    j.token,
                    queued,
                    Status::Failed,
                    failed,
                )
                .await?;
                set_proposal(&mut *tx, j.ws, e.proposal_id, "failed", None).await?;
                tx.commit().await?;
                return Ok(Step::Done);
            }
            tx.commit().await?;
            Err(AppError::Internal(format!(
                "wf06 execute retry: {}",
                detail(&err.detail)
            )))
        }
    }
}

/// Fenced `running → awaiting_reconciliation` + reconcile job; an open attempt is settled
/// `ambiguous` (§3.4).
pub(super) async fn awaiting(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    class: &str,
    text: &str,
    attempt: Option<(i16, &str, Value)>,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        error_class: Some(class.into()),
        error_detail: Some(detail(text)),
        ..Patch::default()
    };
    let to = Status::AwaitingReconciliation;
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        drop(tx);
        if let Some((n, _, ev)) = attempt {
            stale(db, j, e, n, ev).await?;
        }
        return Ok(Step::Done);
    }
    match attempt {
        Some((n, outcome, ev)) => settle(&mut tx, j, e, n, outcome, ev).await?,
        None => {
            if let Some(n) = e.latest_no.filter(|_| e.latest_outcome.is_none()) {
                let amb = Some("ambiguous");
                executions::record_attempt_result(&mut *tx, j.ws, e.id, n, None, amb, None).await?;
            }
        }
    }
    jobs::enqueue(&mut tx, &reconcile_job(j.ws, e.id)).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Attempt outcome + `api_result` event.
pub(super) async fn settle(
    tx: &mut sqlx::PgConnection,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: &str,
    ev: Value,
) -> Result<(), AppError> {
    let o = Some(outcome);
    executions::record_attempt_result(&mut *tx, j.ws, e.id, n, None, o, Some(ev.clone())).await?;
    let at = EventRef {
        attempt_no: Some(n),
        ..e.at()
    };
    let mut payload = ev;
    payload["outcome"] = json!(outcome);
    events::record(&mut *tx, j.ws, at, "api_result", payload, Actor::System).await
}

/// Stale worker (P-2): fenced writes failed, so only append the evidence.
pub(super) async fn stale(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    ev: Value,
) -> Result<(), AppError> {
    let at = EventRef {
        attempt_no: Some(n),
        ..e.at()
    };
    events::record(db, j.ws, at, "stale_worker_result", ev, Actor::System).await
}

pub(super) fn evidence(err: &ProviderError) -> Value {
    json!({"http_status": err.http_status, "error_code": err.code})
}

async fn after_call(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    reply: Result<Value, ProviderError>,
    c: &odoo::Client,
    before: Uuid,
) -> Result<Step, AppError> {
    let err = match reply {
        Ok(v) => {
            let ev = json!({"http_status": 200, "target_id": read::rfq_from_reply(&v)});
            let mut tx = db.begin().await?;
            let verifying = Patch {
                phase: Some("verifying".into()),
                ..Patch::default()
            };
            let running = &[Status::Running];
            if !executions::transition(
                &mut *tx,
                j.ws,
                e.id,
                j.token,
                running,
                Status::Running,
                verifying,
            )
            .await?
            {
                drop(tx);
                stale(db, j, e, n, ev).await?;
                return Ok(Step::Done);
            }
            settle(&mut tx, j, e, n, "created", ev).await?;
            tx.commit().await?;
            return match verify(db, j.ws, e, c, before).await? {
                Ok(Some(order)) => succeed(db, j, e, &order).await,
                Ok(None) => awaiting(db, j, e, "conflict", NOT_SEEN, None).await,
                Err(err) => awaiting(db, j, e, category::code(err.class), &err.detail, None).await,
            };
        }
        Err(err) => err,
    };
    if !read::odoo_rejected(&err) {
        // No Odoo exception body: the call may have committed (timeout, reset, gateway).
        let at = Some((n, "ambiguous", evidence(&err)));
        return awaiting(db, j, e, "ambiguous", AMBIGUOUS, at).await;
    }
    // Odoo raised: its JSON-2 transaction was discarded ([DOC]), nothing was written.
    // errors.rs keeps Odoo's own message only for 4xx; a 500 UserError reads as "unavailable".
    let text = match err.class {
        ErrorClass::Auth | ErrorClass::Permission | ErrorClass::Conflict => err.detail.clone(),
        _ => REFUSED.to_owned(),
    };
    let (to, reason, class) = match err.class {
        ErrorClass::Auth => {
            connections::mark(db, j.ws, e.conn, "unauthorized", Some("auth_failed")).await?;
            (Status::Blocked, "connection_unauthorized", ErrorClass::Auth)
        }
        ErrorClass::Permission => {
            // L12: the write bot needs `stock.group_stock_manager`.
            connections::mark(db, j.ws, e.conn, "degraded", Some("permission_denied")).await?;
            (Status::Blocked, "permission_denied", ErrorClass::Permission)
        }
        ErrorClass::Conflict => (Status::Blocked, "odoo_record_locked", ErrorClass::Conflict),
        // UserError / RedirectWarning (no vendor or route, L12) and other rejections: data.
        _ => (
            Status::Failed,
            "validation_rejected",
            ErrorClass::Validation,
        ),
    };
    refused(db, j, e, n, &err, (to, reason, class), &text).await
}

/// The target refused the write (nothing committed): fenced `to(reason)`, attempt `rejected`,
/// proposal `failed` when `to` is Failed, the expectation failed when the class is permanent.
pub(super) async fn refused(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    err: &ProviderError,
    (to, reason, class): (Status, &str, ErrorClass),
    text: &str,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        error_class: Some(category::code(class).into()),
        error_detail: Some(detail(text)),
        ..Patch::default()
    };
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        drop(tx);
        stale(db, j, e, n, evidence(err)).await?;
        return Ok(Step::Done);
    }
    settle(&mut tx, j, e, n, "rejected", evidence(err)).await?;
    if to == Status::Failed {
        set_proposal(&mut *tx, j.ws, e.proposal_id, "failed", None).await?;
    }
    if category::permanent(class) {
        // empty detail: WF-06 has no mapped field to blame (kind `exchange_failed`)
        let c = category::classify(class, err.http_status, "");
        expectations::fail_for_execution(&mut tx, j.ws, e.id, c, category::code(class)).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Read back: the product's open RFQ lines now vs `before`. `Some(order id)` when a line is
/// new or grew (SQL compare); the orderpoint may be gone afterwards (L12 observation 4).
async fn verify(
    db: &PgPool,
    ws: Uuid,
    e: &Loaded,
    c: &odoo::Client,
    before: Uuid,
) -> Result<Result<Option<String>, ProviderError>, AppError> {
    let (Some(op), Some(product)) = (e.op_id(), e.product_id()) else {
        return Err(AppError::Internal("wf06 proposal refs unreadable".into()));
    };
    let after = match read_now(db, ws, e.conn, c, op, product).await? {
        Ok(run) => run,
        Err(err) => return Ok(Err(err)),
    };
    Ok(Ok(sqlx::query_scalar!(
        "SELECT a.parent_ext_id FROM ext_records a
         WHERE a.workspace_id = $1 AND a.read_run_id = $2 AND a.kind = 'purchase_order_line'
           AND a.state = 'draft' AND a.parent_ext_id IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM ext_records b
                           WHERE b.workspace_id = $1 AND b.read_run_id = $3
                             AND b.kind = 'purchase_order_line' AND b.ext_id = a.ext_id
                             AND b.qty >= a.qty)
         ORDER BY a.ext_id::bigint DESC LIMIT 1",
        ws,
        after,
        before,
    )
    .fetch_optional(db)
    .await?
    .flatten()))
}

/// `succeeded` (from running, fenced, or awaiting_reconciliation) + proposal `done` + the
/// expectation `met`, one transaction.
async fn succeed(db: &PgPool, j: &Job, e: &Loaded, order: &str) -> Result<Step, AppError> {
    let rfq = format!("odoo:{}:purchase.order:{order}", e.conn);
    succeed_as(db, j, e, &rfq, order).await
}

/// `succeed` with the target ref already built (`order` = the target system's own id).
pub(super) async fn succeed_as(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    rfq: &str,
    order: &str,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, rfq, false).await? {
        return Ok(Step::Done);
    }
    set_proposal(&mut *tx, j.ws, e.proposal_id, "done", Some(rfq)).await?;
    expectations::met_for_execution(&mut tx, j.ws, e.id, order).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// One reconcile check (reads only). `Err` asks the rail for another check with backoff; after
/// the last one a human decides (allow one more attempt, or resolve by hand).
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&odoo::Client, ProviderError>,
) -> Result<Step, AppError> {
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    let Some(before) = before_run(db, j.ws, e.id).await? else {
        // No write intent: no call ever left, so nothing to find.
        return next(j, "no write intent");
    };
    let found = match c {
        Ok(c) => verify(db, j.ws, &e, c, before).await?,
        Err(err) => Err(err),
    };
    let (hit, p) = match &found {
        Ok(Some(o)) => (
            Some(o.clone()),
            json!({"found": true, "target_id": o, "check_no": j.attempt}),
        ),
        Ok(None) => (None, json!({"found": false, "check_no": j.attempt})),
        Err(err) => (
            None,
            json!({"found": null, "error_class": category::code(err.class), "check_no": j.attempt}),
        ),
    };
    events::record(db, j.ws, e.at(), "reconcile_check", p, Actor::System).await?;
    match hit {
        Some(order) => succeed(db, j, &e, &order).await,
        None => next(j, "not found"),
    }
}

/// `before_run` of the newest write intent.
pub(super) async fn before_run(db: &PgPool, ws: Uuid, id: Uuid) -> Result<Option<Uuid>, AppError> {
    Ok(sqlx::query_scalar!(
        "SELECT (payload->>'before_run')::uuid FROM workflow_events
         WHERE workspace_id = $1 AND execution_id = $2 AND kind = 'write_intent'
         ORDER BY created_at DESC, id DESC LIMIT 1",
        ws,
        id,
    )
    .fetch_optional(db)
    .await?
    .flatten())
}

pub(super) fn next(j: &Job, why: &str) -> Result<Step, AppError> {
    if j.attempt >= j.max_attempts {
        return Ok(Step::Done);
    }
    Err(AppError::Internal(format!("wf06 reconcile: {why}")))
}

/// Q7: a person closed the execution by hand (`resolved_manual`); the proposal is `superseded`
/// so the next scan may propose for the orderpoint again.
pub async fn closed_by_hand(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    execution: Uuid,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE replenish_proposals SET status = 'superseded', updated_at = now()
         WHERE workspace_id = $1 AND execution_id = $2 AND status = 'executing'",
        ws,
        execution,
    )
    .execute(db)
    .await?;
    Ok(())
}
