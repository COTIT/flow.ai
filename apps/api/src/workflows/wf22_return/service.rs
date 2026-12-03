//! WF-22 rules at the edge: create from the invoice as read (quantities checked and amounts
//! computed in SQL), list / get, submit for approval (gate, four-eyes, confirmation).

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    GATE, WORKFLOW_KEY,
    dto::{Create, ReturnLine, ReturnListQuery, ReturnProposal, ReturnStep, STATUSES},
    erp, gate_passed, read,
    repo::{self, EntityRow, New, ProposalRow},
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
        wf15_item_onboard::{
            dto::ItemGate,
            erp::{Client, erp_name},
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

fn field(name: &str, message: impl Into<String>) -> AppError {
    let mut r = Rules::default();
    r.add(name, message);
    r.into_result()
        .err()
        .unwrap_or_else(|| AppError::Internal("empty rules".into()))
}

/// Proposals with their steps, in `rows` order (two indexed reads).
async fn resources(
    conn: &mut PgConnection,
    ws: Uuid,
    rows: Vec<ProposalRow>,
) -> Result<Vec<ReturnProposal>, AppError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut steps = repo::steps(&mut *conn, ws, &ids).await?;
    rows.into_iter()
        .map(|p| {
            let mine: Vec<ReturnStep> = steps
                .extract_if(.., |s| s.proposal_id == p.id)
                .map(|s| {
                    let execution = match (
                        s.execution_id,
                        s.execution_status,
                        s.execution_phase,
                        s.execution_updated_at,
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
                                reason: s.execution_reason,
                                resolution: s.execution_resolution,
                                error_class: s.execution_error_class,
                                error_message: s.execution_error_detail,
                                target_ref: s.execution_target_ref,
                                updated_at,
                            })
                        }
                        _ => None,
                    };
                    ReturnStep {
                        gate: ItemGate {
                            id: Some(GATE.to_owned()),
                            passed: gate_passed(),
                        },
                        step: s.step,
                        entity_id: s.entity_id,
                        entity_label: s.entity_label,
                        provider: s.provider,
                        status: s.status,
                        execution,
                        result_ext_id: s.result_ext_id,
                    }
                })
                .collect();
            let lines: Vec<ReturnLine> = serde_json::from_value(p.lines)
                .map_err(|e| AppError::Internal(format!("wf22 lines: {e}")))?;
            Ok(ReturnProposal {
                id: p.id,
                sale_entity_id: p.sale_entity_id,
                sale_entity_label: p.sale_entity_label,
                stock_entity_id: p.stock_entity_id,
                stock_entity_label: p.stock_entity_label,
                invoice_ext_id: p.invoice_ext_id,
                invoice_label: p.invoice_label,
                lines,
                currency_ref: p.currency_ref,
                amount: p.amount,
                status: p.status,
                blocked_reasons: p
                    .blocked_reasons
                    .iter()
                    .map(|r| BlockedReason::parse(r))
                    .collect(),
                approval_request_id: p.approval_request_id,
                requested_by: Person {
                    user_id: p.requested_by,
                    name: p.requester_name,
                },
                steps: mine,
                as_of: p.as_of,
                created_at: p.created_at,
                updated_at: p.updated_at,
            })
        })
        .collect()
}

