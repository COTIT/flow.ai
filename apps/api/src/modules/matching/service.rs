//! WF-02 rules at the HTTP edge: list and read matches, rerun, review cases and their decide
//! (CAS + source freshness, contracts §11.3), tolerances. No money math here: SQL does it.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        CASE_KEYS, CASE_STATUSES, CaseActor, CaseDecision, CaseListQuery, Decide, MatchDetail,
        MatchLine, MatchListQuery, MatchSource, MatchSummary, RESULTS, ReviewCase, Tolerance,
    },
    repo::{self, CaseRow, SummaryRow},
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
        connections,
        providers::{Mode, SourceClient, odoo, zoho},
    },
    jobs::repo::enqueue,
    workflows::{
        wf02_match,
        wf05_report::read::{ReadError, unreadable},
        wf18_bank_change,
    },
};

const MAX_PAGE: i64 = 200;

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

fn conflict(code: &'static str, message: &str) -> AppError {
    AppError::Reason {
        status: StatusCode::CONFLICT,
        code,
        message: message.into(),
    }
}

fn stale() -> AppError {
    conflict(
        "snapshot_stale",
        "This record changed in the source system after this check. Run the check again before deciding.",
    )
}

fn summary(r: &SummaryRow) -> MatchSummary {
    MatchSummary {
        po_ref: r.po_ref.clone(),
        pair_id: r.pair_id,
        po_name: r.po_name.clone(),
        currency_ref: r.currency_ref.clone(),
        worst_result: r.worst_result.clone(),
        open_cases: r.open_cases,
        as_of: r.as_of,
        run_id: r.run_id,
    }
}

/// GET matches.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    q: MatchListQuery,
) -> Result<Paginated<MatchSummary>, AppError> {
    let result = q.result.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if result.is_some_and(|s| !RESULTS.contains(&s)) {
        return Err(AppError::field("result", "The selected result is invalid."));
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
    let rows = repo::summaries(&state.db, ws, None, pair, result, size, page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.iter().map(summary).collect(),
        total,
        page,
    ))
}

/// GET one PO's latest run.
pub async fn get(state: &AppState, ws: Uuid, po_ref: &str) -> Result<MatchDetail, AppError> {
    let s = repo::summaries(&state.db, ws, Some(po_ref), None, None, 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&state.db, ws, s.run_id).await?;
    let payment_state = match s.read_run_id {
        Some(rr) => repo::payment_state(&state.db, ws, rr).await?,
        None => None,
    };
    Ok(MatchDetail {
        po_ref: s.po_ref,
        pair_id: s.pair_id,
        po_name: s.po_name,
        currency_ref: s.currency_ref,
        worst_result: s.worst_result,
        open_cases: s.open_cases,
        as_of: s.as_of,
        run_id: s.run_id,
        payment_state,
        lines: lines
            .into_iter()
            .map(|l| MatchLine {
                po_line_ref: l.po_line_ref,
                product_label: l.product_label,
                uom_label: l.uom_label,
                control: l.control,
                ordered_qty: l.ordered_qty,
                received_qty: l.received_qty,
                billed_qty: l.billed_qty,
                ordered_amount: l.ordered_amount,
                billed_amount: l.billed_amount,
                draft_billed: l.draft_billed,
                result: l.result,
                reasons: l.reasons,
                sources: serde_json::from_value::<Vec<serde_json::Value>>(l.sources)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|v| {
                        Some(MatchSource {
                            record_id: Uuid::parse_str(v["record_id"].as_str()?).ok()?,
                            kind: v["kind"].as_str()?.to_owned(),
                            ext_id: v["ext_id"].as_str()?.to_owned(),
                            label: v["label"].as_str()?.to_owned(),
                        })
                    })
                    .collect(),
            })
            .collect(),
    })
}

/// POST rerun: queue `wf02_match_po` for a PO this workspace has matched before.
pub async fn rerun(state: &AppState, ws: Uuid, po_ref: &str) -> Result<(), AppError> {
    let s = repo::summaries(&state.db, ws, Some(po_ref), None, None, 1, 0)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let po_id: i64 = po_ref
        .rsplit(':')
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or(AppError::NotFound)?;
    let mut tx = state.db.begin().await?;
    enqueue(&mut tx, &wf02_match::po_job(ws, s.pair_id, po_id, po_ref)).await?;
    tx.commit().await?;
    Ok(())
}

