//! Dispatch rules at the edge: pair lookup, ERP client, idempotent check and submit. The
//! workflow itself lives in `workflows::wf08_dispatch`.

use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::dto::{
    Check, DispatchExecution, DispatchPlan, DispatchPlanLine, DispatchSummary, DispatchWriteStep,
    ListQuery, STATUSES,
};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::{Mode, SinkClient, SourceClient, zoho as zi},
    },
    modules::scheduled_reports::repo::zone,
    workflows::{
        wf05_report::LIMITS,
        wf08_dispatch::{self as wf08, repo},
    },
};

const MAX_PAGE: i64 = 100;

fn qty(d: rust_decimal::Decimal) -> String {
    d.normalize().to_string()
}

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id.trim()).map_err(|_| AppError::NotFound)
}

fn not_live(erp: &str) -> AppError {
    wf08::erp_error(
        erp,
        &ProviderError {
            class: ErrorClass::Validation,
            detail: format!("this connection is not a live {erp} connection."),
            code: None,
            http_status: None,
        },
    )
}

/// Plan resource; `detail` adds lines and Odoo steps.
async fn resource(
    conn: &mut PgConnection,
    ws: Uuid,
    p: repo::Plan,
    detail: bool,
) -> Result<DispatchPlan, AppError> {
    let tz = zone(&mut *conn, ws).await?;
    let execution = match p.execution_id {
        None => None,
        Some(id) => {
            sqlx::query_as!(
                DispatchExecution,
                "SELECT id, status, reason, error_detail FROM workflow_executions
             WHERE workspace_id = $1 AND id = $2",
                ws,
                id
            )
            .fetch_optional(&mut *conn)
            .await?
        }
    };
    let (lines, steps) = if detail {
        let lines = repo::lines(&mut *conn, ws, p.id).await?;
        let steps = match p.execution_id {
            Some(e) => {
                let n = repo::attempt_no(&mut *conn, ws, e).await?;
                repo::steps(&mut *conn, ws, e, n).await?
            }
            None => vec![],
        };
        (
            Some(
                lines
                    .into_iter()
                    .map(|l| DispatchPlanLine {
                        product_label: l.product_label,
                        uom_label: l.uom_label,
                        open_qty: qty(l.open_qty),
                        reserved_qty: qty(l.reserved_qty),
                        free_now_qty: qty(l.free_now_qty),
                        ship_now_qty: qty(l.ship_now_qty),
                        backorder_qty: qty(l.backorder_qty),
                        expected_at: l.expected_at,
                    })
                    .collect(),
            ),
            Some(
                steps
                    .into_iter()
                    .map(|s| DispatchWriteStep {
                        step: s.step,
                        outcome: s.outcome,
                        sent_at: s.sent_at,
                    })
                    .collect(),
            ),
        )
    } else {
        (None, None)
    };
    let credit = crate::workflows::wf17_credit_exposure::credit_line(&mut *conn, ws, p.id).await?;
    Ok(DispatchPlan {
        credit,
        id: p.id,
        pair_id: p.pair_id,
        order_ref: p.order_ref,
        order_name: p.order_name,
        picking_name: p.picking_name,
        status: p.status,
        blocked_reasons: p.blocked_reasons,
        promised_at: p.promised_at,
        as_of: p.as_of,
        tz,
        options: p.options,
        option: p.option,
        summary: DispatchSummary {
            open_qty: qty(p.open_qty),
            ship_now_qty: qty(p.ship_now_qty),
            backorder_qty: qty(p.backorder_qty),
            expected_at: p.expected_at,
        },
        lines,
        approval_request_id: p.approval_request_id,
        execution,
        steps,
        result: p.result,
        created_at: p.created_at,
        updated_at: p.updated_at,
    })
}

/// The plan as a stored answer, read inside `tx` (the plan is not committed yet).
async fn answer(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    status: u16,
) -> Result<Answer, AppError> {
    let p = repo::get(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let body = serde_json::to_vec(&json!({ "data": resource(tx, ws, p, true).await? }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Answer { status, body })
}

/// POST checks: read the order now (synchronous, Q3), store a plan with its options.
pub async fn check(
    state: &AppState,
    access: &WorkspaceAccess,
    input: Check,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let pair = repo::pair(&mut *tx, ws, input.pair_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !pair.active {
        return Err(wf08::pair_not_active());
    }
    let row = connections::load(&state.db, ws, pair.source_connection_id).await?;
    let cc = connections::service::ctx(state);
    let (source, sink, zoho);
    let erp = if row.provider == "zoho_inventory" {
        if matches!(cc.mode, Mode::Fake(_)) {
            return Err(not_live("Zoho Inventory"));
        }
        zoho = zi::Client::for_connection(&cc, &row)
            .map_err(|e| wf08::erp_error("Zoho Inventory", &e))?;
        let budget = row.config["daily_call_budget"]
            .as_i64()
            .unwrap_or(zi::budget::DEFAULT_DAILY);
        wf08::Erp::Zoho(&zoho, budget)
    } else if row.provider == "netsuite" {
        sink =
            SinkClient::for_connection(&cc, &row).map_err(|e| wf08::erp_error("NetSuite", &e))?;
        match &sink {
            SinkClient::NetSuite(c) => wf08::Erp::NetSuite(c),
            _ => return Err(not_live("NetSuite")),
        }
    } else {
        source =
            SourceClient::for_connection(&cc, &row).map_err(|e| wf08::erp_error("Odoo", &e))?;
        match &source {
            SourceClient::Odoo(c) => wf08::Erp::Odoo(c),
            _ => return Err(not_live("Odoo")),
        }
    };
    let read = wf08::read_order(&state.db, ws, &pair, erp, &input.order, &LIMITS).await?;
    let id = wf08::store_plan(&mut tx, ws, &pair, read, access.user_id).await?;
    let a = answer(&mut tx, ws, id, 201).await?;
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET list.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: ListQuery,
) -> Result<Paginated<DispatchPlan>, AppError> {
    let status = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if status.is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(AppError::field("status", "The selected status is invalid."));
    }
    let pair = match q.pair.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(p) => Some(
            Uuid::parse_str(p)
                .map_err(|_| AppError::field("pair", "The pair must be a valid id."))?,
        ),
    };
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let size = page.size.min(MAX_PAGE);
    let (rows, total) = repo::list(&state.db, ws, pair, status, size, page.offset()).await?;
    let mut conn = state.db.acquire().await?;
    let mut data = Vec::with_capacity(rows.len());
    for p in rows {
        // shortcut: one execution read per row (page ≤ 100); join it in when lists grow.
        data.push(resource(&mut conn, ws, p, false).await?);
    }
    Ok(Paginated::new(data, total, page))
}

/// GET one plan with lines and steps.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<DispatchPlan, AppError> {
    let mut conn = state.db.acquire().await?;
    let p = repo::get(&mut *conn, ws, parse(id)?)
        .await?
        .ok_or(AppError::NotFound)?;
    resource(&mut conn, ws, p, true).await
}

/// POST submit: `wait` closes the plan; a write option asks for approval (four-eyes).
pub async fn submit(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    option: String,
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
    wf08::submit(&mut tx, ws, id, &option, access.user_id).await?;
    let a = answer(&mut tx, ws, id, 200).await?;
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}
