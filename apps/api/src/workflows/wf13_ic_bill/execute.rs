//! `wf13_execute` / `wf13_reconcile` (contracts §16.10): the WF-01 execution contract. Claim or take
//! over, pre-checks, a bill already carrying the correlation id is linked (no create), write intent
//! (attempt row + X4 expectation) committed before the one create, fenced outcome, read-back
//! verify (draft, untaxed equal in SQL). Reconcile only reads by correlation id; a miss is never
//! proof of absence, so a second create needs a human grant.

use serde_json::{Value, json};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    target::{Bill, BillLine, NewBill, Target},
};
use crate::{
    error::AppError,
    integrations::{
        capability::{CreateOutcome, ErrorClass, ProviderError},
        connections,
        providers::{Mode, SinkClient, erpnext, zoho},
    },
    jobs::{
        kinds::{Ctx, WF13_EXECUTE, WF13_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        recovery::{category, expectations},
        wf01_purchase::{conn_ctx, execute::Job},
    },
};

const OWNER_LOST: &str =
    "A run stopped while creating the draft bill. Sayla is checking whether the ERP created it.";
const AMBIGUOUS: &str =
    "The ERP did not answer in time. Sayla is checking whether the draft bill was created.";
const TAKEN: &str = "The ERP says a bill with this Sayla reference exists. Sayla is reading it before anything else.";

/// `wf13_execute` job: dedupe on the execution id.
pub fn job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF13_EXECUTE)
    }
}

/// `wf13_reconcile` job.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf13_reconcile:{execution_id}")),
        max_attempts: 10,
        ..NewJob::new(WF13_RECONCILE)
    }
}

/// Execution + approved request, proposal, target entity and newest attempt.
pub struct Loaded {
    pub id: Uuid,
    pub status: String,
    pub phase: String,
    pub correlation_id: String,
    pub remote_attempts: i16,
    pub decided_by: Option<Uuid>,
    pub required_permission: Option<String>,
    pub proposal_id: Uuid,
    pub proposal_status: String,
    pub lines: Value,
    pub currency_ref: String,
    pub source_record_ext_id: String,
    pub source_label: Option<String>,
    pub target_scope: String,
    pub vendor: Option<String>,
    pub conn: Uuid,
    pub pair_status: String,
    pub latest_no: Option<i16>,
    pub latest_outcome: Option<String>,
}

impl Loaded {
    fn at(&self) -> EventRef {
        EventRef {
            execution_id: Some(self.id),
            ..EventRef::default()
        }
    }

