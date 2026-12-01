//! WF-07 configurable order-to-fulfilment orchestration (PLAN-WF02-07 §8, contracts §11.11).
//! `wf07_tick` polls each published definition's trigger and starts runs pinned to the newest
//! published version, then moves each live run at most one step (CAS on `current_step`).
//! Steps: Flow approval, condition, wait for verified fulfilment, NetSuite invoice (W1 execution,
//! `execute`), hand-off to a person.

pub mod execute;
pub mod library;
pub mod read;
pub mod repo;
pub mod spec;

#[cfg(test)]
mod fake_netsuite;
#[cfg(test)]
mod fake_odoo;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod zoho_tests;

use std::collections::{HashMap, hash_map::Entry};

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use self::{
    repo::{Run, StepPatch, StepRow},
    spec::{Condition, Spec, SpecStep},
};
use crate::{
    error::AppError,
    integrations::{
        capability::{Cursor, ErrorClass, ProviderError},
        connections, cursors, pairs,
        providers::{ConnCtx, Mode, SinkClient, SourceClient, netsuite, odoo, zoho as zi},
        snapshot::{self, End},
    },
    jobs::{kinds::Ctx, repo as jobs, runner::Step},
    modules::approvals::requests,
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        incidents::{self, IncidentRefs},
        wf01_purchase::conn_ctx,
    },
};

/// `workflow_key` of WF-07 pairs, approvals, executions; `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf07_custom";
const RUNS_PER_TICK: i64 = 50;
/// NetSuite SO reads per trigger poll (one GET each).
const NS_READS: usize = 20;
const DEFINITIONS_PER_TICK: i64 = 200;
/// Hand-off text of a step that does not run here yet.
pub const NOT_WIRED: &str = "This step is not connected yet. Do it by hand, then mark it done.";
const UNAVAILABLE: &str = "The connection's last check says this data cannot be read. Check it by hand, then mark it done.";

/// Provider clients of one WF-07 pair (Odoo source, NetSuite target).
pub struct Clients {
    pub pair_id: Uuid,
    pub source: Uuid,
    pub target: Uuid,
    pub odoo: Result<odoo::Client, ProviderError>,
    pub netsuite: Result<netsuite::Client, ProviderError>,
    /// Zoho Inventory client of a single-system pair, with its daily call budget.
    pub zoho: Result<(zi::Client, i64), ProviderError>,
    /// Capability keys a connection's last probe failed.
    pub failed: Vec<String>,
}

fn not_live(what: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("This step needs a live {what} connection."),
        code: None,
        http_status: None,
    }
}

/// Clients of a WF-07 pair (None for an unknown pair).
pub async fn clients(
    db: &PgPool,
    cc: &ConnCtx,
    ws: Uuid,
    pair: Uuid,
) -> Result<Option<Clients>, AppError> {
    let Some(p) = pairs::repo::find(db, ws, pair).await? else {
        return Ok(None);
    };
    let s = connections::load(db, ws, p.source_connection_id).await?;
    let t = connections::load(db, ws, p.target_connection_id).await?;
    let odoo = match SourceClient::for_connection(cc, &s) {
        Ok(SourceClient::Odoo(c)) => Ok(c),
        Ok(_) => Err(not_live("Odoo")),
        Err(e) => Err(e),
    };
    let netsuite = match SinkClient::for_connection(cc, &t) {
        Ok(SinkClient::NetSuite(c)) => Ok(c),
        Ok(_) => Err(not_live("NetSuite")),
        Err(e) => Err(e),
    };
    let zoho = if s.provider != "zoho_inventory" || matches!(cc.mode, Mode::Fake(_)) {
        Err(not_live("Zoho Inventory"))
    } else {
        let budget = s.config["daily_call_budget"]
            .as_i64()
            .unwrap_or(zi::budget::DEFAULT_DAILY);
        zi::Client::for_connection(cc, &s).map(|c| (c, budget))
    };
    Ok(Some(Clients {
        pair_id: pair,
        source: p.source_connection_id,
        target: p.target_connection_id,
        odoo,
        netsuite,
        zoho,
        failed: repo::failed_capabilities(db, ws, pair).await?,
    }))
}