fn case(r: CaseRow) -> ReviewCase {
    let decisions = serde_json::from_value::<Vec<serde_json::Value>>(r.decisions)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|d| {
            Some(CaseDecision {
                decision: d["decision"].as_str()?.to_owned(),
                actor_kind: d["actor_kind"].as_str()?.to_owned(),
                actor: d["user_id"]
                    .as_str()
                    .and_then(|u| Uuid::parse_str(u).ok())
                    .map(|user_id| CaseActor {
                        user_id,
                        name: d["name"].as_str().unwrap_or("").to_owned(),
                    }),
                reason: d["reason"].as_str().map(str::to_owned),
                created_at: serde_json::from_value(d["created_at"].clone()).ok()?,
            })
        })
        .collect();
    ReviewCase {
        id: r.id,
        workflow_key: r.workflow_key,
        pair_id: r.pair_id,
        group_run_id: r.group_run_id,
        entity_id: r.entity_id,
        subject_ref: r.subject_ref,
        reason: r.reason,
        status: r.status,
        read_run_id: r.read_run_id,
        as_of: r.as_of,
        evidence: r.evidence,
        decisions,
        created_at: r.created_at,
        updated_at: r.updated_at,
        title: r.title,
    }
}

/// Workflow keys whose cases `access` may not see (§16.6: WF-18 needs `integration.reconcile`,
/// WF-19 `integration.manage`).
pub fn hidden_keys(access: &WorkspaceAccess) -> Vec<&'static str> {
    let mut out = vec![];
    if !access.allows("integration.reconcile") {
        out.push(wf18_bank_change::WORKFLOW_KEY);
    }
    if !access.allows("integration.manage") {
        out.push("wf19_access_review");
    }
    out
}

/// GET one review case; 404 for an unknown, malformed, foreign or hidden id.
pub async fn case_one(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
) -> Result<ReviewCase, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    repo::cases(
        &state.db,
        ws,
        Some(id),
        None,
        None,
        1,
        0,
        &hidden_keys(access),
    )
    .await?
    .pop()
    .map(case)
    .ok_or(AppError::NotFound)
}

/// GET review cases; a filter on a key the caller may not see is 403.
pub async fn cases(
    state: &AppState,
    access: &WorkspaceAccess,
    q: CaseListQuery,
) -> Result<Paginated<ReviewCase>, AppError> {
    let ws = access.workspace_id;
    let hidden = hidden_keys(access);
    let key = q
        .workflow_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if key.is_some_and(|k| !CASE_KEYS.contains(&k)) {
        return Err(AppError::field(
            "workflow_key",
            "The selected workflow key is invalid.",
        ));
    }
    let status = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if status.is_some_and(|s| !CASE_STATUSES.contains(&s)) {
        return Err(AppError::field("status", "The selected status is invalid."));
    }
    if key.is_some_and(|k| hidden.contains(&k)) {
        return Err(AppError::Forbidden(
            "You do not have permission to see these cases.",
        ));
    }
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = repo::cases(
        &state.db,
        ws,
        None,
        key,
        status,
        page.size.min(MAX_PAGE),
        page.offset(),
        &hidden,
    )
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter().map(case).collect(),
        total,
        page,
    ))
}

/// The PO's `write_date` now; `Err` when Odoo cannot be read (Q7: then the decision is refused).
async fn source_now(
    state: &AppState,
    ws: Uuid,
    connection: Uuid,
    po_ext: &str,
    seen_at: Option<DateTime<Utc>>,
) -> Result<Option<DateTime<Utc>>, ReadError> {
    let row = connections::load(&state.db, ws, connection)
        .await
        .map_err(|_| ReadError::Provider(unreadable("connection")))?;
    if row.provider == "zoho_inventory" {
        let cc = connections::service::ctx(state);
        // fake provider (debug builds only, e2e stack) holds no POs: the snapshot check decides
        if matches!(cc.mode, Mode::Fake(_)) {
            return Ok(seen_at);
        }
        let c = zoho::Client::for_connection(&cc, &row).map_err(ReadError::Provider)?;
        return wf02_match::zoho_read::po_modified(&c, po_ext).await;
    }
    let c: odoo::Client =
        match SourceClient::for_connection(&connections::service::ctx(state), &row) {
            Ok(SourceClient::Odoo(c)) => c,
            // fake provider (debug builds only, e2e stack) holds no POs: the snapshot check decides
            Ok(SourceClient::Fake(_)) => return Ok(seen_at),
            // WF-02 pairs refuse an ERPNext source until EW3 adds its triad read.
            Ok(SourceClient::ErpNext(_)) => {
                return Err(ReadError::Provider(unreadable("ERPNext purchase order")));
            }
            // WF-02 pairs are Odoo-only until N4.
            Ok(SourceClient::Office(_)) => {
                return Err(ReadError::Provider(unreadable("connection")));
            }
            Err(e) => return Err(ReadError::Provider(e)),
        };
    let po_id: i64 = po_ext
        .parse()
        .map_err(|_| ReadError::Provider(unreadable("po id")))?;
    wf02_match::read::po_write_date(&c, po_id).await
}

