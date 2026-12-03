//! `wf22_execute` / `wf22_reconcile` (contracts §16.10, §16.12): one per step execution, the
//! WF-01 execution contract reused. Claim or take over, W1 gate, pre-checks, existence guard (a
//! document already carrying the correlation id is linked, no create), write intent (attempt row
//! and X4 expectation) committed before the one create, fenced outcome, read-back verify. The
//! return receipt counts as verified only when the ERP shows it booked in with the approved
//! quantity (SQL compare); until then the execution waits in `awaiting_reconciliation` and
//! reconcile keeps reading. Its success transaction inserts the credit note's execution and job:
//! the only place a credit note can start (D-W20). Reconcile only reads; a miss is never proof of
//! absence.

use serde_json::{Value, json};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    dto::ReturnLine,
    erp::{self, CREDIT, Doc, DocLine, NewDoc},
    repo,
};
use crate::{
    error::AppError,
    integrations::{
        capability::{CreateOutcome, ErrorClass, ProviderError},
        connections,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF22_EXECUTE, WF22_RECONCILE},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        fanout,
        recovery::{category, expectations},
        wf01_purchase::{conn_ctx, execute::Job},
        wf06_replenish::execute::{approver_holds_as, conn_reason},
        wf11_customer_view::read::blank,
        wf15_item_onboard::erp::Client,
    },
};

const OWNER_LOST: &str =
    "A run stopped while writing the return. Sayla is checking whether the ERP holds it.";
const AMBIGUOUS: &str =
    "The ERP did not answer in time. Sayla is checking whether the return document was created.";
const DIFFERS: &str = "The ERP answered with another document than the one found by its reference. Sayla is checking the ERP before anything else happens.";
const NOT_FOUND_YET: &str = "The ERP made the document but does not list it under its reference yet. Sayla is checking again.";
const NOT_RECEIVED: &str = "The return receipt is in the stock ERP and waits to be booked in there. Sayla makes the credit note once the goods are received.";
const QTY_DIFFERS: &str = "The return receipt in the ERP holds a different quantity than was approved. Check it in the ERP.";
const NO_GOODS: &str = "The return receipt is not verified, so no credit note is made.";

/// `wf22_execute` job: dedupe on the execution id (contracts §16.12).
pub fn job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(execution_id.to_string()),
        max_attempts: 5,
        ..NewJob::new(WF22_EXECUTE)
    }
}

/// `wf22_reconcile` job. 100 checks (hourly once backed off, about four days): a return receipt
/// waits here for the warehouse to book the goods in.
pub fn reconcile_job(ws: Uuid, execution_id: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"execution_id": execution_id}),
        dedupe_key: Some(format!("wf22_reconcile:{execution_id}")),
        max_attempts: 100,
        ..NewJob::new(WF22_RECONCILE)
    }
}

/// Execution + its request, step, proposal, entity and newest attempt.
pub struct Loaded {
    pub id: Uuid,
    pub status: String,
    pub phase: String,
    pub correlation_id: String,
    pub remote_attempts: i16,
    pub step: String,
    pub decided_by: Option<Uuid>,
    pub required_permission: Option<String>,
    pub proposal_id: Uuid,
    pub lines: Value,
    pub invoice_ext_id: String,
    pub invoice_label: String,
    pub customer_ext_id: String,
    pub stock_partner_ext_id: Option<String>,
    pub currency_ref: String,
    /// The receipt step of the same proposal is `done` or `linked` (always true for the receipt).
    pub receipt_ok: bool,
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

    fn credit(&self) -> bool {
        self.step == CREDIT
    }

    /// The document this step writes; `Err` (readable) when the proposal lacks an id it needs.
    fn doc(&self) -> Result<NewDoc, String> {
        let credit = self.credit();
        let lines: Vec<ReturnLine> =
            serde_json::from_value(self.lines.clone()).map_err(|e| e.to_string())?;
        let partner = if credit {
            Some(self.customer_ext_id.clone())
        } else {
            self.stock_partner_ext_id.clone()
        }
        .ok_or("The selling entity is not set up as a partner in the stock ERP.")?;
        let lines = lines
            .into_iter()
            .map(|l| {
                let item = if credit {
                    l.item.source_id
                } else {
                    l.item.target_id
                };
                Ok(DocLine {
                    invoice_line: l.invoice_line_ext_id,
                    item: item.ok_or("An item is not linked to the stock ERP.")?,
                    uom: l.uom,
                    qty: l.qty,
                    price_unit: l.price_unit.unwrap_or_else(|| "0".into()),
                })
            })
            .collect::<Result<_, &str>>()?;
        Ok(NewDoc {
            credit,
            correlation_id: self.correlation_id.clone(),
            scope: self.scope_ref.clone(),
            partner,
            currency: self.currency_ref.clone(),
            invoice: self.invoice_ext_id.clone(),
            invoice_label: self.invoice_label.clone(),
            lines,
        })
    }

