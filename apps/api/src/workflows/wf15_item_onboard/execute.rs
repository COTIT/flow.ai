//! `wf15_execute` / `wf15_reconcile` (contracts §16.10, §16.12): one per target execution, the
//! WF-01 execution contract reused. Claim or take over, W1 gate, pre-checks, cheap existence guard
//! (an existing code is linked, no create), write intent (attempt row + X4 expectation) committed
//! before the one create, fenced outcome, read-back verify, then Y2 links and pair mappings in the
//! success transaction. Sayla Office creates in the same transaction as the success (never
//! ambiguous). Reconcile only reads; a miss is never proof of absence.

use serde_json::{Value, json};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    erp::{Client, Item, NewItem},
    repo,
};
use crate::{
    error::AppError,
    integrations::{
        capability::{CreateOutcome, ErrorClass, ProviderError},
        connections,
    },
    jobs::{
        kinds::{Ctx, WF15_EXECUTE, WF15_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    modules::{
        permissions::port::{Actor as PortActor, PortError},
        products::port as products,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        recovery::{category, expectations},
        wf01_purchase::{conn_ctx, execute::Job},
        wf06_replenish::execute::{approver_holds_as, conn_reason},
    },
};

const OWNER_LOST: &str =
    "A run stopped while creating the item. Sayla is checking whether the ERP created it.";
const AMBIGUOUS: &str =
    "The ERP did not answer in time. Sayla is checking whether the item was created.";
const DIFFERS: &str = "The ERP answered with an item whose code differs. Sayla is checking the ERP before anything else happens.";

/// `wf15_execute` job: dedupe on the execution id (contracts §16.12).
pub fn job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF15_EXECUTE)
    }
}

/// `wf15_reconcile` job.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf15_reconcile:{execution_id}")),
        max_attempts: 10,
        ..NewJob::new(WF15_RECONCILE)
    }
}

/// Execution + its request, target, entity and newest attempt.
pub struct Loaded {
    pub id: Uuid,
    pub status: String,
    pub phase: String,
    pub correlation_id: String,
    pub remote_attempts: i16,
    pub decided_by: Option<Uuid>,
    pub required_permission: Option<String>,
    pub fields: Value,
    pub entity_status: String,
    pub scope_ref: String,
    pub conn: Uuid,
    pub provider: String,
    pub conn_status: String,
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