    /// The bill to create; None when a line lost its mapping (never happens for a draft that
    /// passed the scan, but a create must never guess).
    fn bill(&self) -> Option<NewBill> {
        let lines = self
            .lines
            .as_array()?
            .iter()
            .map(|l| {
                let s = |p: &str| l.pointer(p).and_then(Value::as_str).map(str::to_owned);
                Some(BillLine {
                    item: s("/item/target_id")?,
                    uom: s("/uom/target_id"),
                    account: s("/account/target_id"),
                    qty: s("/qty")?,
                    price_unit: s("/price_unit")?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(NewBill {
            correlation_id: self.correlation_id.clone(),
            scope: self.target_scope.clone(),
            vendor: self.vendor.clone()?,
            currency: self.currency_ref.clone(),
            source_label: self
                .source_label
                .clone()
                .unwrap_or_else(|| self.source_record_ext_id.clone()),
            lines,
        })
    }
}

/// Load execution `id` of `ws` with its proposal; None when gone or not WF-13.
pub async fn load(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Loaded>, AppError> {
    Ok(sqlx::query_as!(
        Loaded,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.remote_attempts,
                  r.decided_by, r.required_permission,
                  p.id AS proposal_id, p.status AS proposal_status, p.lines, p.currency_ref,
                  p.source_record_ext_id, h.raw->>'name' AS source_label,
                  te.scope_ref AS target_scope, ct.partner_ext_id AS "vendor?",
                  te.connection_id AS conn, pr.status AS pair_status,
                  a.attempt_no AS "latest_no?", a.outcome AS "latest_outcome?"
           FROM workflow_executions e
           JOIN approval_requests r ON r.workspace_id = e.workspace_id AND r.id = e.approval_request_id
           JOIN ic_bill_proposals p ON p.workspace_id = r.workspace_id AND p.approval_request_id = r.id
           JOIN integration_pairs pr ON pr.workspace_id = p.workspace_id AND pr.id = p.pair_id
           JOIN group_entities te ON te.workspace_id = p.workspace_id AND te.id = p.target_entity_id
           LEFT JOIN group_entity_counterparties ct ON ct.workspace_id = p.workspace_id
                AND ct.entity_id = p.target_entity_id AND ct.counterparty_entity_id = p.source_entity_id
           LEFT JOIN ext_records h ON h.workspace_id = p.workspace_id
                AND h.read_run_id = p.source_read_run_id AND h.kind = 'invoice'
                AND h.ext_id = p.source_record_ext_id
           LEFT JOIN LATERAL (SELECT x.attempt_no, x.outcome FROM workflow_execution_attempts x
                              WHERE x.workspace_id = e.workspace_id AND x.execution_id = e.id
                              ORDER BY x.attempt_no DESC LIMIT 1) a ON true
           WHERE e.workspace_id = $1 AND e.id = $2 AND e.workflow_key = 'wf13_ic_bill'"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

fn not_writable() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "Sayla does not write bills to this system; key the bill by hand.".into(),
        code: None,
        http_status: None,
    }
}

/// Target client of `conn`; the fake provider and hand-off targets cannot be written.
pub async fn client(
    ctx: &Ctx,
    ws: Uuid,
    conn: Uuid,
) -> Result<Result<Target, ProviderError>, AppError> {
    let row = connections::load(&ctx.db, ws, conn).await?;
    let cc = conn_ctx(ctx)?;
    if matches!(cc.mode, Mode::Fake(_)) {
        return Ok(Err(not_writable()));
    }
    Ok(match row.provider.as_str() {
        "netsuite" => match SinkClient::for_connection(&cc, &row) {
            Ok(SinkClient::NetSuite(c)) => Ok(Target::NetSuite(c)),
            Ok(_) => Err(not_writable()),
            Err(e) => Err(e),
        },
        "erpnext" => erpnext::Client::for_connection(&cc, &row).map(Target::ErpNext),
        "zoho_inventory" => zoho::Client::for_connection(&cc, &row).map(Target::Zoho),
        _ => Err(not_writable()),
    })
}

/// Job entry (execute and reconcile).
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    let c = client(ctx, j.ws, e.conn).await?;
    if job.kind == WF13_RECONCILE {
        return reconcile(&ctx.db, &j, c.as_ref()).await;
    }
    execute(&ctx.db, &j, c.as_ref()).await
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
    let at = EventRef {
        execution_id: Some(j.execution_id),
        ..EventRef::default()
    };
    events::record(
        &mut *tx,
        j.ws,
        at,
        how,
        json!({"job_attempt": j.attempt}),
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// One execute run. Testable with fake ERPs.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&Target, &ProviderError>,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    // W1: a create may be in flight or done; never call again, reconcile.
    if e.phase != "prechecking" || (e.latest_no.is_some() && e.latest_outcome.is_none()) {
        return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
    }
    if e.proposal_status != "executing" {
        return end(db, j, &e, Status::Cancelled, "source_changed", None).await;
    }
    if e.pair_status != "active" {
        return block(db, j, &e, "pair_paused", None).await;
    }
    let row = connections::load(db, j.ws, e.conn).await?;
    if !matches!(row.status.as_str(), "active" | "degraded") {
        return block(db, j, &e, "connection_inactive", None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => return block(db, j, &e, "connection_inactive", Some(err)).await,
    };
    if !approver_holds(db, j.ws, &e).await? {
        return block(db, j, &e, "approver_revoked", None).await;
    }
    let Some(bill) = e.bill() else {
        return end(db, j, &e, Status::Cancelled, "source_changed", None).await;
    };
    // A bill with this correlation id already there: link it, never create a second.
    match c.find(&e.correlation_id).await {
        Ok(Some(found)) => return succeed(db, j, &e, c, &found).await,
        Ok(None) => {}
        Err(err) => return provider_fail(db, j, &e, &err).await,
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
        let source = format!("wf13:{}", e.proposal_id);
        let watch = expectations::New {
            workflow_key: WORKFLOW_KEY,
            correlation_id: &e.correlation_id,
            execution_id: Some(e.id),
            source_ref: &source,
            target_kind: c.record(),
            target_external_id: &e.correlation_id,
        };
        expectations::register(&mut tx, j.ws, &watch).await?;
        let at = EventRef {
            attempt_no: Some(n),
            ..e.at()
        };
        events::record(
            &mut *tx,
            j.ws,
            at,
            "write_intent",
            json!({"attempt_no": n}),
            Actor::System,
        )
        .await?;
        let sent = Patch {
            phase: Some("write_sent".into()),
            ..Patch::default()
        };
        if !executions::transition(
            &mut *tx,
            j.ws,
            e.id,
            j.token,
            &[Status::Running],
            Status::Running,
            sent,
        )
        .await?
        {
            return Ok(Step::Done);
        }
        let now = Some(chrono::Utc::now());
        executions::record_attempt_result(&mut *tx, j.ws, e.id, n, now, None, None).await?;
        let p = json!({"attempt_no": n, "method": "create", "record": c.record()});
        events::record(&mut *tx, j.ws, at, "api_request", p, Actor::System).await?;
        tx.commit().await?;
        n
    };
    match c.create(&bill).await {
        CreateOutcome::Created { id, .. } => {
            settle_now(db, j, &e, attempt, "created", json!({"target_id": id})).await?;
            match c.read(&id).await {
                Ok(b) => succeed(db, j, &e, c, &b).await,
                Err(err) => awaiting(db, j, &e, category::code(err.class), &err.detail, None).await,
            }
        }
        CreateOutcome::Ambiguous(err) => {
            let ev = Some((attempt, "ambiguous", evidence(&err)));
            awaiting(db, j, &e, "ambiguous", AMBIGUOUS, ev).await
        }
        CreateOutcome::Conflict(err) => {
            let ev = Some((attempt, "rejected", evidence(&err)));
            awaiting(db, j, &e, "conflict", TAKEN, ev).await
        }
        CreateOutcome::Rejected(err) => refused(db, j, &e, attempt, &err).await,
    }
}

/// D8: the approver is still an active member holding the request's permission.
async fn approver_holds(db: &PgPool, ws: Uuid, e: &Loaded) -> Result<bool, AppError> {
    let (Some(user), Some(perm)) = (e.decided_by, e.required_permission.as_deref()) else {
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

fn detail(text: &str) -> String {
    text.chars().take(1000).collect()
}

fn evidence(err: &ProviderError) -> Value {
    json!({"http_status": err.http_status, "error_code": err.code})
}

async fn set_proposal(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    proposal: Uuid,
    to: &str,
    result: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE ic_bill_proposals SET status = $3, result_ext_id = coalesce($4, result_ext_id),
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'executing'",
        ws,
        proposal,
        to,
        result,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Fenced `running → blocked(reason)` before any write intent.
async fn block(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    reason: &str,
    err: Option<&ProviderError>,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        error_class: err.map(|x| category::code(x.class).to_owned()),
        error_detail: err.map(|x| detail(&x.detail)),
        ..Patch::default()
    };
    if executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        &[Status::Running],
        Status::Blocked,
        patch,
    )
    .await?
    {
        events::record(
            &mut *tx,
            j.ws,
            e.at(),
            "precheck_failed",
            json!({"reason": reason}),
            Actor::System,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Fenced `running → to(reason)` before any write; the proposal follows (`cancelled` →
/// superseded, `failed` → failed).
async fn end(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    to: Status,
    reason: &str,
    err: Option<&ProviderError>,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        error_class: err.map(|x| category::code(x.class).to_owned()),
        error_detail: err.map(|x| detail(&x.detail)),
        ..Patch::default()
    };
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        return Ok(Step::Done);
    }
    let p = if to == Status::Failed {
        "failed"
    } else {
        "superseded"
    };
    set_proposal(&mut *tx, j.ws, e.proposal_id, p, None).await?;
    events::record(
        &mut *tx,
        j.ws,
        e.at(),
        "precheck_failed",
        json!({"reason": reason}),
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Pre-write lookup failed: auth/permission block; else back off on the rail.
async fn provider_fail(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    err: &ProviderError,
) -> Result<Step, AppError> {
    match err.class {
        ErrorClass::Auth => block(db, j, e, "connection_unauthorized", Some(err)).await,
        ErrorClass::Permission => block(db, j, e, "permission_denied", Some(err)).await,
        _ if j.attempt >= j.max_attempts => {
            end(db, j, e, Status::Failed, "attempts_exhausted", Some(err)).await
        }
        _ => {
            let mut tx = db.begin().await?;
            let patch = Patch {
                error_class: Some(category::code(err.class).into()),
                error_detail: Some(detail(&err.detail)),
                ..Patch::default()
            };
            executions::transition(
                &mut *tx,
                j.ws,
                e.id,
                j.token,
                &[Status::Running],
                Status::Queued,
                patch,
            )
            .await?;
            tx.commit().await?;
            Err(AppError::Internal(format!(
                "wf13 execute retry: {}",
                detail(&err.detail)
            )))
        }
    }
}

/// Attempt outcome + `api_result` event in its own transaction (create answered).
async fn settle_now(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: &str,
    ev: Value,
) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    settle(&mut tx, j, e, n, outcome, ev).await?;
    tx.commit().await?;
    Ok(())
}

async fn settle(
    tx: &mut sqlx::PgConnection,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: &str,
    ev: Value,
) -> Result<(), AppError> {
    executions::record_attempt_result(
        &mut *tx,
        j.ws,
        e.id,
        n,
        None,
        Some(outcome),
        Some(ev.clone()),
    )
    .await?;
    let at = EventRef {
        attempt_no: Some(n),
        ..e.at()
    };
    let mut payload = ev;
    payload["outcome"] = json!(outcome);
    events::record(&mut *tx, j.ws, at, "api_result", payload, Actor::System).await
}

/// Fenced `running → awaiting_reconciliation` + reconcile job; an open attempt is settled.
async fn awaiting(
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

/// The target refused (nothing created): auth/permission block, else `failed` + proposal failed.
async fn refused(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    err: &ProviderError,
) -> Result<Step, AppError> {
    let (to, reason) = match err.class {
        ErrorClass::Auth => (Status::Blocked, "connection_unauthorized"),
        ErrorClass::Permission => (Status::Blocked, "permission_denied"),
        _ => (Status::Failed, "validation_rejected"),
    };
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some(reason.into()),
        error_class: Some(category::code(err.class).into()),
        error_detail: Some(detail(&err.detail)),
        ..Patch::default()
    };
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        return Ok(Step::Done);
    }
    settle(&mut tx, j, e, n, "rejected", evidence(err)).await?;
    if to == Status::Failed {
        set_proposal(&mut *tx, j.ws, e.proposal_id, "failed", None).await?;
    }
    if category::permanent(err.class) {
        let c = category::classify(err.class, err.http_status, "");
        expectations::fail_for_execution(&mut tx, j.ws, e.id, c, category::code(err.class)).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Verified: execution `succeeded` (variance when not a draft or the untaxed total differs, SQL
/// compare), proposal `done` with the bill id, expectation met; one transaction.
async fn succeed(db: &PgPool, j: &Job, e: &Loaded, c: &Target, b: &Bill) -> Result<Step, AppError> {
    let same = sqlx::query_scalar!(
        r#"SELECT coalesce(p.amount = $3::text::numeric, false) AS "same!"
           FROM ic_bill_proposals p WHERE p.workspace_id = $1 AND p.id = $2"#,
        j.ws,
        e.proposal_id,
        b.untaxed.as_deref(),
    )
    .fetch_one(db)
    .await?;
    let target_ref = format!("{}:{}:{}:{}", c.provider(), e.conn, c.record(), b.id);
    let mut tx = db.begin().await?;
    let variance = !(same && b.draft);
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target_ref, variance).await? {
        return Ok(Step::Done);
    }
    set_proposal(&mut *tx, j.ws, e.proposal_id, "done", Some(&b.id)).await?;
    expectations::met_for_execution(&mut tx, j.ws, e.id, &b.id).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// One reconcile check (reads only). `Err` asks the rail for another check; after the last one a
/// human decides (allow one more attempt, or resolve by hand).
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&Target, &ProviderError>,
) -> Result<Step, AppError> {
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    let found = match c {
        Ok(c) => c.find(&e.correlation_id).await.map(|b| (c, b)),
        Err(err) => Err(err.clone()),
    };
    let p = match &found {
        Ok((_, Some(b))) => json!({"found": true, "target_id": b.id, "check_no": j.attempt}),
        Ok((_, None)) => json!({"found": false, "check_no": j.attempt}),
        Err(err) => {
            json!({"found": null, "error_class": category::code(err.class), "check_no": j.attempt})
        }
    };
    events::record(db, j.ws, e.at(), "reconcile_check", p, Actor::System).await?;
    match found {
        Ok((c, Some(b))) => succeed(db, j, &e, c, &b).await,
        _ if j.attempt >= j.max_attempts => Ok(Step::Done),
        _ => Err(AppError::Internal("wf13 reconcile: not found".into())),
    }
}
