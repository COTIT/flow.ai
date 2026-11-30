//! `wf08_execute` / `wf08_reconcile` (contracts §3.2-§3.4, §14): claim or take over, W1 gate,
//! re-check the order in SQL, write intent (attempt row + expectation), then up to three Odoo
//! calls (reserve, split, note), each with its own intent row committed before the call
//! (`dispatch_write_steps`). A call without a reply is never sent again: reconcile reads Odoo to
//! settle it, then finishes the steps not yet started.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{WORKFLOW_KEY, read, repo};
use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::{SourceClient, odoo},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF08_EXECUTE, WF08_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        recovery::{category, expectations},
        wf01_purchase::{conn_ctx, execute::Job},
        wf05_report::{LIMITS, Limits, read::ReadError},
    },
};

const NO_REPLY: &str =
    "Odoo did not answer in time. Sayla is checking Odoo before anything else is sent.";
const DIFFERS: &str = "Odoo reserved a different quantity than approved. Nothing else was changed. Check the order again.";
const NOT_SPLIT: &str = "Odoo did not split the delivery as expected. Check the order in Odoo.";
const BUSY: &str =
    "Odoo was busy and changed nothing in this step. A reconciler can allow one more attempt.";

/// `wf08_execute` job: dedupe on the execution id (contracts §6).
pub fn job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF08_EXECUTE)
    }
}

/// `wf08_reconcile` job.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf08_reconcile:{execution_id}")),
        max_attempts: 10,
        ..NewJob::new(WF08_RECONCILE)
    }
}

fn not_live() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "Dispatch needs a live Odoo connection.".into(),
        code: None,
        http_status: None,
    }
}

async fn client(
    ctx: &Ctx,
    ws: Uuid,
    conn: Uuid,
) -> Result<Result<odoo::Client, ProviderError>, AppError> {
    let cc = conn_ctx(ctx)?;
    let row = connections::load(&ctx.db, ws, conn).await?;
    Ok(match SourceClient::for_connection(&cc, &row) {
        Ok(SourceClient::Odoo(c)) => Ok(c),
        Ok(_) => Err(not_live()),
        Err(e) => Err(e),
    })
}

/// Job entry for both kinds.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = repo::exec(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    let c = client(ctx, j.ws, e.connection_id).await?;
    if job.kind == WF08_RECONCILE {
        reconcile(&ctx.db, &j, c.as_ref(), &LIMITS).await
    } else {
        execute(&ctx.db, &j, c.as_ref(), &LIMITS).await
    }
}

fn odoo_id(r: &str) -> Result<i64, AppError> {
    r.rsplit(':')
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| AppError::Internal(format!("bad ref {r}")))
}

fn at(e: Uuid) -> EventRef {
    EventRef {
        execution_id: Some(e),
        ..EventRef::default()
    }
}