/// `wf07_tick` (system job, every minute).
pub async fn tick(ctx: &Ctx) -> Result<Step, AppError> {
    let cc = conn_ctx(ctx)?;
    let db = &ctx.db;
    let mut cache: HashMap<Uuid, Option<Clients>> = HashMap::new();
    for d in repo::published(db, DEFINITIONS_PER_TICK).await? {
        if let Entry::Vacant(v) = cache.entry(d.pair_id) {
            v.insert(clients(db, &cc, d.workspace_id, d.pair_id).await?);
        }
        if let Some(Some(cl)) = cache.get(&d.pair_id)
            && let Err(e) = poll(db, &d, cl).await
        {
            tracing::warn!(definition = %d.definition_id, error = %e, "wf07 trigger poll failed");
        }
    }
    for (ws, id) in repo::live_runs(db, RUNS_PER_TICK).await? {
        let Some(run) = repo::run(db, ws, id).await? else {
            continue;
        };
        let Some(pair) = spec::trigger_pair(&run.spec) else {
            continue;
        };
        if let Entry::Vacant(v) = cache.entry(pair) {
            v.insert(clients(db, &cc, ws, pair).await?);
        }
        if let Some(Some(cl)) = cache.get(&pair)
            && let Err(e) = advance(db, ws, id, cl).await
        {
            tracing::warn!(run = %id, error = %e, "wf07 run step failed");
        }
    }
    Ok(Step::Done)
}

/// Poll one definition's trigger and start a run per new order. Provider failures wait for the
/// next tick (logged).
pub async fn poll(db: &PgPool, d: &repo::Published, cl: &Clients) -> Result<usize, AppError> {
    let spec = spec::parse(&d.spec).map_err(AppError::Internal)?;
    let Some(trigger) = spec.steps.first() else {
        return Ok(0);
    };
    let stream = format!("wf07:{}", d.definition_id);
    match trigger.system() {
        "odoo" => {
            let c = match &cl.odoo {
                Ok(c) => c,
                Err(e) => return Err(AppError::Internal(e.detail.clone())),
            };
            let ws = d.workspace_id;
            let from = cursors::get(db, ws, cl.source, &stream)
                .await?
                .unwrap_or(Cursor {
                    ts: d.published_at,
                    id: String::new(),
                });
            let rows = read::odoo_orders(c, &from)
                .await
                .map_err(|e| AppError::Internal(e.detail))?;
            let found: Vec<_> = rows
                .iter()
                .filter_map(read::odoo_order_output)
                .filter(|(_, at, _)| at.key() > from.key())
                .map(|(id, at, out)| (format!("odoo:{}:sale.order:{id}", cl.source), at, out))
                .collect();
            start_runs(db, d, &spec, cl.source, &stream, found).await
        }
        "netsuite" => {
            let c = match &cl.netsuite {
                Ok(c) => c,
                Err(e) => return Err(AppError::Internal(e.detail.clone())),
            };
            let ws = d.workspace_id;
            let from = cursors::get(db, ws, cl.target, &stream)
                .await?
                .unwrap_or(Cursor {
                    ts: d.published_at,
                    id: String::new(),
                });
            let ids = read::ns_order_ids(c, from.ts)
                .await
                .map_err(|e| AppError::Internal(e.detail))?;
            let refs: Vec<String> = ids
                .iter()
                .map(|id| format!("netsuite:{}:salesOrder:{id}", cl.target))
                .collect();
            let new = repo::without_run(db, ws, d.definition_id, &refs).await?;
            let mut found = vec![];
            for (id, trigger_ref) in ids.iter().zip(refs) {
                if !new.contains(&trigger_ref) || found.len() >= NS_READS {
                    continue;
                }
                let body = read::ns_order(c, id)
                    .await
                    .map_err(|e| AppError::Internal(e.detail))?;
                // Only orders changed after publishing start runs.
                let Some(at) = read::ns_modified(&body).filter(|t| *t > d.published_at) else {
                    continue;
                };
                found.push((
                    trigger_ref,
                    Cursor {
                        ts: at,
                        id: id.clone(),
                    },
                    read::ns_order_output(id, &body),
                ));
            }
            found.sort_by(|a, b| a.1.key().cmp(&b.1.key()));
            start_runs(db, d, &spec, cl.target, &stream, found).await
        }
        "zoho_inventory" => poll_zoho(db, d, &spec, cl, &stream).await,
        _ => Ok(0),
    }
}