    fn record(&self) -> &'static str {
        erp::record(&self.provider, self.credit())
    }

    fn target_ref(&self, id: &str) -> String {
        format!("{}:{}:{}:{id}", self.provider, self.conn, self.record())
    }
}

/// Load execution `id` of `ws`; None when gone or not WF-22.
pub async fn load(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<Option<Loaded>, AppError> {
    Ok(sqlx::query_as!(
        Loaded,
        r#"SELECT e.id, e.status, e.phase, e.correlation_id, e.remote_attempts, s.step,
                  r.decided_by, r.required_permission, p.id AS proposal_id, p.lines,
                  p.invoice_ext_id, p.invoice_label, p.customer_ext_id, p.stock_partner_ext_id,
                  p.currency_ref,
                  (s.step = 'return_receipt' OR EXISTS (
                       SELECT 1 FROM return_proposal_steps x
                       WHERE x.workspace_id = s.workspace_id AND x.proposal_id = s.proposal_id
                         AND x.step = 'return_receipt' AND x.status IN ('done', 'linked'))) AS "receipt_ok!",
                  g.status AS entity_status, g.scope_ref, g.connection_id AS conn, c.provider,
                  c.status AS conn_status,
                  a.attempt_no AS "latest_no?", a.outcome AS "latest_outcome?"
           FROM workflow_executions e
           JOIN approval_requests r ON r.workspace_id = e.workspace_id AND r.id = e.approval_request_id
           JOIN return_proposal_steps s ON s.workspace_id = e.workspace_id AND s.execution_id = e.id
           JOIN return_proposals p ON p.workspace_id = s.workspace_id AND p.id = s.proposal_id
           JOIN group_entities g ON g.workspace_id = e.workspace_id AND g.id = e.target_entity_id
           JOIN integration_connections c ON c.workspace_id = g.workspace_id AND c.id = g.connection_id
           LEFT JOIN LATERAL (SELECT x.attempt_no, x.outcome FROM workflow_execution_attempts x
                              WHERE x.workspace_id = e.workspace_id AND x.execution_id = e.id
                              ORDER BY x.attempt_no DESC LIMIT 1) a ON true
           WHERE e.workspace_id = $1 AND e.id = $2 AND e.workflow_key = 'wf22_return'"#,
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
    let p = json!({"job_attempt": j.attempt});
    events::record(&mut *tx, j.ws, at, how, p, Actor::System).await?;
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
    // D-W20, second lock: a credit note never runs without its verified receipt.
    if !e.receipt_ok {
        return block(
            db,
            j,
            &e,
            "receipt_not_verified",
            None,
            Some(NO_GOODS.into()),
        )
        .await;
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
    let doc = match e.doc() {
        Ok(d) => d,
        Err(text) => return fail(db, j, &e, &text).await,
    };
    // Existence guard: a document already carrying the correlation id is linked, never made again.
    match erp::find(c, doc.credit, &doc.correlation_id).await {
        Ok(Some(found)) => return verified(db, j, &e, &found, e.remote_attempts == 0).await,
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
            source_ref: &format!("wf22:{}", e.proposal_id),
            target_kind: e.record(),
            target_external_id: &e.correlation_id,
        };
        expectations::register(&mut tx, j.ws, &watch).await?;
        let at = EventRef {
            attempt_no: Some(n),
            ..e.at()
        };
        let p = json!({"attempt_no": n, "step": e.step});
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
        let p = json!({"attempt_no": attempt, "method": "create", "record": e.record(),
                       "erp": c.name()});
        events::record(&mut *tx, j.ws, at, "api_request", p, Actor::System).await?;
        tx.commit().await?;
    }
    let outcome = erp::create(c, &doc).await;
    after_create(db, j, &e, attempt, outcome, c, &doc).await
}

async fn after_create(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    outcome: CreateOutcome,
    c: &Client,
    doc: &NewDoc,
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
            return match erp::find(c, doc.credit, &doc.correlation_id).await {
                Ok(Some(read)) if read.id == id => verified(db, j, e, &read, false).await,
                Ok(Some(_)) => awaiting(db, j, e, "conflict", DIFFERS, None).await,
                Ok(None) => awaiting(db, j, e, "transient", NOT_FOUND_YET, None).await,
                Err(err) => awaiting(db, j, e, category::code(err.class), &err.detail, None).await,
            };
        }
        // A duplicate: the document exists now (ours); reconcile finds and links it.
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

/// What a read-back document proves.
enum Verdict {
    /// Verified; `variance` when a credit note's untaxed total differs from the approved amount.
    Good { variance: bool },
    /// Not verified yet: error class and text for the waiting execution.
    Wait(&'static str, &'static str),
}

/// Judge a read-back document (numbers compared in SQL). Receipt: the quantity must equal the
/// approved one when the ERP read gives quantities, and the goods must be booked in.
async fn judge(db: &PgPool, j: &Job, e: &Loaded, d: &Doc) -> Result<Verdict, AppError> {
    let number = |s: &String| s.parse::<rust_decimal::Decimal>().is_ok();
    // Text the ERP sent that is no plain number is left out of the compare, never guessed.
    let qtys: &[String] = if d.qtys.iter().all(number) {
        &d.qtys
    } else {
        &[]
    };
    let untaxed = d.untaxed.as_ref().filter(|s| number(s));
    let (qty, amount) =
        repo::matches(db, j.ws, e.proposal_id, qtys, untaxed.map(String::as_str)).await?;
    Ok(if e.credit() {
        Verdict::Good {
            variance: amount != Some(true),
        }
    } else if qty == Some(false) {
        Verdict::Wait("conflict", QTY_DIFFERS)
    } else if !d.received {
        Verdict::Wait("transient", NOT_RECEIVED)
    } else {
        Verdict::Good { variance: false }
    })
}

/// A document found for a running execution: succeed, or wait for it to become verifiable.
async fn verified(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    d: &Doc,
    linked: bool,
) -> Result<Step, AppError> {
    match judge(db, j, e, d).await? {
        Verdict::Good { variance } => succeed(db, j, e, d, linked, variance).await,
        Verdict::Wait(class, text) => awaiting(db, j, e, class, text, None).await,
    }
}

/// The verified document as a `return_doc` snapshot record (contracts §16.3).
async fn keep(db: &PgPool, j: &Job, e: &Loaded, d: &Doc) -> Result<(), AppError> {
    let run = snapshot::start_run(db, j.ws, e.conn, WORKFLOW_KEY).await?;
    let mut r = blank("return_doc", d.id.clone());
    r.parent_ext_id = Some(e.invoice_ext_id.clone());
    r.amount = d.untaxed.as_ref().and_then(|s| s.parse().ok());
    r.state = Some(if d.received { "received" } else { "open" }.into());
    r.raw = json!({"step": e.step, "qtys": d.qtys});
    snapshot::insert_records(db, j.ws, run, chrono::Utc::now(), &[r]).await?;
    snapshot::finish(db, j.ws, run, 1, 1, End::Succeeded).await?;
    Ok(())
}

/// `succeeded` (from running, fenced, or awaiting_reconciliation) + step `done` / `linked` + the
/// expectation `met`, one transaction. For the receipt the same transaction inserts the credit
/// note's execution, starts its step and enqueues its job (D-W20); nothing does when the credit
/// step is no longer waiting (skipped after a failed receipt).
async fn succeed(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    d: &Doc,
    linked: bool,
    variance: bool,
) -> Result<Step, AppError> {
    keep(db, j, e, d).await?;
    let mut tx = db.begin().await?;
    let target = e.target_ref(&d.id);
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target, variance).await? {
        return Ok(Step::Done);
    }
    let proposal = repo::finish_step(&mut *tx, j.ws, e.id, &d.id, linked).await?;
    expectations::met_for_execution(&mut tx, j.ws, e.id, &d.id).await?;
    if !e.credit()
        && let Some(sale) = repo::waiting_credit_entity(&mut *tx, j.ws, proposal).await?
        && let Some(credit) = fanout::add(&mut tx, j.ws, e.id, sale, CREDIT).await?
    {
        repo::start_credit(&mut *tx, j.ws, proposal, credit).await?;
        jobs::enqueue(&mut tx, &job(j.ws, credit)).await?;
    }
    repo::sync(&mut tx, j.ws, proposal).await?;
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
    let running = &[Status::Running];
    executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        running,
        Status::Failed,
        patch,
    )
    .await?;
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
        "wf22 execute retry: {}",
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

/// One reconcile check (reads only): the document by its correlation id, then the same verify as
/// execute. `Err` asks the rail for another check with backoff (not found, or the receipt is not
/// booked in yet); after the last one a person decides (allow one more attempt, or close by hand).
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
    let found = match c {
        Ok(c) => erp::find(c, e.credit(), &e.correlation_id).await,
        Err(err) => Err(err),
    };
    let verdict = match &found {
        Ok(Some(d)) => Some(judge(db, j, &e, d).await?),
        _ => None,
    };
    let p = match (&found, &verdict) {
        (Ok(Some(d)), v) => json!({"found": true, "target_id": d.id, "check_no": j.attempt,
                                   "verified": matches!(v, Some(Verdict::Good { .. }))}),
        (Ok(None), _) => json!({"found": false, "check_no": j.attempt}),
        (Err(err), _) => {
            json!({"found": null, "error_class": category::code(err.class), "check_no": j.attempt})
        }
    };
    events::record(db, j.ws, e.at(), "reconcile_check", p, Actor::System).await?;
    match (found, verdict) {
        (Ok(Some(d)), Some(Verdict::Good { variance })) => {
            succeed(db, j, &e, &d, false, variance).await
        }
        _ if j.attempt >= j.max_attempts => Ok(Step::Done),
        _ => Err(AppError::Internal(
            "wf22 reconcile: not verified yet".into(),
        )),
    }
}