async fn own(db: &PgPool, j: &Job) -> Result<bool, AppError> {
    let mut tx = db.begin().await?;
    let how = if executions::claim(&mut *tx, j.ws, j.execution_id, j.token).await? {
        "claim"
    } else if executions::takeover(&mut *tx, j.ws, j.execution_id, j.token).await? {
        "takeover"
    } else {
        return Ok(false);
    };
    events::record(
        &mut *tx,
        j.ws,
        at(j.execution_id),
        how,
        json!({"job_attempt": j.attempt}),
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Move the execution (from `from`, fenced on the token while owned) with an event.
async fn moved(
    db: &PgPool,
    j: &Job,
    from: Status,
    to: Status,
    patch: Patch,
    kind: &str,
) -> Result<bool, AppError> {
    let mut tx = db.begin().await?;
    let payload = json!({"to": to.as_str(), "reason": patch.reason, "detail": patch.error_detail});
    if !executions::transition(&mut *tx, j.ws, j.execution_id, j.token, &[from], to, patch).await? {
        return Ok(false);
    }
    events::record(
        &mut *tx,
        j.ws,
        at(j.execution_id),
        kind,
        payload,
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

fn blocked(reason: &str, err: Option<&ProviderError>) -> Patch {
    Patch {
        reason: Some(reason.into()),
        error_class: err.map(|e| category::code(e.class).into()),
        error_detail: err.map(|e| e.detail.chars().take(1000).collect()),
        ..Patch::default()
    }
}

async fn to_reconcile(db: &PgPool, j: &Job, from: Status, detail: &str) -> Result<Step, AppError> {
    let patch = Patch {
        error_class: Some("ambiguous".into()),
        error_detail: Some(detail.into()),
        ..Patch::default()
    };
    if from == Status::AwaitingReconciliation {
        // Already reconciling: this job checks again later.
        return Err(AppError::Internal("wf08 reconcile: check again".into()));
    }
    if moved(
        db,
        j,
        from,
        Status::AwaitingReconciliation,
        patch,
        "reconcile_check",
    )
    .await?
    {
        let mut tx = db.begin().await?;
        jobs::enqueue(&mut tx, &reconcile_job(j.ws, j.execution_id)).await?;
        tx.commit().await?;
    }
    Ok(Step::Done)
}

/// One execute run. Testable with the fake client.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&odoo::Client, &ProviderError>,
    lim: &Limits,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = repo::exec(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    let attempts = repo::attempt_no(db, j.ws, e.id).await?;
    let open_attempt = attempts > 0
        && sqlx::query_scalar!(
            r#"SELECT outcome IS NULL AS "open!" FROM workflow_execution_attempts
               WHERE workspace_id = $1 AND execution_id = $2 AND attempt_no = $3"#,
            j.ws,
            e.id,
            attempts
        )
        .fetch_one(db)
        .await?;
    // W1: a write may be in flight or done; never send again, reconcile.
    if e.phase != "prechecking" || open_attempt {
        return to_reconcile(db, j, Status::Running, NO_REPLY).await;
    }
    if !e.pair_active {
        return block(db, j, Status::Running, "pair_paused", None).await;
    }
    if !matches!(e.connection_status.as_str(), "active" | "degraded") {
        return block(db, j, Status::Running, "connection_inactive", None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => return block(db, j, Status::Running, "connection_inactive", Some(err)).await,
    };
    let Some(picking_ref) = e.picking_ref.clone() else {
        return Err(AppError::Internal("approved plan without picking".into()));
    };

    // Re-check before any write (SQL compare with the approved plan).
    let run = snapshot::start_run(db, j.ws, e.connection_id, WORKFLOW_KEY).await?;
    let same = match read::order(db, j.ws, run, c, &e.order_name, lim).await {
        Ok(read::Found::Order { tally, .. }) => {
            snapshot::finish(db, j.ws, run, tally.pages, tally.rows, End::Succeeded).await?;
            repo::still_same(db, j.ws, e.plan_id, run, e.connection_id).await?
        }
        Ok(_) => {
            snapshot::finish(db, j.ws, run, 1, 0, End::Succeeded).await?;
            false
        }
        Err(ReadError::Db(err)) => return Err(err.into()),
        Err(ReadError::Provider(err)) => {
            snapshot::finish(db, j.ws, run, 0, 0, End::Failed(err.class)).await?;
            return read_failed(db, j, err).await;
        }
    };
    if !same {
        return cancel(db, j, &e).await;
    }

    // Write intent: attempt row + expectation in one transaction, committed before any call.
    let mut tx = db.begin().await?;
    let grant = executions::grant_for(&mut *tx, j.ws, e.id, attempts + 1).await?;
    let Some(attempt) = executions::begin_attempt(&mut tx, j.ws, e.id, j.token, grant).await?
    else {
        drop(tx);
        return to_reconcile(db, j, Status::Running, NO_REPLY).await;
    };
    let picking_id = odoo_id(&picking_ref)?.to_string();
    expectations::register(
        &mut tx,
        j.ws,
        &expectations::New {
            workflow_key: WORKFLOW_KEY,
            correlation_id: &e.correlation_id,
            execution_id: Some(e.id),
            source_ref: &e.order_ref,
            target_kind: "stock.picking",
            target_external_id: &picking_id,
        },
    )
    .await?;
    events::record(
        &mut *tx,
        j.ws,
        at(e.id),
        "write_intent",
        json!({"attempt_no": attempt}),
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    steps(db, j, &e, attempt, c, Status::Running, lim).await
}

/// Read failed before any write: retry transient, block the rest.
async fn read_failed(db: &PgPool, j: &Job, err: ProviderError) -> Result<Step, AppError> {
    match err.class {
        ErrorClass::Auth => {
            block(
                db,
                j,
                Status::Running,
                "connection_unauthorized",
                Some(&err),
            )
            .await
        }
        ErrorClass::Permission => {
            block(db, j, Status::Running, "permission_denied", Some(&err)).await
        }
        ErrorClass::Validation | ErrorClass::NotFound => {
            block(db, j, Status::Running, "validation_rejected", Some(&err)).await
        }
        _ => {
            moved(
                db,
                j,
                Status::Running,
                Status::Queued,
                blocked("transient", Some(&err)),
                "precheck_failed",
            )
            .await?;
            Err(AppError::Internal(format!("wf08 read: {}", err.detail)))
        }
    }
}

async fn block(
    db: &PgPool,
    j: &Job,
    from: Status,
    reason: &str,
    err: Option<&ProviderError>,
) -> Result<Step, AppError> {
    moved(
        db,
        j,
        from,
        Status::Blocked,
        blocked(reason, err),
        "precheck_failed",
    )
    .await?;
    Ok(Step::Done)
}

/// The order changed since approval: execution `cancelled`, approval `invalidated`, plan
/// `superseded`. Nothing was written.
async fn cancel(db: &PgPool, j: &Job, e: &repo::Exec) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some("source_changed".into()),
        ..Patch::default()
    };
    if !executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        &[Status::Running],
        Status::Cancelled,
        patch,
    )
    .await?
    {
        return Ok(Step::Done);
    }
    sqlx::query!(
        "UPDATE approval_requests SET status = 'invalidated', invalidated_reason = 'source_changed',
             decided_by = NULL, decided_at = NULL, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'approved'",
        j.ws,
        e.approval_request_id
    )
    .execute(&mut *tx)
    .await?;
    repo::finish_plan(&mut *tx, j.ws, e.plan_id, "superseded", None).await?;
    events::record(
        &mut *tx,
        j.ws,
        at(e.id),
        "precheck_failed",
        json!({"reason": "source_changed"}),
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// What one Odoo call did.
enum Call {
    Done(Value),
    /// A reply that says nothing was written (JSON-2 discards a failed call, `odoo-19.md` l.40).
    Refused(ProviderError),
    /// No reply: unknown.
    Unknown,
}

fn call_outcome(r: Result<Value, ProviderError>) -> Call {
    match r {
        Ok(v) => Call::Done(v),
        Err(e) if e.http_status.is_some() => Call::Refused(e),
        Err(_) => Call::Unknown,
    }
}

fn plan_steps(option: Option<&str>) -> &'static [&'static str] {
    match option {
        Some("split") => &["reserve", "split", "note"],
        _ => &["reserve", "note"],
    }
}

/// Run the steps not done yet in attempt `attempt`. `from` is the execution status the caller
/// holds (`running` owned by the token, or `awaiting_reconciliation`).
async fn steps(
    db: &PgPool,
    j: &Job,
    e: &repo::Exec,
    attempt: i16,
    c: &odoo::Client,
    from: Status,
    lim: &Limits,
) -> Result<Step, AppError> {
    let picking_ref = e.picking_ref.clone().unwrap_or_default();
    let picking = odoo_id(&picking_ref)?;
    let order = odoo_id(&e.order_ref)?;
    let mut result = json!({"pick_list_ref": picking_ref, "pick_list_name": e.picking_name});
    let rows = repo::steps(db, j.ws, e.id, attempt).await?;
    for step in plan_steps(e.option.as_deref()) {
        if let Some(r) = rows.iter().find(|r| r.step == *step) {
            match r.outcome.as_deref() {
                Some("done" | "not_needed") => {
                    if let Some(ev) = &r.evidence {
                        merge(&mut result, ev);
                    }
                    continue;
                }
                _ => return to_reconcile(db, j, from, NO_REPLY).await,
            }
        }
        if *step == "reserve" {
            let run = snapshot::start_run(db, j.ws, e.connection_id, WORKFLOW_KEY).await?;
            if let Err(err) = picking_read(db, j, run, c, picking, false, lim).await? {
                return read_failed(db, j, err).await;
            }
            if repo::reserved(db, j.ws, e.plan_id, run, e.connection_id)
                .await?
                .1
            {
                if !intent(db, j, e.id, attempt, step, Some("not_needed")).await? {
                    return Ok(Step::Done);
                }
                continue;
            }
        }
        if !intent(db, j, e.id, attempt, step, None).await? {
            return Ok(Step::Done);
        }
        executions::transition(
            db,
            j.ws,
            e.id,
            j.token,
            &[from],
            from,
            Patch {
                phase: Some("write_sent".into()),
                ..Patch::default()
            },
        )
        .await?;
        let reply = match *step {
            "reserve" => {
                c.call("stock.picking", "action_assign", json!({"ids": [picking]}))
                    .await
            }
            "split" => {
                c.call(
                    "stock.picking",
                    "action_split_transfer",
                    json!({"ids": [picking]}),
                )
                .await
            }
            _ => {
                let body = note_text(db, j, e, &result).await?;
                c.call(
                    "sale.order",
                    "message_post",
                    json!({"ids": [order], "body": body, "message_type": "comment",
                           "subtype_xmlid": "mail.mt_note"}),
                )
                .await
            }
        };
        events::record(
            db,
            j.ws,
            at(e.id),
            "api_request",
            json!({"step": step}),
            Actor::System,
        )
        .await?;
        match call_outcome(reply) {
            Call::Unknown => {
                repo::step_result(db, j.ws, e.id, attempt, step, true, None, None).await?;
                return to_reconcile(db, j, from, NO_REPLY).await;
            }
            Call::Refused(err) => {
                let ev = json!({"http_status": err.http_status, "error_code": err.code});
                repo::step_result(
                    db,
                    j.ws,
                    e.id,
                    attempt,
                    step,
                    true,
                    Some("rejected"),
                    Some(ev.clone()),
                )
                .await?;
                executions::record_attempt_result(
                    db,
                    j.ws,
                    e.id,
                    attempt,
                    None,
                    Some("rejected"),
                    Some(ev),
                )
                .await?;
                return refused(db, j, e, from, err).await;
            }
            Call::Done(reply) => {
                match check_after(db, j, e, step, c, picking, &reply, lim).await? {
                    After::Unread => {
                        repo::step_result(db, j.ws, e.id, attempt, step, true, None, None).await?;
                        return to_reconcile(db, j, from, NO_REPLY).await;
                    }
                    After::Seen(ev) => {
                        merge(&mut result, &ev);
                        repo::step_result(
                            db,
                            j.ws,
                            e.id,
                            attempt,
                            step,
                            true,
                            Some("done"),
                            Some(ev),
                        )
                        .await?;
                    }
                    After::Differs(detail) => {
                        repo::step_result(db, j.ws, e.id, attempt, step, true, Some("done"), None)
                            .await?;
                        executions::record_attempt_result(
                            db,
                            j.ws,
                            e.id,
                            attempt,
                            None,
                            Some("created"),
                            None,
                        )
                        .await?;
                        let patch = Patch {
                            reason: Some("reservation_differs".into()),
                            error_detail: Some(detail.into()),
                            ..Patch::default()
                        };
                        moved(db, j, from, Status::Blocked, patch, "verify_mismatch").await?;
                        repo::finish_plan(db, j.ws, e.plan_id, "failed", None).await?;
                        return Ok(Step::Done);
                    }
                }
            }
        }
    }
    finish(db, j, e, attempt, &picking_ref, result).await
}

/// Insert the step's intent row. False when another worker already holds this step of this
/// attempt (unique row): only one worker ever sends a step.
async fn intent(
    db: &PgPool,
    j: &Job,
    e: Uuid,
    attempt: i16,
    step: &str,
    outcome: Option<&str>,
) -> Result<bool, AppError> {
    match repo::step_intent(db, j.ws, e, attempt, step, outcome).await {
        Ok(()) => Ok(true),
        Err(err) if err.as_database_error().and_then(|d| d.code()).as_deref() == Some("23505") => {
            events::record(
                db,
                j.ws,
                at(e),
                "stale_worker_result",
                json!({"step": step}),
                Actor::System,
            )
            .await?;
            Ok(false)
        }
        Err(err) => Err(err.into()),
    }
}

fn merge(into: &mut Value, ev: &Value) {
    if let (Some(a), Some(b)) = (into.as_object_mut(), ev.as_object()) {
        for (k, v) in b {
            a.insert(k.clone(), v.clone());
        }
    }
}

/// Read the picking (and its backorders) into `run`; a provider failure is returned as is.
async fn picking_read(
    db: &PgPool,
    j: &Job,
    run: Uuid,
    c: &odoo::Client,
    picking: i64,
    backorders: bool,
    lim: &Limits,
) -> Result<Result<(), ProviderError>, AppError> {
    match read::picking(db, j.ws, run, c, picking, backorders, lim).await {
        Ok(t) => {
            snapshot::finish(db, j.ws, run, t.pages, t.rows, End::Succeeded).await?;
            Ok(Ok(()))
        }
        Err(ReadError::Db(e)) => Err(e.into()),
        Err(ReadError::Provider(err)) => {
            snapshot::finish(db, j.ws, run, 0, 0, End::Failed(err.class)).await?;
            Ok(Err(err))
        }
    }
}

/// Read-back after a 2xx.
enum After {
    Seen(Value),
    /// Odoo did something else than approved (readable sentence).
    Differs(&'static str),
    /// The read-back failed; reconcile reads again.
    Unread,
}

/// Read back after a 2xx.
#[allow(clippy::too_many_arguments)]
async fn check_after(
    db: &PgPool,
    j: &Job,
    e: &repo::Exec,
    step: &str,
    c: &odoo::Client,
    picking: i64,
    reply: &Value,
    lim: &Limits,
) -> Result<After, AppError> {
    if step == "note" {
        // json2: a returned recordset becomes its ids list (`odoo-19.md` §0).
        return Ok(After::Seen(
            json!({"note_ref": reply.get(0).or(Some(reply)).cloned(), "note_posted": true}),
        ));
    }
    let run = snapshot::start_run(db, j.ws, e.connection_id, WORKFLOW_KEY).await?;
    if picking_read(db, j, run, c, picking, step == "split", lim)
        .await?
        .is_err()
    {
        return Ok(After::Unread);
    }
    if step == "reserve" {
        let exact = repo::reserved(db, j.ws, e.plan_id, run, e.connection_id)
            .await?
            .1;
        return Ok(if exact {
            After::Seen(json!({"reserved": true}))
        } else {
            After::Differs(DIFFERS)
        });
    }
    Ok(
        match repo::split_done(
            db,
            j.ws,
            e.plan_id,
            run,
            e.connection_id,
            &picking.to_string(),
        )
        .await?
        {
            Some((id, name)) => After::Seen(json!({
                "backorder_ref": repo::odoo_ref(e.connection_id, "stock.picking", &id),
                "backorder_name": name,
            })),
            None => After::Differs(NOT_SPLIT),
        },
    )
}

async fn note_text(
    db: &PgPool,
    j: &Job,
    e: &repo::Exec,
    result: &Value,
) -> Result<String, AppError> {
    let (now, later, expected, uom) = repo::note_figures(db, j.ws, e.plan_id).await?;
    let pick = e.picking_name.clone().unwrap_or_default();
    let mut text = format!("Ready for dispatch: {now} {uom} reserved on pick list {pick}.");
    if let Some(bo) = result["backorder_name"].as_str() {
        text.push_str(&format!(" Backorder {bo} holds {later} {uom}"));
        if let Some(d) = expected {
            text.push_str(&format!(", expected {d}"));
        }
        text.push('.');
    }
    text.push_str(&format!(" Approved in Sayla (ref {}).", e.correlation_id));
    Ok(text)
}

/// A definite refusal: nothing was written by this call.
async fn refused(
    db: &PgPool,
    j: &Job,
    e: &repo::Exec,
    from: Status,
    err: ProviderError,
) -> Result<Step, AppError> {
    let c = category::classify(err.class, err.http_status, &err.detail);
    match err.class {
        ErrorClass::Transient => return to_reconcile(db, j, from, BUSY).await,
        ErrorClass::Auth => {
            moved(
                db,
                j,
                from,
                Status::Blocked,
                blocked("connection_unauthorized", Some(&err)),
                "api_result",
            )
            .await?;
        }
        ErrorClass::Permission => {
            moved(
                db,
                j,
                from,
                Status::Blocked,
                blocked("permission_denied", Some(&err)),
                "api_result",
            )
            .await?;
        }
        _ => {
            moved(
                db,
                j,
                from,
                Status::Blocked,
                blocked("validation_rejected", Some(&err)),
                "api_result",
            )
            .await?;
        }
    }
    let mut tx = db.begin().await?;
    expectations::fail_for_execution(&mut tx, j.ws, e.id, c, category::code(err.class)).await?;
    repo::finish_plan(&mut *tx, j.ws, e.plan_id, "failed", None).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

async fn finish(
    db: &PgPool,
    j: &Job,
    e: &repo::Exec,
    attempt: i16,
    picking_ref: &str,
    result: Value,
) -> Result<Step, AppError> {
    executions::record_attempt_result(db, j.ws, e.id, attempt, None, Some("created"), None).await?;
    let mut tx = db.begin().await?;
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, picking_ref, false).await? {
        return Ok(Step::Done);
    }
    expectations::met_for_execution(&mut tx, j.ws, e.id, &odoo_id(picking_ref)?.to_string())
        .await?;
    repo::finish_plan(&mut *tx, j.ws, e.plan_id, "done", Some(result)).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// One reconcile check: settle the open step from Odoo state, then finish the rest. `Err` asks
/// the rail for another check with backoff; a person can allow one more attempt.
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&odoo::Client, &ProviderError>,
    lim: &Limits,
) -> Result<Step, AppError> {
    let Some(e) = repo::exec(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    let c = c.map_err(|err| AppError::Internal(format!("wf08 reconcile: {}", err.detail)))?;
    let attempt = repo::attempt_no(db, j.ws, e.id).await?;
    if attempt == 0 {
        return Ok(Step::Done);
    }
    let rows = repo::steps(db, j.ws, e.id, attempt).await?;
    if rows
        .iter()
        .any(|r| r.outcome.as_deref() == Some("rejected"))
    {
        // A refused call: nothing to settle; a person allows one more attempt.
        return Ok(Step::Done);
    }
    if let Some(open) = rows.iter().find(|r| r.outcome.is_none()) {
        let picking = odoo_id(e.picking_ref.as_deref().unwrap_or_default())?;
        let settled = match open.step.as_str() {
            "note" => {
                let found = c
                    .call(
                        "mail.message",
                        "search_read",
                        json!({"domain": [["model", "=", "sale.order"],
                                          ["res_id", "=", odoo_id(&e.order_ref)?],
                                          ["body", "ilike", e.correlation_id]],
                               "fields": ["id"], "limit": 1}),
                    )
                    .await
                    .map_err(|err| AppError::Internal(format!("wf08 reconcile: {}", err.detail)))?;
                found
                    .get(0)
                    .map(|m| json!({"note_ref": m["id"], "note_posted": true}))
            }
            step => {
                let run = snapshot::start_run(db, j.ws, e.connection_id, WORKFLOW_KEY).await?;
                if let Err(err) = picking_read(db, j, run, c, picking, step == "split", lim).await?
                {
                    return Err(AppError::Internal(format!(
                        "wf08 reconcile: {}",
                        err.detail
                    )));
                }
                if step == "reserve" {
                    repo::reserved(db, j.ws, e.plan_id, run, e.connection_id)
                        .await?
                        .1
                        .then(|| json!({"reserved": true}))
                } else {
                    repo::split_done(
                        db,
                        j.ws,
                        e.plan_id,
                        run,
                        e.connection_id,
                        &picking.to_string(),
                    )
                    .await?
                    .map(|(id, name)| {
                        json!({
                            "backorder_ref": repo::odoo_ref(e.connection_id, "stock.picking", &id),
                            "backorder_name": name,
                        })
                    })
                }
            }
        };
        let Some(ev) = settled else {
            // Not visible yet. Never proof of absence: check again later.
            events::record(
                db,
                j.ws,
                at(e.id),
                "reconcile_check",
                json!({"step": open.step, "found": false}),
                Actor::System,
            )
            .await?;
            if j.attempt >= j.max_attempts {
                executions::record_attempt_result(
                    db,
                    j.ws,
                    e.id,
                    attempt,
                    None,
                    Some("ambiguous"),
                    None,
                )
                .await?;
                return Ok(Step::Done);
            }
            return Err(AppError::Internal("wf08 reconcile: not visible yet".into()));
        };
        repo::step_result(
            db,
            j.ws,
            e.id,
            attempt,
            &open.step,
            true,
            Some("done"),
            Some(ev),
        )
        .await?;
        events::record(
            db,
            j.ws,
            at(e.id),
            "reconcile_check",
            json!({"step": open.step, "found": true}),
            Actor::System,
        )
        .await?;
    }
    steps(db, j, &e, attempt, c, Status::AwaitingReconciliation, lim).await
}