    fn text(&self, k: &str) -> Option<String> {
        self.fields[k]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    fn item(&self) -> NewItem {
        NewItem {
            name: self.text("name").unwrap_or_default(),
            code: self.text("code").unwrap_or_default(),
            uom: self.text("uom"),
            category: self.text("category"),
            tax: self.text("tax"),
            scope: self.scope_ref.clone(),
            correlation_id: self.correlation_id.clone(),
        }
    }

    fn target_ref(&self, id: &str) -> String {
        format!("{}:{}:item:{id}", self.provider, self.conn)
    }
}

/// Load execution `id` of `ws`; None when gone or not WF-15.
pub async fn load(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Loaded>, AppError> {
    Ok(sqlx::query_as!(
        Loaded,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.remote_attempts,
                  r.decided_by, r.required_permission, t.fields,
                  g.status AS entity_status, g.scope_ref, g.connection_id AS conn, c.provider,
                  c.status AS conn_status,
                  a.attempt_no AS "latest_no?", a.outcome AS "latest_outcome?"
           FROM workflow_executions e
           JOIN approval_requests r ON r.workspace_id = e.workspace_id AND r.id = e.approval_request_id
           JOIN item_proposal_targets t ON t.workspace_id = e.workspace_id AND t.execution_id = e.id
           JOIN group_entities g ON g.workspace_id = e.workspace_id AND g.id = e.target_entity_id
           JOIN integration_connections c ON c.workspace_id = g.workspace_id AND c.id = g.connection_id
           LEFT JOIN LATERAL (SELECT x.attempt_no, x.outcome FROM workflow_execution_attempts x
                              WHERE x.workspace_id = e.workspace_id AND x.execution_id = e.id
                              ORDER BY x.attempt_no DESC LIMIT 1) a ON true
           WHERE e.workspace_id = $1 AND e.id = $2 AND e.workflow_key = 'wf15_item_onboard'"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

fn detail(text: &str) -> String {
    text.chars().take(1000).collect()
}

async fn client(ctx: &Ctx, j: &Job) -> Result<Option<Result<Client, ProviderError>>, AppError> {
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(None);
    };
    Ok(Some(Client::load(&conn_ctx(ctx)?, j.ws, e.conn).await?))
}

/// Job entry.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    match client(ctx, &j).await? {
        Some(c) => execute(&ctx.db, &j, c.as_ref().map_err(Clone::clone)).await,
        None => Ok(Step::Done),
    }
}

/// Reconcile job entry.
pub async fn run_reconcile(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    match client(ctx, &j).await? {
        Some(c) => reconcile(&ctx.db, &j, c.as_ref().map_err(Clone::clone)).await,
        None => Ok(Step::Done),
    }
}

/// Roll the proposal up after whatever this run did, then answer the rail.
async fn settled(db: &PgPool, j: &Job, step: Result<Step, AppError>) -> Result<Step, AppError> {
    let mut conn = db.acquire().await?;
    repo::sync_for_execution(&mut conn, j.ws, j.execution_id).await?;
    step
}

/// Claim a queued row, or take over a running one whose owner lease is dead (P-2).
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

/// One execute run. Testable with the fake ERPs.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&Client, ProviderError>,
) -> Result<Step, AppError> {
    let step = run_once(db, j, c).await;
    settled(db, j, step).await
}

async fn run_once(
    db: &PgPool,
    j: &Job,
    c: Result<&Client, ProviderError>,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    // W1: a create may be in flight or done; never send again, reconcile.
    if e.phase != "prechecking" || (e.latest_no.is_some() && e.latest_outcome.is_none()) {
        return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
    }
    if e.entity_status != "active" {
        return block(db, j, &e, "entity_paused", None, None).await;
    }
    if let Some(reason) = conn_reason(&e.conn_status) {
        return block(db, j, &e, reason, None, None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => {
            let class = Some(category::code(err.class));
            return block(db, j, &e, "connection_inactive", class, Some(err.detail)).await;
        }
    };
    let Some(approver) = e.decided_by else {
        return block(db, j, &e, "approver_revoked", None, None).await;
    };
    if !approver_holds_as(db, j.ws, approver, e.required_permission.as_deref()).await? {
        return block(db, j, &e, "approver_revoked", None, None).await;
    }
    let item = e.item();
    if let Client::Office(_) = c {
        return office(db, j, &e, &item, approver).await;
    }
    // Existence guard: a code already in the ERP is linked, never created again.
    match c.find(&item.code, Some(&item.correlation_id)).await {
        Ok(Some(found)) => {
            return succeed(db, j, &e, &found, e.remote_attempts == 0, approver).await;
        }
        Ok(None) => {}
        Err(err) => return provider_fail(db, j, &e, err).await,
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
            source_ref: &format!("wf15:{}", e.id),
            target_kind: "item",
            target_external_id: &item.code,
        };
        expectations::register(&mut tx, j.ws, &watch).await?;
        let at = EventRef {
            attempt_no: Some(n),
            ..e.at()
        };
        let p = json!({"attempt_no": n, "code": item.code});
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
        let p =
            json!({"attempt_no": attempt, "method": "create", "record": "item", "erp": c.name()});
        events::record(&mut *tx, j.ws, at, "api_request", p, Actor::System).await?;
        tx.commit().await?;
    }
    let outcome = c.create(&item).await;
    after_create(db, j, &e, attempt, outcome, c, &item, approver).await
}

#[allow(clippy::too_many_arguments)]
async fn after_create(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: CreateOutcome,
    c: &Client,
    item: &NewItem,
    approver: Uuid,
) -> Result<Step, AppError> {
    let err = match outcome {
        CreateOutcome::Created { id, .. } => {
            let ev = json!({"http_status": 200, "target_id": id});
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
                return stale(db, j, e, n, ev).await;
            }
            settle(&mut tx, j, e, n, "created", ev).await?;
            tx.commit().await?;
            return match c.read(&id).await {
                Ok(read) if read.code == item.code => {
                    succeed(db, j, e, &read, false, approver).await
                }
                Ok(_) => awaiting(db, j, e, "conflict", DIFFERS, None).await,
                Err(err) => awaiting(db, j, e, category::code(err.class), &err.detail, None).await,
            };
        }
        // A duplicate: the code exists now (ours or someone's); reconcile finds and links it.
        CreateOutcome::Conflict(err) => {
            let at = Some((n, "conflict", evidence(&err)));
            return awaiting(db, j, e, "conflict", &err.detail, at).await;
        }
        CreateOutcome::Ambiguous(err) => {
            let at = Some((n, "ambiguous", evidence(&err)));
            return awaiting(db, j, e, "ambiguous", AMBIGUOUS, at).await;
        }
        CreateOutcome::Rejected(err) => err,
    };
    let (to, reason) = match err.class {
        ErrorClass::Auth => {
            connections::mark(db, j.ws, e.conn, "unauthorized", Some("auth_failed")).await?;
            (Status::Blocked, "connection_unauthorized")
        }
        ErrorClass::Permission => {
            connections::mark(db, j.ws, e.conn, "degraded", Some("permission_denied")).await?;
            (Status::Blocked, "permission_denied")
        }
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
        drop(tx);
        return stale(db, j, e, n, evidence(&err)).await;
    }
    settle(&mut tx, j, e, n, "rejected", evidence(&err)).await?;
    if category::permanent(err.class) {
        let cl = category::classify(err.class, err.http_status, &err.detail);
        expectations::fail_for_execution(&mut tx, j.ws, e.id, cl, category::code(err.class))
            .await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Sayla Office: find or create the product and finish in one transaction.
async fn office(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    item: &NewItem,
    approver: Uuid,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let found = products::find_by_code(&mut tx, j.ws, &item.code)
        .await
        .map_err(|e| AppError::Internal(format!("wf15 office find: {e:?}")))?;
    let (id, linked) = match found.as_slice() {
        [one] => (one.id, true),
        [] => {
            let actor = PortActor {
                user_id: approver,
                execution_id: Some(e.id),
            };
            let made = products::create_in(
                &mut tx,
                j.ws,
                &actor,
                &item.name,
                &item.code,
                item.uom.as_deref(),
            )
            .await;
            match made {
                Ok(id) => (id, false),
                Err(PortError::Forbidden) => {
                    drop(tx);
                    return block(db, j, e, "approver_revoked", None, None).await;
                }
                Err(err) => {
                    drop(tx);
                    let text = match err {
                        PortError::Invalid(fields) => {
                            fields.into_values().flatten().collect::<Vec<_>>().join(" ")
                        }
                        other => format!("{other:?}"),
                    };
                    return fail(db, j, e, &text).await;
                }
            }
        }
        _ => {
            drop(tx);
            let err = super::erp::ambiguous_code("Sayla Office", &item.code);
            return fail(db, j, e, &err.detail).await;
        }
    };
    let id = id.to_string();
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &e.target_ref(&id), false)
        .await?
    {
        return Ok(Step::Done); // lost ownership: the rollback leaves no product behind
    }
    repo::record_item(&mut tx, j.ws, e.id, &id, linked, approver).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Fenced `running → failed(validation_rejected)` before any remote attempt.
async fn fail(db: &PgPool, j: &Job, e: &Loaded, text: &str) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some("validation_rejected".into()),
        error_class: Some("validation".into()),
        error_detail: Some(detail(text)),
        ..Patch::default()
    };
    executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        &[Status::Running],
        Status::Failed,
        patch,
    )
    .await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// `succeeded` (from running, fenced, or awaiting_reconciliation) + target `done` / `linked` +
