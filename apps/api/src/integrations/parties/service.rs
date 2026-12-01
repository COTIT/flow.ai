//! Y2 rules (contracts §16.5, §16.11, §16.13): search, manual parties and links, decisions. A
//! record has at most one confirmed party (409 `party_link_taken`); nothing is confirmed without a
//! person.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{Decide, NewLink, NewParty, Party},
    repo,
};
use crate::{
    AppState,
    error::AppError,
    http::{list::Page, workspace::WorkspaceAccess},
    idempotency::{self, Actor, Answer, Key},
};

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

/// 409 `party_link_taken`.
pub fn taken() -> AppError {
    conflict(
        "party_link_taken",
        "This record is already linked to another group customer, vendor, item or person.",
    )
}

fn taken_or(e: sqlx::Error) -> AppError {
    if repo::is_unique(&e) {
        taken()
    } else {
        e.into()
    }
}

/// Search filters (validated).
pub struct Search<'a> {
    pub kind: Option<&'a str>,
    pub q: Option<&'a str>,
    pub status: Option<&'a str>,
}

/// One page of parties with links.
pub async fn search(
    state: &AppState,
    ws: Uuid,
    s: Search<'_>,
    page: &Page,
) -> Result<(Vec<Party>, i64), AppError> {
    let (ids, total) = repo::page(
        &state.db,
        ws,
        s.kind,
        s.q,
        s.status,
        page.size,
        page.offset(),
    )
    .await?;
    Ok((repo::load(&state.db, ws, &ids).await?, total))
}

async fn check_entities(state: &AppState, ws: Uuid, links: &[NewLink]) -> Result<(), AppError> {
    let mut ids: Vec<Uuid> = links.iter().map(|l| l.entity_id).collect();
    ids.sort();
    ids.dedup();
    if repo::entities_found(&state.db, ws, &ids).await? != i64::try_from(ids.len()).unwrap_or(0) {
        return Err(AppError::field(
            "entity_id",
            "The selected entity is invalid.",
        ));
    }
    Ok(())
}

/// Manual party with confirmed links (one transaction).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    p: NewParty,
) -> Result<Uuid, AppError> {
    let ws = access.workspace_id;
    check_entities(state, ws, &p.links).await?;
    let mut tx = state.db.begin().await?;
    let id = repo::insert_party(&mut tx, ws, &p.kind, &p.label, access.user_id).await?;
    for l in &p.links {
        repo::insert_manual_link(
            &mut tx,
            ws,
            id,
            &p.kind,
            l.entity_id,
            &l.ext_id,
            access.user_id,
        )
        .await
        .map_err(taken_or)?;
    }
    tx.commit().await?;
    Ok(id)
}

/// Manual confirmed link on an existing party.
pub async fn add_link(
    state: &AppState,
    access: &WorkspaceAccess,
    party: &str,
    l: NewLink,
) -> Result<Uuid, AppError> {
    let ws = access.workspace_id;
    let party = parse(party)?;
    let kind = repo::kind(&state.db, ws, party)
        .await?
        .ok_or(AppError::NotFound)?;
    check_entities(state, ws, std::slice::from_ref(&l)).await?;
    let mut conn = state.db.acquire().await?;
    repo::insert_manual_link(
        &mut conn,
        ws,
        party,
        &kind,
        l.entity_id,
        &l.ext_id,
        access.user_id,
    )
    .await
    .map_err(|e| {
        // same party + entity + record already there (suggested or rejected): also taken
        taken_or(e)
    })
}

/// Confirm or reject one link. `reject` on a confirmed link unlinks it.
pub async fn decide(
    state: &AppState,
    access: &WorkspaceAccess,
    party: &str,
    link: &str,
    d: Decide,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let (party, link) = (parse(party)?, parse(link)?);
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let row = repo::lock_link(&mut tx, ws, party, link)
        .await?
        .ok_or(AppError::NotFound)?;
    if row.ext_id != d.ext_id {
        return Err(AppError::field(
            "ext_id",
            "The record id does not match this link.",
        ));
    }
    let allowed = row.status == "suggested" || (row.status == "confirmed" && !d.confirm);
    if !allowed {
        return Err(conflict(
            "party_link_already_decided",
            "This link was already decided.",
        ));
    }
    let status = if d.confirm { "confirmed" } else { "rejected" };
    repo::decide(
        &mut tx,
        ws,
        link,
        status,
        access.user_id,
        d.reason.as_deref(),
    )
    .await
    .map_err(taken_or)?;
    let party = repo::load(&mut *tx, ws, &[party])
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let body = serde_json::to_vec(&json!({ "data": party }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let answer = Answer { status: 200, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}
