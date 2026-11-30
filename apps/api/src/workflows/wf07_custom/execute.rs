//! `wf07_execute` / `wf07_reconcile`: the invoice step's NetSuite `salesOrder → invoice` transform
//! under the WF-01 at-most-once contract (W1): claim, pre-check, write intent + X4 expectation in
//! one transaction, one POST, read back by `externalId`. An unclear answer goes to reconcile,
//! which only reads; another POST needs a person's `allow_retry` grant. UNVERIFIED until L14:
//! `externalId` stored by the transform, `quantityBilled` meaning, behaviour with an invoice.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::read;
use crate::{
    error::AppError,
    integrations::{
        capability::{CreateOutcome, ErrorClass, ProviderError},
        connections,
        providers::{SinkClient, netsuite},
    },
    jobs::{
        kinds::{Ctx, WF07_EXECUTE, WF07_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        incidents::{self, IncidentRefs},
        recovery::{
            category::{classify, code},
            expectations,
        },
        wf01_purchase::{conn_ctx, execute::Job},
    },
};

const AMBIGUOUS: &str =
    "NetSuite did not answer clearly. Flow is checking whether the invoice was created.";

/// `wf07_execute` job (dedupe on the execution id, §11.5 R-22).
pub fn execute_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF07_EXECUTE)
    }
}

/// `wf07_reconcile` job.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf07_reconcile:{execution_id}")),
        max_attempts: 10,
        ..NewJob::new(WF07_RECONCILE)
    }
}

/// Execution + its run step, trigger order and pair.
#[derive(Debug)]
struct Loaded {
    id: Uuid,
    status: String,
    phase: String,
    correlation_id: String,
    remote_attempts: i16,
    approval_id: Uuid,
    run_id: Uuid,
    trigger_ref: String,
    pair_id: Uuid,
    pair_status: String,
    target_connection_id: Uuid,
    latest_no: Option<i16>,
    latest_outcome: Option<String>,
}

impl Loaded {
    fn at(&self) -> EventRef {
        EventRef {
            execution_id: Some(self.id),
            ..EventRef::default()
        }
    }

    /// NetSuite SO internal id from `netsuite:<connection>:salesOrder:<id>`.
    fn order(&self) -> Option<&str> {
        self.trigger_ref.strip_prefix(&format!(
            "netsuite:{}:salesOrder:",
            self.target_connection_id
        ))
    }
}

async fn load(db: &PgPool, ws: Uuid, id: Uuid) -> Result<Option<Loaded>, AppError> {
    Ok(sqlx::query_as!(
        Loaded,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.remote_attempts,
                  e.approval_request_id AS approval_id, r.id AS run_id, r.trigger_ref,
                  p.id AS pair_id, p.status AS pair_status, p.target_connection_id,
                  a.attempt_no AS "latest_no?", a.outcome AS "latest_outcome?"
           FROM workflow_executions e
           JOIN workflow_run_steps s ON s.workspace_id = e.workspace_id AND s.execution_id = e.id
           JOIN workflow_runs r ON r.workspace_id = s.workspace_id AND r.id = s.run_id
           JOIN approval_requests q ON q.workspace_id = e.workspace_id AND q.id = e.approval_request_id
           JOIN integration_pairs p ON p.workspace_id = q.workspace_id AND p.id = q.pair_id
           LEFT JOIN LATERAL (SELECT x.attempt_no, x.outcome FROM workflow_execution_attempts x
                              WHERE x.workspace_id = e.workspace_id AND x.execution_id = e.id
                              ORDER BY x.attempt_no DESC LIMIT 1) a ON true
           WHERE e.workspace_id = $1 AND e.id = $2"#,
        ws,
        id,
    )
    .fetch_optional(db)
    .await?)
}

async fn client(
    ctx: &Ctx,
    ws: Uuid,
    conn: Uuid,
) -> Result<Result<netsuite::Client, ProviderError>, AppError> {
    let row = connections::load(&ctx.db, ws, conn).await?;
    Ok(match SinkClient::for_connection(&conn_ctx(ctx)?, &row) {
        Ok(SinkClient::NetSuite(c)) => Ok(c),
        Ok(_) => Err(ProviderError {
            class: ErrorClass::Validation,
            detail: "Invoicing needs a live NetSuite connection.".into(),
            code: None,
            http_status: None,
        }),
        Err(e) => Err(e),
    })
}