/// Zoho trigger poll: at most every `ZOHO_SPACING_MINUTES` per definition and within the daily
/// budget; `GET /salesorders` (≤ 2 pages) as a counted read run, then the rows changed after
/// publishing and after the cursor start runs (oldest first).
async fn poll_zoho(
    db: &PgPool,
    d: &repo::Published,
    spec: &Spec,
    cl: &Clients,
    stream: &str,
) -> Result<usize, AppError> {
    let (c, budget) = match &cl.zoho {
        Ok((c, b)) => (c, *b),
        Err(e) => return Err(AppError::Internal(e.detail.clone())),
    };
    let ws = d.workspace_id;
    let spacing = format!("wf07-zoho-poll:{}", d.definition_id);
    let since = Utc::now() - Duration::minutes(read::ZOHO_SPACING_MINUTES);
    if cursors::get(db, ws, cl.source, &spacing)
        .await?
        .is_some_and(|l| l.ts > since)
    {
        return Ok(0);
    }
    let pages = read::ZOHO_POLL_PAGES as i64;
    if !zi::budget::allows(db, ws, cl.source, pages, budget).await? {
        return Ok(0);
    }
    let run = snapshot::start_run(db, ws, cl.source, WORKFLOW_KEY).await?;
    let read = c
        .pages(
            "/salesorders",
            "salesorders",
            &[],
            zi::PER_PAGE,
            read::ZOHO_POLL_PAGES,
        )
        .await;
    let p = match read {
        Ok(p) => p,
        Err(e) => {
            snapshot::finish(db, ws, run, 1, 0, End::Failed(e.class)).await?;
            return Err(AppError::Internal(e.detail));
        }
    };
    let rows = i32::try_from(p.rows.len()).unwrap_or(i32::MAX);
    let end = p.partial.map_or(End::Succeeded, End::Partial);
    snapshot::finish(db, ws, run, p.pages, rows, end).await?;
    let mut tx = db.begin().await?;
    let now = Cursor {
        ts: Utc::now(),
        id: String::new(),
    };
    cursors::advance(&mut tx, ws, cl.source, &spacing, &now).await?;
    tx.commit().await?;
    let from = cursors::get(db, ws, cl.source, stream)
        .await?
        .unwrap_or(Cursor {
            ts: d.published_at,
            id: String::new(),
        });
    let mut found: Vec<_> = p
        .rows
        .iter()
        .filter_map(|r| read::zoho_order_output(cl.source, r))
        .filter(|(_, at, _)| at.ts > d.published_at && at.key() > from.key())
        .collect();
    found.sort_by(|a, b| a.1.key().cmp(&b.1.key()));
    start_runs(db, d, spec, cl.source, stream, found).await
}

async fn start_runs(
    db: &PgPool,
    d: &repo::Published,
    spec: &Spec,
    connection: Uuid,
    stream: &str,
    found: Vec<(String, Cursor, Value)>,
) -> Result<usize, AppError> {
    let ws = d.workspace_id;
    let steps: Vec<(String, Option<String>)> = spec
        .steps
        .iter()
        .map(|s| {
            (
                s.key.clone(),
                s.entry().and_then(|e| e.capability).map(str::to_owned),
            )
        })
        .collect();
    let mut tx = db.begin().await?;
    let mut started = 0;
    let mut last = None;
    for (trigger_ref, at, out) in found {
        if let Some(run) = repo::start_run(
            &mut tx,
            ws,
            d.definition_id,
            d.version_id,
            &trigger_ref,
            &steps,
            &out,
        )
        .await?
        {
            step_event(
                &mut tx,
                ws,
                run,
                0,
                &spec.steps[0].key,
                "done",
                Actor::System,
            )
            .await?;
            started += 1;
        }
        last = Some(at);
    }
    if let Some(c) = last {
        cursors::advance(&mut tx, ws, connection, stream, &c).await?;
    }
    tx.commit().await?;
    Ok(started)
}

/// Dry run (Q5): what each step would do now. Reads at most the newest order and its
/// deliveries; never writes to a provider.
pub async fn dry_run(
    db: &PgPool,
    ws: Uuid,
    spec: &Spec,
    cl: Option<&Clients>,
) -> Result<Vec<(String, Option<Value>)>, AppError> {
    let mut order = None;
    let mut out = Vec::with_capacity(spec.steps.len());
    for st in &spec.steps {
        out.push(dry_step(db, ws, st, cl, &mut order).await?);
    }
    Ok(out)
}

async fn dry_step(
    db: &PgPool,
    ws: Uuid,
    st: &SpecStep,
    cl: Option<&Clients>,
    order: &mut Option<i64>,
) -> Result<(String, Option<Value>), AppError> {
    let odoo = cl.and_then(|c| c.odoo.as_ref().ok());
    Ok(match (st.library.as_deref(), st.system()) {
        (Some("sales_order_created"), "odoo") => match odoo {
            Some(c) => match read::odoo_latest_order(c).await {
                Ok(Some(row)) => {
                    let out = read::odoo_order_output(&row).map(|(id, _, out)| {
                        *order = Some(id);
                        out
                    });
                    ("Read the newest confirmed sale order.".into(), out)
                }
                Ok(None) => ("No confirmed sale order found yet.".into(), None),
                Err(e) => (e.detail, None),
            },
            None => ("Odoo cannot be reached with this connection.".into(), None),
        },
        (Some("wait_fulfillment"), "odoo") => match (odoo, *order, cl) {
            (Some(c), Some(id), Some(cl)) => {
                match read::odoo_fulfilment(db, ws, cl.source, c, id).await? {
                    Ok(f) if f.met() => (
                        "The order is delivered; the run would go on.".into(),
                        Some(json!({"done_deliveries": f.done.to_string()})),
                    ),
                    Ok(f) => (
                        "The order is not delivered yet; the run would wait.".into(),
                        Some(json!({"done_deliveries": f.done.to_string()})),
                    ),
                    Err(e) => (e.detail, None),
                }
            }
            _ => ("No order to check.".into(), None),
        },
        (Some("approval"), _) => ("Would ask for an approval in Flow.".into(), None),
        (Some("manual_handoff"), _) => (
            format!(
                "Would hand this to a person: {}",
                st.instructions.as_deref().unwrap_or_default()
            ),
            None,
        ),
        (Some(l), _) if st.entry().is_some_and(|e| e.side_effect) => (
            format!("Would change data ({l}); not sent in a test run."),
            None,
        ),
        (Some(_), _) if !st.entry().is_some_and(|e| e.wired) => (NOT_WIRED.into(), None),
        (None, _) => ("Would compare the condition.".into(), None),
        _ => ("Not read in a test run.".into(), None),
    })
}

