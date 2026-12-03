//! WF-15 rules at the edge: create with a dry-run read per target, list / get, submit for
//! approval (gate, four-eyes, confirmation), item templates.

use axum::http::StatusCode;
use serde_json::{Map, Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    dto::{Create, ItemGate, ItemProposal, ItemTarget, ItemTemplate, ListQuery, STATUSES},
    erp::{Client, Item, erp_name},
    gate, gate_passed, missing,
    repo::{self, EntityRow, NewTarget, ProposalRow},
    resolve,
};
use crate::{
    AppState,
    error::AppError,
    http::{
        json::Rules,
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::{ConnCtx, Mode},
        snapshot::{self, End, NewRecord},
    },
    modules::approvals::{
        dto::{BlockedReason, ExecutionSummary, Person},
        requests::eligible_approver_exists,
    },
    workflows::{
        events::{self, Actor as EventActor, EventRef},
        wf06_replenish::execute::conn_reason,
    },
};

fn reason(status: StatusCode, code: &'static str, message: &str) -> AppError {
    AppError::Reason {
        status,
        code,
        message: message.into(),
    }
}

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id.trim()).map_err(|_| AppError::NotFound)
}

fn changed() -> AppError {
    reason(
        StatusCode::CONFLICT,
        "proposal_state_changed",
        "This proposal changed. Reload and check it again.",
    )
}

/// Proposals with their targets, in `rows` order (two indexed reads).
async fn resources(
    conn: &mut PgConnection,
    ws: Uuid,
    rows: Vec<ProposalRow>,
) -> Result<Vec<ItemProposal>, AppError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut targets = repo::targets(&mut *conn, ws, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|p| {
            let mine: Vec<ItemTarget> = targets
                .extract_if(.., |t| t.proposal_id == p.id)
                .map(|t| {
                    let execution = match (
                        t.execution_id,
                        t.execution_status,
                        t.execution_phase,
                        t.execution_updated_at,
                    ) {
                        (Some(id), Some(status), Some(phase), Some(updated_at)) => {
                            Some(ExecutionSummary {
                                id,
                                verified: matches!(
                                    status.as_str(),
                                    "succeeded" | "succeeded_with_variance"
                                ),
                                status,
                                phase,
                                reason: t.execution_reason,
                                resolution: t.execution_resolution,
                                error_class: t.execution_error_class,
                                error_message: t.execution_error_detail,
                                target_ref: t.execution_target_ref,
                                updated_at,
                            })
                        }
                        _ => None,
                    };
                    ItemTarget {
                        gate: ItemGate {
                            id: gate(&t.provider).map(str::to_owned),
                            passed: gate_passed(&t.provider),
                        },
                        entity_id: t.entity_id,
                        entity_label: t.entity_label,
                        provider: t.provider,
                        fields: t.fields,
                        status: t.status,
                        blocked_reasons: t
                            .blocked_reasons
                            .iter()
                            .map(|r| BlockedReason::parse(r))
                            .collect(),
                        execution,
                        result_ext_id: t.result_ext_id,
                    }
                })
                .collect();
            ItemProposal {
                id: p.id,
                label: p.label,
                fields: p.fields,
                status: p.status,
                approval_request_id: p.approval_request_id,
                requested_by: Person {
                    user_id: p.requested_by,
                    name: p.requester_name,
                },
                item_party_id: p.item_party_id,
                targets: mine,
                created_at: p.created_at,
                updated_at: p.updated_at,
            }
        })
        .collect())
}

