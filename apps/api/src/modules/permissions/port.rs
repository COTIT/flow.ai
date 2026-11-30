//! Port for in-process callers (Office provider, workflows): who acts and whether they still may,
//! checked inside the caller's transaction (contracts §15.4, PLAN-OFFICE-NATIVE D-N4).

use std::collections::BTreeMap;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::modules::permissions::{model::Granted, repo};

/// The user a workflow write is done for (the approver), and the execution doing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub user_id: Uuid,
    pub execution_id: Option<Uuid>,
}

/// Why a port call was refused. No HTTP types: callers map it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    NotFound,
    Forbidden,
    /// Field → messages, as the HTTP route would answer.
    Invalid(BTreeMap<String, Vec<String>>),
    Conflict(String),
    Db(String),
}

impl From<sqlx::Error> for PortError {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e.to_string())
    }
}

/// The actor is an active member of `ws` whose grants allow `permission`, read in `conn`'s
/// transaction (a revoked grant committed before this read refuses the write).
pub async fn require(
    conn: &mut PgConnection,
    ws: Uuid,
    actor: &Actor,
    permission: &str,
) -> Result<(), PortError> {
    let access = repo::access(&mut *conn, ws, actor.user_id).await?;
    match access {
        Some(a)
            if a.active
                && Granted::new(a.owner, a.permissions.iter().cloned()).allows(permission) =>
        {
            Ok(())
        }
        _ => Err(PortError::Forbidden),
    }
}