/// `wf07_execute` entry.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    let c = client(ctx, j.ws, e.target_connection_id).await?;
    execute(&ctx.db, &j, c.as_ref()).await
}

/// `wf07_reconcile` entry.
pub async fn run_reconcile(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let j = Job::of(job)?;
    let Some(e) = load(&ctx.db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    let c = client(ctx, j.ws, e.target_connection_id).await?;
    reconcile(&ctx.db, &j, c.as_ref()).await
}

/// Claim a queued row, or take over a running one whose owner lease is dead.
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

/// Fenced `running → to` with a reason; `awaiting_reconciliation` also queues reconcile.
async fn leave(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    to: Status,
    reason: Option<&str>,
    err: Option<&ProviderError>,
) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: reason.map(str::to_owned),
        error_class: err.map(|x| code(x.class).to_owned()),
        error_detail: err.map(|x| x.detail.chars().take(1000).collect()),
        ..Patch::default()
    };
    if !executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await?
    {
        return Ok(Step::Done);
    }
    if to == Status::AwaitingReconciliation {
        jobs::enqueue(&mut tx, &reconcile_job(j.ws, e.id)).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// One execute run. Testable with a fake client.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&netsuite::Client, &ProviderError>,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    // W1: a write may be in flight or done; never POST again here.
    if e.phase != "prechecking" || (e.latest_no.is_some() && e.latest_outcome.is_none()) {
        return leave(db, j, &e, Status::AwaitingReconciliation, None, None).await;
    }
    if e.pair_status != "active" {
        return leave(db, j, &e, Status::Blocked, Some("pair_paused"), None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => {
            return leave(
                db,
                j,
                &e,
                Status::Blocked,
                Some("connection_inactive"),
                Some(err),
            )
            .await;
        }
    };
    let Some(order) = e.order().map(str::to_owned) else {
        return leave(db, j, &e, Status::Failed, Some("no_sales_order"), None).await;
    };
    // Pre-check: an invoiced SO gets no second invoice (R2-N7 Advanced Shipping off).
    let lines = match read::ns_order(c, &order).await {
        Ok(body) => read::ns_lines(db, &body).await?,
        Err(err) if matches!(err.class, ErrorClass::Transient | ErrorClass::Ambiguous) => {
            return Err(AppError::Internal(format!(
                "wf07 pre-check: {}",
                err.detail
            )));
        }
        Err(err) => {
            return leave(
                db,
                j,
                &e,
                Status::Blocked,
                Some("precheck_failed"),
                Some(&err),
            )
            .await;
        }
    };
    if lines.billed && e.remote_attempts == 0 {
        return leave(db, j, &e, Status::Cancelled, Some("invoice_exists"), None).await;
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
            return leave(db, j, &e, Status::AwaitingReconciliation, None, None).await;
        };
        let watch = expectations::New {
            workflow_key: super::WORKFLOW_KEY,
            correlation_id: &e.correlation_id,
            execution_id: Some(e.id),
            source_ref: &e.trigger_ref,
            target_kind: "invoice",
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
        tx.commit().await?;
        n
    };
    {
        let mut tx = db.begin().await?;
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
            return Ok(Step::Done); // lost ownership before sending: no POST
        }
        executions::record_attempt_result(
            &mut *tx,
            j.ws,
            e.id,
            attempt,
            Some(chrono::Utc::now()),
            None,
            None,
        )
        .await?;
        let at = EventRef {
            attempt_no: Some(attempt),
            ..e.at()
        };
        let req = json!({"attempt_no": attempt, "method": "POST", "record": "salesOrder", "transform": "invoice"});
        events::record(&mut *tx, j.ws, at, "api_request", req, Actor::System).await?;
        tx.commit().await?;
    }
    let body = json!({"externalId": e.correlation_id});
    let outcome = c.transform("salesOrder", &order, "invoice", &body).await;
    settle(db, j, &e, attempt, outcome).await
}

