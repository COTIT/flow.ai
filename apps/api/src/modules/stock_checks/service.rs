//! WF-04 rules at the HTTP edge: scopes (manage), run now (one running check per pair), checks.
//! No quantity math here: SQL does it.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        RESULTS, ScopeIn, StockCheck, StockCheckCreated, StockCheckGetQuery, StockCheckLine,
        StockCheckListQuery, StockScope,
    },
    repo::{self, CheckRow},
};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    jobs::repo::enqueue,
    workflows::wf04_stock::{self, repo as engine},
};

const MAX_PAGE: i64 = 200;

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

fn check(r: CheckRow, lines: Option<Vec<StockCheckLine>>) -> StockCheck {
    // every result is present, 0 when absent (contracts §11.8 `counts`)
    let mut counts: BTreeMap<String, i64> = RESULTS.iter().map(|k| ((*k).to_owned(), 0)).collect();
    if let Some(m) = r.counts.as_object() {
        for (k, v) in m {
            counts.insert(k.clone(), v.as_i64().unwrap_or(0));
        }
    }
    StockCheck {
        id: r.id,
        pair_id: r.pair_id,
        definition: r.definition,
        status: r.status,
        error_category: r.error_category,
        freshness_minutes: r.freshness_minutes,
        counts,
        created_at: r.created_at,
        lines,
    }
}

/// GET scopes.
pub async fn scopes(state: &AppState, ws: Uuid, pair: &str) -> Result<Vec<StockScope>, AppError> {
    let pair = parse(pair)?;
    repo::pair_target(&state.db, ws, pair)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(repo::scopes(&state.db, ws, pair).await?)
}

/// POST scopes: upsert by NetSuite location, absent ones deleted; one with history → 409.
pub async fn save_scopes(
    state: &AppState,
    ws: Uuid,
    pair: &str,
    list: Vec<ScopeIn>,
) -> Result<(), AppError> {
    let pair = parse(pair)?;
    let mut tx = state.db.begin().await?;
    repo::pair_target(&mut *tx, ws, pair)
        .await?
        .ok_or(AppError::NotFound)?;
    engine::lock_pair(&mut tx, ws, pair).await?;
    match repo::replace_scopes(&mut tx, ws, pair, &list).await {
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.code().as_deref() == Some("23503")) =>
        {
            return Err(AppError::Reason {
                status: StatusCode::CONFLICT,
                code: "scope_in_use",
                message: "This location pair has check history and cannot be removed.".into(),
            });
        }
        r => r?,
    }
    tx.commit().await?;
    Ok(())
}

/// POST stock-checks: the pair's running check, or a new one and its job (202).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    pair: Option<Uuid>,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let pair = pair.ok_or(AppError::NotFound)?;
    let p = engine::pair(&mut *tx, ws, pair)
        .await?
        .ok_or(AppError::NotFound)?;
    engine::lock_pair(&mut tx, ws, pair).await?;
    let id = match engine::running(&mut *tx, ws, pair).await? {
        Some(id) => id,
        None => {
            let id = engine::insert_check(&mut tx, ws, pair, p.freshness_minutes).await?;
            enqueue(
                &mut tx,
                &wf04_stock::check_job(ws, pair, p.target_connection_id),
            )
            .await?;
            id
        }
    };
    let body = serde_json::to_vec(&json!({ "data": StockCheckCreated { stock_check_id: id } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let answer = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// GET stock-checks.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: StockCheckListQuery,
) -> Result<Paginated<StockCheck>, AppError> {
    let pair = match q.pair.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(p) => Some(
            Uuid::parse_str(p)
                .map_err(|_| AppError::field("pair", "The pair must be a valid id."))?,
        ),
    };
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = repo::checks(
        &state.db,
        ws,
        None,
        pair,
        page.size.min(MAX_PAGE),
        page.offset(),
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter().map(|r| check(r, None)).collect(),
        total,
        page,
    ))
}

/// GET one check with its lines.
pub async fn get(
    state: &AppState,
    ws: Uuid,
    id: &str,
    q: StockCheckGetQuery,
) -> Result<StockCheck, AppError> {
    let result = q.result.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if result.is_some_and(|s| !RESULTS.contains(&s)) {
        return Err(AppError::field("result", "The selected result is invalid."));
    }
    let id = parse(id)?;
    let row = repo::checks(&state.db, ws, Some(id), None, 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&state.db, ws, id, result)
        .await?
        .into_iter()
        .map(|l| StockCheckLine {
            item_label: l.item_label,
            scope_label: l.scope_label,
            odoo_qty: l.odoo_qty,
            netsuite_qty: l.netsuite_qty,
            diff: l.diff,
            odoo_fetched_at: l.odoo_fetched_at,
            netsuite_fetched_at: l.netsuite_fetched_at,
            result: l.result,
            reasons: l.reasons,
            case_id: l.case_id,
        })
        .collect();
    Ok(check(row, Some(lines)))
}
