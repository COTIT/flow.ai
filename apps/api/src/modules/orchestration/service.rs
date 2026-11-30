//! WF-07 rules at the edge: validate, draft versions, dry run, publish (four eyes, D-73 gates),
//! retire, runs, resume and cancel. Error codes per contracts §11.13.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    dto::{
        Create, ListQuery, RUN_STATUSES, RunListQuery, WorkflowCreated, WorkflowDefinition,
        WorkflowDryStep, WorkflowRun, WorkflowRunStep, WorkflowTestRun, WorkflowUserRef,
        WorkflowVersion,
    },
    repo,
};
use crate::{
    AppState,
    error::AppError,
    http::{list::Page, list::Paginated, workspace::WorkspaceAccess},
    idempotency::{self, Actor, Answer, Key},
    integrations::connections,
    modules::approvals::{dto::ExecutionSummary, requests},
    workflows::{
        events::{self, Actor as EventActor, EventRef},
        wf07_custom::{
            self, cancel_execution, repo as engine,
            spec::{self, PairFacts, ValidationReport},
            step_event,
        },
    },
};

fn reason(status: StatusCode, code: &'static str, message: &str) -> AppError {
    AppError::Reason {
        status,
        code,
        message: message.into(),
    }
}

fn changed() -> AppError {
    reason(
        StatusCode::CONFLICT,
        "run_state_changed",
        "This run changed state. Reload and try again.",
    )
}

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, AppError> {
    serde_json::to_value(v).map_err(|e| AppError::Internal(e.to_string()))
}

/// Validate a spec against the library and its trigger pair in this workspace.
pub async fn report(
    state: &AppState,
    ws: Uuid,
    spec: &Value,
) -> Result<ValidationReport, AppError> {
    let facts = match spec::trigger_pair(spec) {
        Some(pair) => repo::pair_facts(&state.db, ws, pair)
            .await?
            .map(|(workflow_key, failed)| PairFacts {
                workflow_key,
                failed,
                stock_pairs: vec![],
                replenish_pairs: vec![],
            }),
        None => None,
    };
    let facts = match facts {
        Some(f) => Some(PairFacts {
            stock_pairs: repo::pairs_of(&state.db, ws, "wf04_stock").await?,
            replenish_pairs: repo::pairs_of(&state.db, ws, "wf06_replenish").await?,
            ..f
        }),
        None => None,
    };
    Ok(spec::validate(spec, facts.as_ref()))
}

/// POST …/definitions.
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    c: Create,
) -> Result<WorkflowCreated, AppError> {
    let ws = access.workspace_id;
    let validation = to_json(&report(state, ws, &c.spec).await?)?;
    let mut tx = state.db.begin().await?;
    let id = repo::definition_for_key(&mut tx, ws, &c.key, &c.title, access.user_id).await?;
    let version = repo::insert_version(
        &mut tx,
        ws,
        id,
        &c.title,
        &c.spec,
        &validation,
        access.user_id,
    )
    .await?;
    tx.commit().await?;
    Ok(WorkflowCreated {
        definition_id: id,
        version,
    })
}

fn user(id: Uuid, name: String) -> WorkflowUserRef {
    WorkflowUserRef { user_id: id, name }
}

fn version_of(v: repo::VersionRow) -> WorkflowVersion {
    WorkflowVersion {
        version: v.version,
        spec_hash: v.spec_hash,
        spec: v.spec,
        validation: serde_json::from_value(v.validation).unwrap_or_default(),
        created_by: user(v.created_by, v.created_by_name),
        published_by: v
            .published_by
            .map(|id| user(id, v.published_by_name.unwrap_or_default())),
        published_at: v.published_at,
        created_at: v.created_at,
    }
}

async fn definitions(
    db: &sqlx::PgPool,
    ws: Uuid,
    id: Option<Uuid>,
    page: Page,
) -> Result<(Vec<WorkflowDefinition>, i64), AppError> {
    let rows = repo::definitions(db, ws, id, page.size, page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut by_def: BTreeMap<Uuid, Vec<WorkflowVersion>> = BTreeMap::new();
    for v in repo::versions(db, ws, &ids).await? {
        by_def
            .entry(v.definition_id)
            .or_default()
            .push(version_of(v));
    }
    let list = rows
        .into_iter()
        .map(|r| WorkflowDefinition {
            versions: by_def.remove(&r.id).unwrap_or_default(),
            id: r.id,
            key: r.key,
            title: r.title,
            status: r.status,
            created_by: user(r.created_by, r.created_by_name),
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect();
    Ok((list, total))
}

/// GET …/definitions.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ListQuery,
) -> Result<Paginated<WorkflowDefinition>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (list, total) = definitions(&state.db, ws, None, page).await?;
    Ok(Paginated::new(list, total, page))
}

async fn one(db: &sqlx::PgPool, ws: Uuid, id: Uuid) -> Result<WorkflowDefinition, AppError> {
    definitions(db, ws, Some(id), Page::parse(None, None))
        .await?
        .0
        .pop()
        .ok_or(AppError::NotFound)
}

/// GET …/definitions/{definition}.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<WorkflowDefinition, AppError> {
    one(&state.db, ws, parse(id)?).await
}