/// Record the POST's outcome and move the execution.
async fn settle(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: CreateOutcome,
) -> Result<Step, AppError> {
    let (word, to, err, target) = match outcome {
        CreateOutcome::Created { id, .. } => ("created", None, None, Some(id)),
        CreateOutcome::Ambiguous(err) => (
            "ambiguous",
            Some(Status::AwaitingReconciliation),
            Some(err),
            None,
        ),
        CreateOutcome::Conflict(err) => (
            "conflict",
            Some(Status::AwaitingReconciliation),
            Some(err),
            None,
        ),
        CreateOutcome::Rejected(err) => {
            let w = if err.http_status.is_some() {
                "rejected"
            } else {
                "not_sent"
            };
            (w, Some(Status::Failed), Some(err), None)
        }
    };
    let ev = json!({"outcome": word, "target_id": target, "http_status": err.as_ref().and_then(|x| x.http_status)});
    let mut tx = db.begin().await?;
    executions::record_attempt_result(&mut *tx, j.ws, e.id, n, None, Some(word), Some(ev.clone()))
        .await?;
    let at = EventRef {
        attempt_no: Some(n),
        ..e.at()
    };
    events::record(&mut *tx, j.ws, at, "api_result", ev, Actor::System).await?;
    if let Some(id) = target {
        let target_ref = format!("netsuite:{}:invoice:{id}", e.target_connection_id);
        if executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target_ref, false).await? {
            expectations::met_for_execution(&mut tx, j.ws, e.id, &id).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    }
    let (Some(to), Some(err)) = (to, err) else {
        tx.commit().await?;
        return Ok(Step::Done);
    };
    let patch = Patch {
        reason: (to == Status::Failed).then(|| "write_rejected".to_owned()),
        error_class: Some(
            if word == "ambiguous" {
                "ambiguous"
            } else {
                code(err.class)
            }
            .to_owned(),
        ),
        error_detail: Some(if word == "ambiguous" {
            AMBIGUOUS.to_owned()
        } else {
            err.detail.chars().take(1000).collect()
        }),
        ..Patch::default()
    };
    if executions::transition(&mut *tx, j.ws, e.id, j.token, &[Status::Running], to, patch).await? {
        if to == Status::AwaitingReconciliation {
            jobs::enqueue(&mut tx, &reconcile_job(j.ws, e.id)).await?;
        } else {
            let c = classify(err.class, err.http_status, &err.detail);
            expectations::fail_for_execution(&mut tx, j.ws, e.id, c, code(err.class)).await?;
        }
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Invoices carrying the execution's correlation id (N2 `q=externalId IS`). A miss proves
/// nothing (facts N2): reconcile retries with backoff and then leaves it to a person.
pub async fn lookup(c: &netsuite::Client, eid: &str) -> Result<Vec<String>, ProviderError> {
    let found = match c
        .record(&format!("invoice?q=externalId%20IS%20%22{eid}%22"))
        .await
    {
        Ok(v) => v,
        Err(e) if e.class == ErrorClass::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    Ok(found["items"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|i| match &i["id"] {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .collect())
}

/// One reconcile check. Never POSTs. `Err` asks the rail to check again later.
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&netsuite::Client, &ProviderError>,
) -> Result<Step, AppError> {
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    let c = c.map_err(|err| AppError::Internal(err.detail.clone()))?;
    let hits = lookup(c, &e.correlation_id)
        .await
        .map_err(|err| AppError::Internal(format!("wf07 reconcile: {}", err.detail)))?;
    let mut tx = db.begin().await?;
    match hits.as_slice() {
        [] if j.attempt < j.max_attempts => {
            return Err(AppError::Internal(
                "wf07 reconcile: invoice not found yet".into(),
            ));
        }
        [] => {} // checks spent: stays awaiting for a person (retry grant or close)
        [one] => {
            let target_ref = format!("netsuite:{}:invoice:{one}", e.target_connection_id);
            if executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target_ref, false)
                .await?
            {
                expectations::met_for_execution(&mut tx, j.ws, e.id, one).await?;
            }
        }
        many => {
            let refs = IncidentRefs {
                pair_id: Some(e.pair_id),
                connection_id: Some(e.target_connection_id),
                approval_request_id: Some(e.approval_id),
                execution_id: Some(e.id),
            };
            let detail = json!({"run_id": e.run_id, "invoice_ids": many});
            incidents::open(
                &mut tx,
                j.ws,
                "duplicate_obligation_risk",
                &e.trigger_ref,
                refs,
                detail,
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// The execution's NetSuite read-back for the WF-03 sweep: the invoice id, or none.
pub async fn readback(
    c: &netsuite::Client,
    correlation_id: &str,
) -> Result<Option<String>, ProviderError> {
    let hits = lookup(c, correlation_id).await?;
    match hits.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        many => Err(ProviderError {
            class: ErrorClass::Conflict,
            detail: format!(
                "{} invoices share external id {correlation_id}.",
                many.len()
            ),
            code: None,
            http_status: None,
        }),
    }
}