/// Status, snapshot and source checks before the CAS (contracts §11.3). `now`: the PO's
/// `write_date` read now, None when the cheaper checks already decide.
pub fn check(
    src: &repo::CaseSource,
    seen: Uuid,
    now: Option<Result<Option<DateTime<Utc>>, ReadError>>,
) -> Result<(), AppError> {
    if src.status != "open" {
        return Err(conflict(
            "review_case_already_decided",
            "This case was already decided.",
        ));
    }
    if src.read_run_id != seen {
        return Err(stale());
    }
    match now {
        // Q7: a source that cannot be read, or a PO that is gone, counts as changed.
        Some(Err(_)) | Some(Ok(None)) => Err(stale()),
        Some(Ok(Some(t))) if src.po_modified_at.is_none_or(|at| t > at) => Err(stale()),
        _ => Ok(()),
    }
}

/// POST decide. Order: replay, case + PO of the snapshot seen, source read (outside the tx),
/// then CAS on status and read run in one transaction.
pub async fn decide(
    state: &AppState,
    access: &WorkspaceAccess,
    id: &str,
    input: Decide,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let ws = access.workspace_id;
    {
        let mut tx = state.db.begin().await?;
        if let Some(a) =
            idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
        {
            return Ok(a);
        }
    }
    let src = repo::case_source(&state.db, ws, id, input.snapshot_seen)
        .await?
        .ok_or(AppError::NotFound)?;
    let now = match &src.po_ext_id {
        Some(po) if src.status == "open" && src.read_run_id == input.snapshot_seen => {
            Some(source_now(state, ws, src.connection_id, po, src.po_modified_at).await)
        }
        _ => None,
    };
    check(&src, input.snapshot_seen, now)?;
    if src.workflow_key == wf18_bank_change::WORKFLOW_KEY && input.decision == "accept" {
        wf18_bank_change::service::check_accept(&state.db, ws, id, access.user_id).await?;
    }
    let mut tx = state.db.begin().await?;
    if !repo::decide(
        &mut tx,
        ws,
        id,
        access.user_id,
        &input.decision,
        &input.reason,
        input.snapshot_seen,
    )
    .await?
    {
        let fresh = repo::case_source(&mut *tx, ws, id, input.snapshot_seen).await?;
        return Err(match fresh {
            Some(f) if f.status != "open" => conflict(
                "review_case_already_decided",
                "This case was already decided.",
            ),
            _ => stale(),
        });
    }
    // a hidden case is 404 here too; the error rolls the decision back
    let row = repo::cases(
        &mut *tx,
        ws,
        Some(id),
        None,
        None,
        1,
        0,
        &hidden_keys(access),
    )
    .await?
    .pop()
    .ok_or(AppError::NotFound)?;
    let body = serde_json::to_vec(&json!({ "data": case(row) }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let answer = Answer { status: 200, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// GET tolerances.
pub async fn tolerances(
    state: &AppState,
    ws: Uuid,
    pair: &str,
) -> Result<Vec<Tolerance>, AppError> {
    let pair = parse(pair)?;
    repo::pair_connection(&state.db, ws, pair)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(repo::tolerances(&state.db, ws, pair).await?)
}

/// POST tolerances: full replace.
pub async fn save_tolerances(
    state: &AppState,
    ws: Uuid,
    pair: &str,
    list: Vec<Tolerance>,
) -> Result<(), AppError> {
    let pair = parse(pair)?;
    let mut tx = state.db.begin().await?;
    repo::pair_connection(&mut *tx, ws, pair)
        .await?
        .ok_or(AppError::NotFound)?;
    repo::replace_tolerances(&mut tx, ws, pair, &list).await?;
    tx.commit().await?;
    Ok(())
}