/// Y2 link + pair mappings + the expectation `met`, one transaction.
async fn succeed(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    item: &Item,
    linked: bool,
    approver: Uuid,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let target = e.target_ref(&item.id);
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target, false).await? {
        return Ok(Step::Done);
    }
    repo::record_item(&mut tx, j.ws, e.id, &item.id, linked, approver).await?;
    expectations::met_for_execution(&mut tx, j.ws, e.id, &item.id).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Fenced `running → blocked(reason)` before any write intent, with a `precheck_failed` event.
async fn block(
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

/// Pre-write read failure: Auth/Permission block and mark the connection; else back off, and
/// after the last job attempt `failed(attempts_exhausted)`.
async fn provider_fail(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    err: ProviderError,
) -> Result<Step, AppError> {
    let class = Some(category::code(err.class));
    match err.class {
        ErrorClass::Auth => {
            connections::mark(db, j.ws, e.conn, "unauthorized", Some("auth_failed")).await?;
            return block(db, j, e, "connection_unauthorized", class, Some(err.detail)).await;
        }
        ErrorClass::Permission => {
            connections::mark(db, j.ws, e.conn, "degraded", Some("permission_denied")).await?;
            return block(db, j, e, "permission_denied", class, Some(err.detail)).await;
        }
        _ => {}
    }
    let last = j.attempt >= j.max_attempts;
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: last.then(|| "attempts_exhausted".to_owned()),
        error_class: class.map(str::to_owned),
        error_detail: Some(detail(&err.detail)),
        ..Patch::default()
    };
    let to = if last { Status::Failed } else { Status::Queued };
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        return Ok(Step::Done);
    }
    tx.commit().await?;
    if last {
        return Ok(Step::Done);
    }
    Err(AppError::Internal(format!(
        "wf15 execute retry: {}",
        detail(&err.detail)
    )))
}