async fn one(conn: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<ReturnProposal, AppError> {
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

/// Read the invoice of the selling entity into a read run (`invoice` + `invoice_line` records).
/// The fake provider answers with its fixed invoice.
async fn read_invoice(
    cc: &ConnCtx,
    ws: Uuid,
    e: &EntityRow,
    reference: &str,
) -> Result<Result<Uuid, ProviderError>, AppError> {
    let found: Result<Vec<NewRecord>, ProviderError> = if matches!(cc.mode, Mode::Fake(_)) {
        read::fake_invoice(reference)
    } else {
        match Client::load(cc, ws, e.connection_id).await? {
            Ok(c) => read::invoice(&c, &e.scope_ref, reference).await,
            Err(err) => Err(err),
        }
    };
    let run = snapshot::start_run(&cc.db, ws, e.connection_id, WORKFLOW_KEY).await?;
    Ok(match found {
        Ok(records) => {
            snapshot::insert_records(&cc.db, ws, run, chrono::Utc::now(), &records).await?;
            let n = i32::try_from(records.len()).unwrap_or(i32::MAX);
            snapshot::finish(&cc.db, ws, run, 1, n, End::Succeeded).await?;
            Ok(run)
        }
        Err(err) => {
            snapshot::finish(&cc.db, ws, run, 0, 0, End::Failed(err.class)).await?;
            Err(err)
        }
    })
}

/// POST /workflows/returns: reads the invoice from the selling ERP, then builds the proposal in
/// SQL. A line the invoice does not hold, or a quantity above what is left to return, is a 422.
/// A missing item link or counterparty, an unusable connection or a Sayla Office entity blocks
/// the draft. A draft or blocked return of the same invoice is superseded.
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
    let ids = [input.sale_entity_id, input.stock_entity_id];
    let rows = repo::entities(&mut *tx, ws, &ids).await?;
    let find = |id: Uuid| rows.iter().find(|e| e.id == id).ok_or(AppError::NotFound);
    let (sale, stock) = (find(input.sale_entity_id)?, find(input.stock_entity_id)?);
    if rows.iter().any(|e| e.status != "active") {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "entity_not_active",
            "This entity is paused. Turn it on in group settings first.",
        ));
    }
    let cc = connections::service::ctx(state);
    let run = match read_invoice(&cc, ws, sale, &input.invoice).await? {
        Ok(run) => run,
        Err(err) if err.class == ErrorClass::NotFound => {
            return Err(field(
                "invoice_ext_id",
                format!(
                    "No posted invoice with this number was found in {}.",
                    erp_name(&sale.provider)
                ),
            ));
        }
        Err(_) => {
            return Err(field(
                "invoice_ext_id",
                format!(
                    "Sayla could not read this invoice from {}. Check the connection and try again.",
                    erp_name(&sale.provider)
                ),
            ));
        }
    };
    let same = sale.connection_id == stock.connection_id;
    let built = repo::build(
        &mut *tx,
        ws,
        run,
        &input.refs,
        &input.qtys,
        sale.id,
        stock.id,
        same,
    )
    .await?
    .ok_or_else(|| AppError::Internal("wf22 read run without an invoice".into()))?;
    let mut r = Rules::default();
    for (list, name, message) in [
        (
            &built.unknown,
            "invoice_line_ext_id",
            "This invoice has no such line or item.",
        ),
        (
            &built.ambiguous,
            "invoice_line_ext_id",
            "More than one line of this invoice holds this item. Name the line.",
        ),
        (
            &built.twice,
            "invoice_line_ext_id",
            "This line is listed twice.",
        ),
        (
            &built.over,
            "qty",
            "This is more than was invoiced and not yet returned.",
        ),
    ] {
        for n in list {
            r.add(&format!("lines.{}.{name}", n - 1), message);
        }
    }
    let (Some(customer), Some(currency)) = (&built.customer_ext_id, &built.currency_ref) else {
        return Err(field(
            "invoice_ext_id",
            "This invoice has no customer or currency Sayla can read.",
        ));
    };
    r.into_result()?;
    if !repo::supersede(&mut tx, ws, sale.id, &built.invoice_ext_id).await? {
        return Err(field(
            "invoice_ext_id",
            "A return of this invoice is already waiting for approval or running.",
        ));
    }
    let mut reasons = built.reasons.clone();
    for e in [stock, sale] {
        if !erp::supported(&e.provider) {
            reasons.push(format!("provider_not_supported:{}", e.id));
        } else if conn_reason(&e.connection_status).is_some() {
            reasons.push(format!("connection_inactive:{}", e.id));
        }
    }
    let new = New {
        sale: sale.id,
        stock: stock.id,
        run,
        built: &built,
        customer,
        currency,
        reasons: &reasons,
        user: access.user_id,
    };
    // Two creates at the same moment both pass the check above; the one-open index decides.
    let id = match repo::insert(&mut *tx, ws, &new).await {
        Ok(id) => id,
        Err(sqlx::Error::Database(e)) if e.constraint() == Some("return_proposals_one_open") => {
            return Err(field(
                "invoice_ext_id",
                "Another return of this invoice was saved at the same moment. Reload and check it.",
            ));
        }
        Err(e) => return Err(e.into()),
    };
    let answer = answer(&mut tx, ws, id, 201).await?;
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// GET list.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ReturnListQuery,
) -> Result<Paginated<ReturnProposal>, AppError> {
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
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<ReturnProposal, AppError> {
    let id = parse(id)?;
    let mut conn = state.db.acquire().await?;
    one(&mut conn, ws, id).await
}

/// POST …/submit: a `draft` proposal whose two entities equal `entities` becomes one approval
/// request (no pair; amount and fingerprint in SQL). Gate W2-L13 must have passed, and another
/// person must be able to approve.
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
    let steps = repo::steps(&mut *tx, ws, &[id]).await?;
    let mut seen: Vec<Uuid> = steps.iter().map(|s| s.entity_id).collect();
    seen.sort();
    entities.sort();
    if seen != entities {
        return Err(changed());
    }
    if !gate_passed() {
        let erp = steps.first().map_or("the ERP", |s| erp_name(&s.provider));
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gate_not_passed",
            &format!("Writing to {erp} for this workflow is not verified yet."),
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
