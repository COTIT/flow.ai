//! Purchasing port for in-process callers (Office provider, workflows; contracts §15.4). Wraps
//! this module's service/repo code; callers never use those directly.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::modules::permissions::port::PortError;

/// The purchase order tables answer for `ws` (probe; reads no rows).
pub async fn ready(conn: &mut PgConnection, ws: Uuid) -> Result<(), PortError> {
    sqlx::query_scalar!(
        "SELECT id FROM purchase_orders WHERE workspace_id = $1 LIMIT 0",
        ws
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(())
}
