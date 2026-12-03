//! WF-18 rules: call-backs on open bank-change cases only; the four-eyes close check used by
//! `review_cases_decide` (W-19).

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::repo::{self, NewCallback};
use crate::{
    AppState,
    error::AppError,
    http::workspace::WorkspaceAccess,
    idempotency::{self, Actor, Answer, Key},
};

/// POST a call-back on a WF-18 case: 201 with its id; 404 for any other case.
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    case: &str,
    c: NewCallback,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let case = Uuid::parse_str(case).map_err(|_| AppError::NotFound)?;
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let status = repo::lock_case(&mut tx, ws, case)
        .await?
        .ok_or(AppError::NotFound)?;
    if status != "open" {
        return Err(AppError::Reason {
            status: StatusCode::CONFLICT,
            code: "review_case_already_decided",
            message: "This case was already decided.".into(),
        });
    }
    let id = repo::insert_callback(&mut tx, ws, case, access.user_id, &c).await?;
    let body = serde_json::to_vec(&json!({ "data": { "callback_id": id } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 201, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// `accept` on a WF-18 case needs a confirming call-back recorded by someone other than `user`.
pub async fn check_accept(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    case: Uuid,
    user: Uuid,
) -> Result<(), AppError> {
    match repo::confirmed_by(db, ws, case, user).await? {
        (true, _) => Ok(()),
        (false, true) => Err(AppError::Reason {
            status: StatusCode::FORBIDDEN,
            code: "four_eyes_required",
            message: "Another person must close this case.".into(),
        }),
        (false, false) => Err(AppError::Reason {
            status: StatusCode::CONFLICT,
            code: "callback_required",
            message: "Record a confirming call-back by another person before closing this case."
                .into(),
        }),
    }
}