fn version_no(v: &str) -> Result<i32, AppError> {
    v.parse::<i32>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or(AppError::NotFound)
}

/// POST …/versions/{version}/test: validate, then walk the steps reading at most one recent
/// trigger record and its fulfilment. Never writes to Odoo or NetSuite.
pub async fn test(
    state: &AppState,
    ws: Uuid,
    def: &str,
    ver: &str,
) -> Result<WorkflowTestRun, AppError> {
    let def = parse(def)?;
    let ver = version_no(ver)?;
    let mut tx = state.db.begin().await?;
    let row = repo::version(&mut tx, ws, def, ver)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    let r = report(state, ws, &row.spec).await?;
    if !r.ok {
        return Err(invalid());
    }
    let spec = spec::parse(&row.spec).map_err(AppError::Internal)?;
    let pair = spec.steps[0].pair_id().ok_or_else(invalid)?;
    let cl = wf07_custom::clients(&state.db, &connections::service::ctx(state), ws, pair).await?;
    let found = wf07_custom::dry_run(&state.db, ws, &spec, cl.as_ref()).await?;
    let steps = spec
        .steps
        .iter()
        .zip(&r.steps)
        .zip(found)
        .map(|((st, info), (outcome, data))| WorkflowDryStep {
            step: st.key.clone(),
            kind: st.kind.clone(),
            owner_system: info.owner_system.clone(),
            outcome,
            data,
        })
        .collect();
    Ok(WorkflowTestRun { steps, writes: 0 })
}

fn invalid() -> AppError {
    reason(
        StatusCode::UNPROCESSABLE_ENTITY,
        "definition_invalid",
        "This workflow has problems. Fix them before you publish.",
    )
}