/// Fenced `running → awaiting_reconciliation` + reconcile job; an open attempt is settled with
/// `attempt`'s outcome, or `ambiguous` (§3.4).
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
async fn settle(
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
async fn stale(db: &PgPool, j: &Job, e: &Loaded, n: i16, ev: Value) -> Result<Step, AppError> {
    let at = EventRef {
        attempt_no: Some(n),
        ..e.at()
    };
    events::record(db, j.ws, at, "stale_worker_result", ev, Actor::System).await?;
    Ok(Step::Done)
}

fn evidence(err: &ProviderError) -> Value {
    json!({"http_status": err.http_status, "error_code": err.code})
}

/// One reconcile check (reads only). `Err` asks the rail for another check with backoff; after
/// the last one a person decides (allow one more attempt, or close by hand).
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&Client, ProviderError>,
) -> Result<Step, AppError> {
    let step = reconcile_once(db, j, c).await;
    settled(db, j, step).await
}

async fn reconcile_once(
    db: &PgPool,
    j: &Job,
    c: Result<&Client, ProviderError>,
) -> Result<Step, AppError> {
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    let Some(approver) = e.decided_by else {
        return Ok(Step::Done);
    };
    let item = e.item();
    let found = match c {
        Ok(c) => c.find(&item.code, Some(&item.correlation_id)).await,
        Err(err) => Err(err),
    };
    let p = match &found {
        Ok(Some(i)) => json!({"found": true, "target_id": i.id, "check_no": j.attempt}),
        Ok(None) => json!({"found": false, "check_no": j.attempt}),
        Err(err) => {
            json!({"found": null, "error_class": category::code(err.class), "check_no": j.attempt})
        }
    };
    events::record(db, j.ws, e.at(), "reconcile_check", p, Actor::System).await?;
    match found {
        Ok(Some(i)) => succeed(db, j, &e, &i, false, approver).await,
        _ if j.attempt >= j.max_attempts => Ok(Step::Done),
        _ => Err(AppError::Internal("wf15 reconcile: not found".into())),
    }
}