async fn one(conn: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<ItemProposal, AppError> {
    let rows = repo::page(&mut *conn, ws, Some(id), None, 1, 0).await?;
    resources(conn, ws, rows)
        .await?
        .pop()
        .ok_or(AppError::NotFound)
}

async fn answer(
    conn: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    status: u16,
) -> Result<Answer, AppError> {
    let res = one(conn, ws, id).await?;
    let body = serde_json::to_vec(&json!({ "data": res }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Answer { status, body })
}

/// Dry-run read of one target: the item with this code, if any, kept in a read run (X1 `item`).
async fn dry_run(
    cc: &ConnCtx,
    ws: Uuid,
    e: &EntityRow,
    code: &str,
) -> Result<Result<Option<Item>, ProviderError>, AppError> {
    let c = match Client::load(cc, ws, e.connection_id).await? {
        Ok(c) => c,
        Err(err) => return Ok(Err(err)),
    };
    let run = snapshot::start_run(&cc.db, ws, e.connection_id, WORKFLOW_KEY).await?;
    let found = c.find(code, None).await;
    match &found {
        Ok(hit) => {
            let recs: Vec<NewRecord> = hit
                .iter()
                .map(|i| NewRecord {
                    kind: "item",
                    ext_id: i.id.clone(),
                    parent_ext_id: None,
                    item_ref: Some(i.code.clone()),
                    uom_ref: i.uom.clone(),
                    location_ref: None,
                    currency_ref: None,
                    qty: None,
                    amount: None,
                    doc_date: None,
                    event_at: None,
                    state: None,
                    source_modified_at: None,
                    raw: json!({}),
                })
                .collect();
            snapshot::insert_records(&cc.db, ws, run, chrono::Utc::now(), &recs).await?;
            let n = recs.len() as i32;
            snapshot::finish(&cc.db, ws, run, 1, n, End::Succeeded).await?;
        }
        Err(err) => snapshot::finish(&cc.db, ws, run, 0, 0, End::Failed(err.class)).await?,
    }
    Ok(found)
}

/// POST /workflows/item-onboarding: fields resolved per entity from its template, then a
/// dry-run read per target. A missing required field or an unusable connection blocks that
/// target; a code already in the ERP is shown and will be linked, not created.
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    input: Create,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let rows = repo::entities(&mut *tx, ws, &input.target_entity_ids).await?;
    if rows.len() != input.target_entity_ids.len() {
        return Err(AppError::NotFound);
    }
    if rows.iter().any(|e| e.status != "active") {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "entity_not_active",
            "This entity is paused. Turn it on in group settings first.",
        ));
    }
    let cc = connections::service::ctx(state);
    let fake = matches!(cc.mode, Mode::Fake(_));
    let mut targets = Vec::with_capacity(rows.len());
    for e in &rows {
        let fields = resolve(
            &input.label,
            &input.fields,
            e.defaults.as_ref().unwrap_or(&Value::Null),
        );
        let mut reasons = missing(&e.provider, &fields);
        if conn_reason(&e.connection_status).is_some() {
            reasons.push("connection_inactive".into());
        }
        let mut existing = None;
        // The e2e stack's fake provider reads nothing; ERP targets wait for their gate anyway.
        if reasons.is_empty() && (e.provider == "office" || !fake) {
            let code = fields["code"].as_str().unwrap_or_default();
            match dry_run(&cc, ws, e, code).await? {
                Ok(hit) => existing = hit.map(|i| i.id),
                Err(err) if err.class == ErrorClass::Conflict => {
                    reasons.push("code_not_unique".into())
                }
                Err(_) => reasons.push("connection_inactive".into()),
            }
        }
        targets.push((e.id, fields, reasons, existing));
    }
    let status = if targets.iter().all(|t| !t.2.is_empty()) {
        "blocked"
    } else {
        "draft"
    };
    let fields = Value::Object(input.fields);
    let id =
        repo::insert_proposal(&mut *tx, ws, &input.label, &fields, status, access.user_id).await?;
    for (entity_id, fields, reasons, existing) in &targets {
        let t = NewTarget {
            entity_id: *entity_id,
            fields,
            reasons,
            existing: existing.as_deref(),
        };
        repo::insert_target(&mut *tx, ws, id, &t).await?;
    }
    let answer = answer(&mut tx, ws, id, 201).await?;
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// GET list.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ListQuery,
) -> Result<Paginated<ItemProposal>, AppError> {
    if let Some(s) = &q.status {
        let mut r = Rules::default();
        r.check(
            "status",
            STATUSES.contains(&s.as_str()),
            "The selected status is invalid.",
        );
        r.into_result()?;
    }
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let mut conn = state.db.acquire().await?;
    let rows = repo::page(
        &mut *conn,
        ws,
        None,
        q.status.as_deref(),
        page.size,
        page.offset(),
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    let data = resources(&mut conn, ws, rows).await?;
    Ok(Paginated::new(data, total, page))
}

/// GET one.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<ItemProposal, AppError> {
    let id = parse(id)?;
    let mut conn = state.db.acquire().await?;
    one(&mut conn, ws, id).await
}

/// POST …/submit: a `draft` proposal whose unblocked targets equal `entities` becomes one
/// approval request (no pair, amount 0 `XXX`, fingerprint in SQL). Every target's ERP must have
/// passed its live gate, and another person must be able to approve.
pub async fn submit(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    mut entities: Vec<Uuid>,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let status = repo::lock(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if status != "draft" {
        return Err(changed());
    }
    let targets = repo::targets(&mut *tx, ws, &[id]).await?;
    let pending: Vec<_> = targets.iter().filter(|t| t.status == "pending").collect();
    let mut seen: Vec<Uuid> = pending.iter().map(|t| t.entity_id).collect();
    seen.sort();
    entities.sort();
    if seen != entities {
        return Err(changed());
    }
    if let Some(t) = pending.iter().find(|t| !gate_passed(&t.provider)) {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gate_not_passed",
            &format!(
                "Writing to {} for this workflow is not verified yet.",
                erp_name(&t.provider)
            ),
        ));
    }
    request(&mut tx, ws, id, access.user_id).await?;
    let answer = answer(&mut tx, ws, id, 200).await?;
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// The approval request for a checked proposal, in `tx` (engine tests call this past the gate).
pub async fn request(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
) -> Result<Uuid, AppError> {
    if !eligible_approver_exists(&mut *tx, ws, "integration.approve", Some(user)).await? {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_eligible_approver",
            "Nobody else in this workspace can approve this. Give a second person approval rights first.",
        ));
    }
    let request = repo::submit(&mut *tx, ws, id, user)
        .await?
        .ok_or_else(changed)?;
    let at = EventRef {
        approval_request_id: Some(request),
        ..Default::default()
    };
    let p = json!({ "proposal_id": id, "workflow_key": WORKFLOW_KEY });
    events::record(&mut *tx, ws, at, "proposal", p, EventActor::User(user)).await?;
    Ok(request)
}

/// GET item template (empty until saved).
pub async fn template(state: &AppState, ws: Uuid, entity: &str) -> Result<ItemTemplate, AppError> {
    let entity = parse(entity)?;
    if !repo::entity_exists(&state.db, ws, entity).await? {
        return Err(AppError::NotFound);
    }
    Ok(match repo::template(&state.db, ws, entity).await? {
        Some(t) => ItemTemplate {
            entity_id: t.entity_id,
            defaults: t.defaults,
            updated_at: Some(t.updated_at),
        },
        None => ItemTemplate {
            entity_id: entity,
            defaults: json!({}),
            updated_at: None,
        },
    })
}

/// POST item template (full replace).
pub async fn save_template(
    state: &AppState,
    access: &WorkspaceAccess,
    entity: &str,
    defaults: Map<String, Value>,
) -> Result<(), AppError> {
    let entity = parse(entity)?;
    let saved = repo::save_template(
        &state.db,
        access.workspace_id,
        entity,
        &Value::Object(defaults),
        access.user_id,
    )
    .await?;
    if saved {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}