/// POST …/versions/{version}/publish.
pub async fn publish(
    state: &AppState,
    access: &WorkspaceAccess,
    def: &str,
    ver: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let def = parse(def)?;
    let ver = version_no(ver)?;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let v = repo::version(&mut tx, ws, def, ver)
        .await?
        .ok_or(AppError::NotFound)?;
    if v.published_at.is_some() {
        return Err(reason(
            StatusCode::CONFLICT,
            "version_already_published",
            "This version is already published.",
        ));
    }
    if v.created_by == access.user_id {
        return Err(reason(
            StatusCode::FORBIDDEN,
            "four_eyes_required",
            "You cannot publish a version you wrote.",
        ));
    }
    let r = report(state, ws, &v.spec).await?;
    if !r.ok {
        return Err(invalid());
    }
    if r.gate_blocked() {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gate_not_passed",
            "A step in this workflow is not verified yet and cannot be published.",
        ));
    }
    repo::publish(&mut tx, ws, v.id, def, access.user_id, &to_json(&r)?).await?;
    let body = json!({ "data": one_tx(&mut tx, ws, def).await? });
    let answer = Answer {
        status: 200,
        body: serde_json::to_vec(&body).map_err(|e| AppError::Internal(e.to_string()))?,
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// The definition as the transaction sees it.
async fn one_tx(
    tx: &mut sqlx::PgConnection,
    ws: Uuid,
    id: Uuid,
) -> Result<WorkflowDefinition, AppError> {
    let r = repo::definitions(&mut *tx, ws, Some(id), 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let versions = repo::versions(&mut *tx, ws, &[id])
        .await?
        .into_iter()
        .map(version_of)
        .collect();
    Ok(WorkflowDefinition {
        versions,
        id: r.id,
        key: r.key,
        title: r.title,
        status: r.status,
        created_by: user(r.created_by, r.created_by_name),
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

/// POST …/definitions/{definition}/retire.
pub async fn retire(state: &AppState, ws: Uuid, id: &str) -> Result<WorkflowDefinition, AppError> {
    let id = parse(id)?;
    if !repo::retire(&state.db, ws, id).await? {
        return Err(AppError::NotFound);
    }
    one(&state.db, ws, id).await
}

fn run_of(r: repo::RunRow, steps: Vec<WorkflowRunStep>) -> WorkflowRun {
    WorkflowRun {
        id: r.id,
        definition_id: r.definition_id,
        definition_title: r.definition_title,
        version: r.version,
        trigger_ref: r.trigger_ref,
        correlation_id: r.correlation_id,
        status: r.status,
        current_step: r.current_step,
        created_at: r.created_at,
        updated_at: r.updated_at,
        steps,
    }
}

/// GET …/runs.
pub async fn runs(
    state: &AppState,
    ws: Uuid,
    q: RunListQuery,
) -> Result<Paginated<WorkflowRun>, AppError> {
    let mut r = crate::http::json::Rules::default();
    let definition = crate::http::list::id(&mut r, "definition", q.definition.as_deref());
    let statuses: Option<Vec<String>> = q
        .status
        .as_deref()
        .map(|s| s.split(',').map(|x| x.trim().to_owned()).collect());
    if let Some(list) = &statuses {
        r.check(
            "status",
            list.iter().all(|s| RUN_STATUSES.contains(&s.as_str())),
            "The selected status is invalid.",
        );
    }
    r.into_result()?;
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = repo::runs(
        &state.db,
        ws,
        None,
        definition,
        statuses.as_deref(),
        page.size,
        page.offset(),
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    let list = rows.into_iter().map(|r| run_of(r, vec![])).collect();
    Ok(Paginated::new(list, total, page))
}

async fn run_full(
    db: &mut sqlx::PgConnection,
    ws: Uuid,
    id: Uuid,
) -> Result<WorkflowRun, AppError> {
    let r = repo::runs(&mut *db, ws, Some(id), None, None, 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let steps = repo::run_steps(&mut *db, ws, id)
        .await?
        .into_iter()
        .map(|s| {
            let execution = match (
                s.execution_id,
                s.execution_status,
                s.execution_phase,
                s.execution_updated_at,
            ) {
                (Some(id), Some(status), Some(phase), Some(updated_at)) => Some(ExecutionSummary {
                    id,
                    verified: matches!(status.as_str(), "succeeded" | "succeeded_with_variance"),
                    status,
                    phase,
                    reason: s.execution_reason,
                    resolution: s.execution_resolution,
                    error_class: s.execution_error_class,
                    error_message: s.execution_error_detail,
                    target_ref: s.execution_target_ref,
                    updated_at,
                }),
                _ => None,
            };
            WorkflowRunStep {
                step_no: s.step_no,
                step_key: s.step_key,
                capability_key: s.capability_key,
                status: s.status,
                output: s.output,
                due_at: s.due_at,
                approval_request_id: s.approval_request_id,
                execution,
                updated_at: s.updated_at,
            }
        })
        .collect();
    Ok(run_of(r, steps))
}

/// GET …/runs/{run}.
pub async fn run(state: &AppState, ws: Uuid, id: &str) -> Result<WorkflowRun, AppError> {
    let id = parse(id)?;
    let mut conn = state.db.acquire().await?;
    run_full(&mut conn, ws, id).await
}

/// Resume or cancel, in one transaction with the idempotency key.
#[derive(Clone, Copy)]
pub enum Move {
    Resume,
    Cancel,
}

/// POST …/runs/{run}/resume|cancel.
pub async fn move_run(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    m: Move,
    why: String,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let run = repo::lock_run(&mut tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let n = run.current_step;
    let actor = EventActor::User(access.user_id);
    match m {
        Move::Resume => {
            if !matches!(run.status.as_str(), "waiting_handoff" | "waiting_data") {
                return Err(changed());
            }
            // A hand-off stays `handed_off`; a wait a person confirms becomes `done`.
            let step_status = if run.status == "waiting_data" {
                "done"
            } else {
                "handed_off"
            };
            let patch = engine::StepPatch {
                output: Some(json!({"resumed_by": access.user_id, "reason": why})),
                ..engine::StepPatch::default()
            };
            if !engine::move_run(&mut tx, ws, id, (n, &run.status), (n + 1, "running")).await? {
                return Err(changed());
            }
            engine::set_step(&mut tx, ws, id, n, step_status, patch).await?;
            let key_name = run.step_key.unwrap_or_default();
            step_event(&mut tx, ws, id, n, &key_name, step_status, actor).await?;
        }
        Move::Cancel => {
            if matches!(run.status.as_str(), "succeeded" | "failed" | "cancelled") {
                return Err(changed());
            }
            if !engine::move_run(&mut tx, ws, id, (n, &run.status), (n, "cancelled")).await? {
                return Err(changed());
            }
            engine::skip_rest(&mut tx, ws, id, n).await?;
            // Never undoes a side effect: only approvals nobody acted on and executions that
            // never wrote are closed; the rest stay for their own recovery.
            let mut left = vec![];
            for l in repo::linked(&mut tx, ws, id).await? {
                match (
                    l.approval_request_id,
                    l.execution_id,
                    l.execution_status.as_deref(),
                ) {
                    (Some(r), None, _) => {
                        requests::invalidate(&mut tx, ws, r, "source_cancelled").await?;
                    }
                    (_, Some(e), Some("queued")) => {
                        cancel_execution(&mut tx, ws, e, "run_cancelled").await?;
                    }
                    (_, Some(e), Some(s)) if s != "cancelled" => {
                        left.push(json!({"execution_id": e, "status": s}))
                    }
                    _ => {}
                }
            }
            let at = EventRef {
                run_id: Some(id),
                ..EventRef::default()
            };
            let payload = json!({"reason": why, "step_no": n, "executions_left": left});
            events::record(&mut *tx, ws, at, "run_cancelled", payload, actor).await?;
        }
    }
    let body = json!({ "data": run_full(&mut tx, ws, id).await? });
    let answer = Answer {
        status: 200,
        body: serde_json::to_vec(&body).map_err(|e| AppError::Internal(e.to_string()))?,
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}
