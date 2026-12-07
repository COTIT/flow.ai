//! SQL for `user_nav_prefs`: read, replace pins, record a visit. Always keyed by workspace + user.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::modules::nav_prefs::dto::NavPrefs;

/// Caller's prefs; `None` before their first write.
pub async fn get(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
) -> Result<Option<NavPrefs>, sqlx::Error> {
    sqlx::query_as!(
        NavPrefs,
        "SELECT pins, recent FROM user_nav_prefs WHERE workspace_id = $1 AND user_id = $2",
        workspace_id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// Replace the caller's pins; recent pages stay.
pub async fn set_pins(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
    pins: &[String],
) -> Result<NavPrefs, sqlx::Error> {
    sqlx::query_as!(
        NavPrefs,
        "INSERT INTO user_nav_prefs (workspace_id, user_id, pins) VALUES ($1, $2, $3)
         ON CONFLICT (workspace_id, user_id) DO UPDATE
             SET pins = EXCLUDED.pins, updated_at = now()
         RETURNING pins, recent",
        workspace_id,
        user_id,
        pins,
    )
    .fetch_one(db)
    .await
}

/// Put `href` first in recent pages, drop its older copy, keep the 8 newest. One statement, so
/// two tabs visiting at once can't lose each other's entry.
pub async fn record_visit(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
    href: &str,
) -> Result<NavPrefs, sqlx::Error> {
    sqlx::query_as!(
        NavPrefs,
        "INSERT INTO user_nav_prefs (workspace_id, user_id, recent) VALUES ($1, $2, ARRAY[$3::text])
         ON CONFLICT (workspace_id, user_id) DO UPDATE
             SET recent = (ARRAY[$3::text] || array_remove(user_nav_prefs.recent, $3::text))[1:8],
                 updated_at = now()
         RETURNING pins, recent",
        workspace_id,
        user_id,
        href,
    )
    .fetch_one(db)
    .await
}