/// `run_step` event.
pub async fn step_event(
    tx: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    step_no: i32,
    step_key: &str,
    status: &str,
    actor: Actor,
) -> Result<(), AppError> {
    let at = EventRef {
        run_id: Some(run),
        ..EventRef::default()
    };
    let payload = json!({"step_no": step_no, "step_key": step_key, "status": status});
    events::record(&mut *tx, ws, at, "run_step", payload, actor).await
}

/// One step change: run CAS `from` → `to`, the step's new status, its event. False when another
/// worker moved the run first.
async fn moved(
    db: &PgPool,
    run: &Run,
    st: &SpecStep,
    from: (i32, &str),
    to: (i32, &str),
    step_status: &str,
    patch: StepPatch,
) -> Result<bool, AppError> {
    let ws = run.workspace_id;
    let mut tx = db.begin().await?;
    if !repo::move_run(&mut tx, ws, run.id, from, to).await? {
        return Ok(false);
    }
    repo::set_step(&mut tx, ws, run.id, from.0, step_status, patch).await?;
    step_event(
        &mut tx,
        ws,
        run.id,
        from.0,
        &st.key,
        step_status,
        Actor::System,
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Hand the current step to a person: step `handed_off`, run `waiting_handoff`.
async fn hand_off(
    db: &PgPool,
    run: &Run,
    st: &SpecStep,
    from: &str,
    text: &str,
) -> Result<bool, AppError> {
    let n = run.current_step;
    let patch = StepPatch {
        output: Some(json!({"instructions": text})),
        ..StepPatch::default()
    };
    moved(
        db,
        run,
        st,
        (n, from),
        (n, "waiting_handoff"),
        "handed_off",
        patch,
    )
    .await
}

/// Move one run at most one step. Provider reads happen before the CAS transaction.
pub async fn advance(db: &PgPool, ws: Uuid, id: Uuid, cl: &Clients) -> Result<(), AppError> {
    let Some(run) = repo::run(db, ws, id).await? else {
        return Ok(());
    };
    let spec = spec::parse(&run.spec).map_err(AppError::Internal)?;
    let rows = repo::steps(db, ws, id).await?;
    let n = run.current_step;
    let Some(st) = usize::try_from(n).ok().and_then(|i| spec.steps.get(i)) else {
        if run.status == "running" {
            let mut tx = db.begin().await?;
            repo::move_run(&mut tx, ws, id, (n, "running"), (n, "succeeded")).await?;
            tx.commit().await?;
        }
        return Ok(());
    };
    match run.status.as_str() {
        "running" => start(db, &run, &spec, &rows, st, cl).await,
        "waiting_approval" => approval_wait(db, &run, &spec, &rows, st).await,
        "waiting_data" => data_wait(db, &run, &rows, st, cl).await,
        _ => Ok(()),
    }
}

/// `left` of a condition from an earlier step's output (decimal text).
fn left_value(c: &Condition, spec: &Spec, rows: &[StepRow]) -> Option<String> {
    let (key, out) = c.source()?;
    let i = spec.steps.iter().position(|s| s.key == key)?;
    match rows.get(i)?.output.as_ref()?.get(out)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

async fn holds(
    db: &PgPool,
    c: &Condition,
    spec: &Spec,
    rows: &[StepRow],
) -> Result<bool, AppError> {
    let left = left_value(c, spec, rows);
    repo::compare(db, left.as_deref(), &c.op, c.right.as_deref()).await
}

async fn start(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
    st: &SpecStep,
    cl: &Clients,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let run_on = (n, "running");
    if st.kind != "condition"
        && let Some(c) = &st.condition
        && !holds(db, c, spec, rows).await?
    {
        // A skipped write never runs: its approval's execution is closed unsent.
        if st.entry().is_some_and(|e| e.side_effect)
            && let Some(e) = approval_execution(db, run, spec, rows).await?
        {
            let mut tx = db.begin().await?;
            cancel_execution(&mut tx, ws, e, "step_skipped").await?;
            tx.commit().await?;
        }
        moved(
            db,
            run,
            st,
            run_on,
            (n + 1, "running"),
            "skipped",
            StepPatch::default(),
        )
        .await?;
        return Ok(());
    }
    let entry = st.entry();
    if rows.get(n as usize).is_some_and(|r| r.status == "running") {
        return invoice_progress(db, run, rows, st).await;
    }
    let unavailable = entry
        .and_then(|e| e.capability)
        .is_some_and(|cap| cl.failed.iter().any(|f| f == cap));
    match st.kind.as_str() {
        "condition" => {
            let Some(c) = &st.condition else {
                return Ok(());
            };
            let pass = holds(db, c, spec, rows).await?;
            let mut tx = db.begin().await?;
            let to = if pass {
                (n + 1, "running")
            } else {
                (n, "succeeded")
            };
            if !repo::move_run(&mut tx, ws, run.id, run_on, to).await? {
                return Ok(());
            }
            let patch = StepPatch {
                output: Some(json!({"passed": pass})),
                ..StepPatch::default()
            };
            repo::set_step(&mut tx, ws, run.id, n, "done", patch).await?;
            if !pass {
                repo::skip_rest(&mut tx, ws, run.id, n + 1).await?;
            }
            step_event(&mut tx, ws, run.id, n, &st.key, "done", Actor::System).await?;
            tx.commit().await?;
        }
        "approval" => ask_approval(db, run, spec, rows, st, cl.pair_id).await?,
        "manual_handoff" => {
            let text = st.instructions.as_deref().unwrap_or_default();
            hand_off(db, run, st, "running", text).await?;
        }
        _ if unavailable => {
            hand_off(db, run, st, "running", UNAVAILABLE).await?;
        }
        "wait_until" => {
            let hours = st
                .params
                .get("deadline_hours")
                .and_then(Value::as_i64)
                .unwrap_or(24);
            match fulfilment(db, run, rows, st, cl).await? {
                Ok(f) if f.met() => {
                    let patch = StepPatch {
                        output: Some(f.output()),
                        ..StepPatch::default()
                    };
                    moved(db, run, st, run_on, (n + 1, "running"), "done", patch).await?;
                }
                Ok(f) => {
                    let patch = StepPatch {
                        output: Some(f.output()),
                        due_at: Some(Utc::now() + Duration::hours(hours)),
                        ..StepPatch::default()
                    };
                    moved(db, run, st, run_on, (n, "waiting_data"), "waiting", patch).await?;
                }
                Err(e) if retry(&e) => repo::touch(db, ws, run.id).await?,
                Err(e) => {
                    hand_off(db, run, st, "running", &e.detail).await?;
                }
            }
        }
        _ if !entry.is_some_and(|e| e.wired) => {
            hand_off(db, run, st, "running", NOT_WIRED).await?;
        }
        _ if entry.is_some_and(|e| e.key == "request_purchasing") => {
            request_purchasing(db, run, spec, rows, st).await?;
        }
        _ if entry.is_some_and(|e| e.key == "check_stock") => {
            check_stock(db, run, rows, st, cl).await?;
        }
        _ if entry.is_some_and(|e| e.key == "invoice_after_fulfillment") => {
            invoice(db, run, spec, rows, st).await?;
        }
        _ => {
            let mut tx = db.begin().await?;
            if repo::move_run(&mut tx, ws, run.id, run_on, (n, "failed")).await? {
                repo::set_step(&mut tx, ws, run.id, n, "failed", StepPatch::default()).await?;
                step_event(&mut tx, ws, run.id, n, &st.key, "failed", Actor::System).await?;
                tx.commit().await?;
            }
        }
    }
    Ok(())
}

/// Read failures worth another try on the next tick.
fn retry(e: &ProviderError) -> bool {
    matches!(
        e.class,
        ErrorClass::Transient | ErrorClass::Ambiguous | ErrorClass::Unknown
    )
}

impl read::Fulfilment {
    fn output(&self) -> Value {
        json!({"done_deliveries": self.done.to_string(), "read_run_id": self.read_run_id})
    }
}

/// Read the trigger order's fulfilment on the step's system.
async fn fulfilment(
    db: &PgPool,
    run: &Run,
    rows: &[StepRow],
    st: &SpecStep,
    cl: &Clients,
) -> Result<Result<read::Fulfilment, ProviderError>, AppError> {
    let order = rows
        .first()
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o["order_id"].as_str())
        .unwrap_or_default();
    match st.system() {
        "odoo" => match (&cl.odoo, order.parse::<i64>()) {
            (Ok(c), Ok(id)) => read::odoo_fulfilment(db, run.workspace_id, cl.source, c, id).await,
            (Err(e), _) => Ok(Err(e.clone())),
            (_, Err(_)) => Ok(Err(not_live("Odoo"))),
        },
        "netsuite" => match &cl.netsuite {
            Ok(c) => read::ns_fulfilment(db, run.workspace_id, cl.target, c, order).await,
            Err(e) => Ok(Err(e.clone())),
        },
        "zoho_inventory" => match &cl.zoho {
            Ok((c, budget)) => {
                read::zoho_fulfilment(db, run.workspace_id, cl.source, c, *budget, order).await
            }
            Err(e) => Ok(Err(e.clone())),
        },
        _ => Ok(Err(not_live("Odoo, NetSuite or Zoho Inventory"))),
    }
}

/// Open the step's approval request and wait for it (R-27). Requester = the version's
/// publisher, so four-eyes keeps the publisher from approving their own process.
async fn ask_approval(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
    st: &SpecStep,
    pair: Uuid,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let permission = st
        .params
        .get("permission")
        .and_then(Value::as_str)
        .unwrap_or("integration.approve");
    let subject = format!("wf07:{}:{n}", run.id);
    let snapshot = json!({"v": 1, "wf07": {
        "definition_id": run.definition_id, "version": run.version, "run_id": run.id,
        "step_no": n, "step_key": st.key, "title": spec.title, "instructions": st.instructions,
        "trigger_ref": run.trigger_ref, "trigger": rows.first().and_then(|r| r.output.clone()),
    }});
    let mut tx = db.begin().await?;
    if !repo::move_run(&mut tx, ws, run.id, (n, "running"), (n, "waiting_approval")).await? {
        return Ok(());
    }
    let eligible =
        requests::eligible_approver_exists(&mut tx, ws, permission, run.published_by).await?;
    let req = repo::approval(
        &mut tx,
        ws,
        &repo::NewApproval {
            pair_id: pair,
            subject_ref: &subject,
            snapshot: &snapshot,
            permission,
            requester: run.published_by,
            eligible,
        },
    )
    .await?;
    let patch = StepPatch {
        approval_request_id: Some(req),
        ..StepPatch::default()
    };
    repo::set_step(&mut tx, ws, run.id, n, "waiting", patch).await?;
    step_event(&mut tx, ws, run.id, n, &st.key, "waiting", Actor::System).await?;
    tx.commit().await?;
    Ok(())
}

/// True when the approval at `n` covers a side-effect step that runs here (the next side-effect
/// step before another approval).
fn keeps_execution(spec: &Spec, n: usize) -> bool {
    spec.steps
        .iter()
        .skip(n + 1)
        .take_while(|s| s.kind != "approval")
        .filter_map(SpecStep::entry)
        .find(|e| e.side_effect)
        .is_some_and(|e| e.wired)
}

async fn approval_wait(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
    st: &SpecStep,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let from = (n, "waiting_approval");
    let req = rows.get(n as usize).and_then(|r| r.approval_request_id);
    let Some(a) = (match req {
        Some(id) => repo::approval_state(db, ws, id).await?,
        None => None,
    }) else {
        return repo::touch(db, ws, run.id).await;
    };
    let mut tx = db.begin().await?;
    match a.status.as_str() {
        "approved" => {
            if !repo::move_run(&mut tx, ws, run.id, from, (n + 1, "running")).await? {
                return Ok(());
            }
            let patch = StepPatch {
                output: Some(json!({"decision": "approved"})),
                ..StepPatch::default()
            };
            let closed = match a.execution_id {
                Some(e) if !keeps_execution(spec, n as usize) => {
                    cancel_execution(&mut tx, ws, e, "no_write_step").await?;
                    Some(e)
                }
                _ => None,
            };
            let patch = StepPatch {
                execution_id: closed,
                ..patch
            };
            repo::set_step(&mut tx, ws, run.id, n, "done", patch).await?;
            step_event(&mut tx, ws, run.id, n, &st.key, "done", Actor::System).await?;
        }
        "rejected" | "returned" | "invalidated" => {
            if !repo::move_run(&mut tx, ws, run.id, from, (n, "failed")).await? {
                return Ok(());
            }
            let patch = StepPatch {
                output: Some(json!({"decision": a.status})),
                ..StepPatch::default()
            };
            repo::set_step(&mut tx, ws, run.id, n, "failed", patch).await?;
            repo::skip_rest(&mut tx, ws, run.id, n + 1).await?;
            step_event(&mut tx, ws, run.id, n, &st.key, "failed", Actor::System).await?;
        }
        _ => {
            if a.status == "blocked" {
                let perm = a
                    .required_permission
                    .as_deref()
                    .unwrap_or("integration.approve");
                if a.requester_user_id.is_some()
                    && requests::eligible_approver_exists(&mut tx, ws, perm, a.requester_user_id)
                        .await?
                    && let Some(id) = req
                {
                    repo::unblock_approval(&mut tx, ws, id).await?;
                }
            }
            repo::touch(&mut *tx, ws, run.id).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// A `queued` execution nothing will run: claim it and cancel it (I2: no attempt was made).
pub async fn cancel_execution(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    reason: &str,
) -> Result<bool, AppError> {
    let token = Uuid::now_v7();
    if !executions::claim(&mut *tx, ws, id, token).await? {
        return Ok(false);
    }
    let patch = Patch {
        reason: Some(reason.into()),
        ..Patch::default()
    };
    executions::transition(
        &mut *tx,
        ws,
        id,
        token,
        &[Status::Running],
        Status::Cancelled,
        patch,
    )
    .await
}

async fn data_wait(
    db: &PgPool,
    run: &Run,
    rows: &[StepRow],
    st: &SpecStep,
    cl: &Clients,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    match fulfilment(db, run, rows, st, cl).await? {
        Ok(f) if f.met() => {
            let patch = StepPatch {
                output: Some(f.output()),
                ..StepPatch::default()
            };
            moved(
                db,
                run,
                st,
                (n, "waiting_data"),
                (n + 1, "running"),
                "done",
                patch,
            )
            .await?;
            return Ok(());
        }
        Err(e) if !retry(&e) => {
            hand_off(db, run, st, "waiting_data", &e.detail).await?;
            return Ok(());
        }
        _ => {}
    }
    let due = rows.get(n as usize).and_then(|r| r.due_at);
    let mut tx = db.begin().await?;
    if due.is_some_and(|d| d < Utc::now()) {
        let subject = format!("wf07:{}:{n}", run.id);
        let sentence = "The order's delivery was not confirmed before the step's deadline.";
        let diagnosis = json!({"code": "waiting_data", "sentence": sentence, "records": [], "last_attempt": null});
        let refs = IncidentRefs {
            pair_id: Some(cl.pair_id),
            ..IncidentRefs::default()
        };
        let detail = json!({"run_id": run.id, "step_no": n, "step_key": st.key});
        let (_, created) = incidents::open_classified(
            &mut tx,
            ws,
            "waiting_data",
            &subject,
            refs,
            detail,
            Some(("missing", diagnosis)),
        )
        .await?;
        if created {
            step_event(&mut tx, ws, run.id, n, &st.key, "late", Actor::System).await?;
        }
    }
    repo::touch(&mut *tx, ws, run.id).await?;
    tx.commit().await?;
    Ok(())
}

/// The execution the approval before step `current_step` created on approve.
async fn approval_execution(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
) -> Result<Option<Uuid>, AppError> {
    let n = usize::try_from(run.current_step).unwrap_or_default();
    let approval = spec.steps[..n.min(spec.steps.len())]
        .iter()
        .rposition(|s| s.kind == "approval")
        .and_then(|i| rows.get(i))
        .and_then(|r| r.approval_request_id);
    Ok(match approval {
        Some(id) => repo::approval_state(db, run.workspace_id, id)
            .await?
            .and_then(|a| a.execution_id),
        None => None,
    })
}

/// Start the invoice step: attach the execution its preceding approval created and queue
/// `wf07_execute` (step `running`). No execution (approval rejected or closed) fails the step.
async fn invoice(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
    st: &SpecStep,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let exec = approval_execution(db, run, spec, rows).await?;
    let mut tx = db.begin().await?;
    let Some(exec) = exec else {
        if repo::move_run(&mut tx, ws, run.id, (n, "running"), (n, "failed")).await? {
            repo::set_step(&mut tx, ws, run.id, n, "failed", StepPatch::default()).await?;
            step_event(&mut tx, ws, run.id, n, &st.key, "failed", Actor::System).await?;
            tx.commit().await?;
        }
        return Ok(());
    };
    if !repo::claim_step(&mut tx, ws, run.id, n, exec).await? {
        return Ok(());
    }
    jobs::enqueue(&mut tx, &execute::execute_job(ws, exec)).await?;
    repo::touch(&mut *tx, ws, run.id).await?;
    step_event(&mut tx, ws, run.id, n, &st.key, "running", Actor::System).await?;
    tx.commit().await?;
    Ok(())
}

/// The invoice step while its execution runs: done once NetSuite's invoice is verified (or an
/// invoice already existed), failed when NetSuite refused it; otherwise wait.
async fn invoice_progress(
    db: &PgPool,
    run: &Run,
    rows: &[StepRow],
    st: &SpecStep,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let Some(exec) = rows.get(n as usize).and_then(|r| r.execution_id) else {
        return repo::touch(db, ws, run.id).await;
    };
    let Some(e) = repo::execution_state(db, ws, exec).await? else {
        return repo::touch(db, ws, run.id).await;
    };
    let done = match (e.status.as_str(), e.reason.as_deref(), &e.target_ref) {
        ("succeeded" | "succeeded_with_variance" | "resolved_manual", _, Some(t)) => {
            Some(json!({"invoice_ref": t}))
        }
        ("cancelled", Some("invoice_exists"), _) => Some(json!({"invoice": "exists_already"})),
        ("failed" | "cancelled" | "resolved_manual", _, _) => None,
        _ => return repo::touch(db, ws, run.id).await,
    };
    let (to, status) = match &done {
        Some(_) => ((n + 1, "running"), "done"),
        None => ((n, "failed"), "failed"),
    };
    let patch = StepPatch {
        output: done,
        ..StepPatch::default()
    };
    moved(db, run, st, (n, "running"), to, status, patch).await?;
    Ok(())
}

const UNIT_DIFFERS: &str = "The order's units differ from the stock units in Odoo. Check stock by hand, then mark it done.";
const NO_LOCATIONS: &str = "The chosen stock check has no locations yet. Set them on the stock check screen, or check stock by hand.";

/// `check_stock` (B4 C4): the order's lines against Odoo on-hand stock at the chosen WF-04
/// pair's locations; output `short_qty` (SQL). Units that differ hand the step to a person.
async fn check_stock(
    db: &PgPool,
    run: &Run,
    rows: &[StepRow],
    st: &SpecStep,
    cl: &Clients,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let stock_pair = st
        .params
        .get("stock_pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok());
    let scopes = match stock_pair {
        Some(p) => {
            crate::workflows::wf04_stock::repo::setup(db, ws, p)
                .await?
                .scopes
        }
        None => vec![],
    };
    if scopes.is_empty() {
        hand_off(db, run, st, "running", NO_LOCATIONS).await?;
        return Ok(());
    }
    let order = rows
        .first()
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o["order_id"].as_str())
        .and_then(|s| s.parse::<i64>().ok());
    let (c, order) = match (&cl.odoo, order) {
        (Ok(c), Some(o)) => (c, o),
        (Err(e), _) => {
            hand_off(db, run, st, "running", &e.detail).await?;
            return Ok(());
        }
        (_, None) => {
            hand_off(db, run, st, "running", NOT_WIRED).await?;
            return Ok(());
        }
    };
    match read::odoo_stock_check(db, ws, cl.source, c, order, scopes).await? {
        Ok(s) if s.unit_differs > 0 => {
            hand_off(db, run, st, "running", UNIT_DIFFERS).await?;
        }
        Ok(s) => {
            let patch = StepPatch {
                output: Some(json!({
                    "short_qty": s.short_qty, "products": s.products, "read_run_id": s.read_run_id,
                })),
                ..StepPatch::default()
            };
            moved(
                db,
                run,
                st,
                (n, "running"),
                (n + 1, "running"),
                "done",
                patch,
            )
            .await?;
        }
        Err(e) if retry(&e) => repo::touch(db, ws, run.id).await?,
        Err(e) => {
            hand_off(db, run, st, "running", &e.detail).await?;
        }
    }
    Ok(())
}

/// `request_purchasing` (B4 C4b): queue WF-06's scan for the chosen WF-06 pair. The purchase is
/// written by WF-06 after its own proposal approval; this step's approval execution is closed
/// unsent (`sent_to_replenishment`) and kept on the step so the screen can say so.
async fn request_purchasing(
    db: &PgPool,
    run: &Run,
    spec: &Spec,
    rows: &[StepRow],
    st: &SpecStep,
) -> Result<(), AppError> {
    let n = run.current_step;
    let ws = run.workspace_id;
    let pair = st
        .params
        .get("replenish_pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok());
    let Some(pair) = pair else {
        hand_off(db, run, st, "running", NO_REPLENISH).await?;
        return Ok(());
    };
    if !repo::is_pair(db, ws, pair, crate::workflows::wf06_replenish::WORKFLOW_KEY).await? {
        hand_off(db, run, st, "running", NO_REPLENISH).await?;
        return Ok(());
    }
    let exec = approval_execution(db, run, spec, rows).await?;
    let mut tx = db.begin().await?;
    if !repo::move_run(&mut tx, ws, run.id, (n, "running"), (n + 1, "running")).await? {
        return Ok(());
    }
    if let Some(e) = exec {
        cancel_execution(&mut tx, ws, e, "sent_to_replenishment").await?;
    }
    jobs::enqueue(
        &mut tx,
        &crate::workflows::wf06_replenish::scan_job(ws, pair),
    )
    .await?;
    let patch = StepPatch {
        output: Some(json!({"replenishment": "scan_queued", "replenish_pair_id": pair})),
        execution_id: exec,
        ..StepPatch::default()
    };
    repo::set_step(&mut tx, ws, run.id, n, "done", patch).await?;
    step_event(&mut tx, ws, run.id, n, &st.key, "done", Actor::System).await?;
    tx.commit().await?;
    Ok(())
}

/// Hand-off text when the chosen WF-06 pair is gone.
pub const NO_REPLENISH: &str =
    "The chosen replenishment setup is gone. Ask purchasing by hand, then mark it done.";
