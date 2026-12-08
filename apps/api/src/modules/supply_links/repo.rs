//! Supply link SQL. Every read is scoped to links the workspace is a side of.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

/// A link as one side sees it, with the other side's name.
pub struct LinkRow {
    pub id: Uuid,
    pub from_workspace_id: Uuid,
    pub to_workspace_id: Uuid,
    pub partner_id: Uuid,
    pub partner_name: String,
    pub partner_display_name: String,
    pub fields: Vec<String>,
    pub granted_at: DateTime<Utc>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// True when `id` is a live workspace.
pub async fn workspace_exists(db: impl PgExecutor<'_>, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM workspaces WHERE id = $1 AND deleted_at IS NULL) AS "ok!""#,
        id
    )
    .fetch_one(db)
    .await
}

/// A live workspace's `(slug, display name)`; the display name as `rows` builds it.
pub async fn workspace_names(
    db: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT name, coalesce(nullif(btrim(profile->>'company_name'), ''), name) AS "display_name!"
           FROM workspaces WHERE id = $1 AND deleted_at IS NULL"#,
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| (r.name, r.display_name)))
}

/// Insert a pending link; its id.
pub async fn insert(
    db: impl PgExecutor<'_>,
    from: Uuid,
    to: Uuid,
    fields: &[String],
    by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO supply_links (from_workspace_id, to_workspace_id, fields, granted_by)
         VALUES ($1, $2, $3, $4) RETURNING id",
        from,
        to,
        fields,
        by,
    )
    .fetch_one(db)
    .await
}

/// Which links a list returns; `None` = any.
#[derive(Clone, Copy, Default)]
pub struct Filter<'a> {
    pub id: Option<Uuid>,
    /// `pending`, `live` or `revoked`.
    pub status: Option<&'a str>,
    /// `outgoing` (this workspace granted it) or `incoming`.
    pub direction: Option<&'a str>,
}

impl Filter<'_> {
    /// Just the link `id`.
    pub fn id(id: Uuid) -> Self {
        Self {
            id: Some(id),
            ..Self::default()
        }
    }
}

/// Links `workspace_id` is a side of matching `f`, newest first, and the count.
pub async fn list(
    db: &sqlx::PgPool,
    workspace_id: Uuid,
    f: Filter<'_>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<LinkRow>, i64), sqlx::Error> {
    let rows = rows(db, workspace_id, f, limit, offset).await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM supply_links
           WHERE (from_workspace_id = $1 OR to_workspace_id = $1)
             AND ($2::uuid IS NULL OR id = $2)
             AND ($3::text IS NULL OR $3 = CASE WHEN revoked_at IS NOT NULL THEN 'revoked'
                                               WHEN accepted_at IS NOT NULL THEN 'live'
                                               ELSE 'pending' END)
             AND ($4::text IS NULL OR ($4 = 'outgoing') = (from_workspace_id = $1))"#,
        workspace_id,
        f.id,
        f.status,
        f.direction,
    )
    .fetch_one(db)
    .await?;
    Ok((rows, total))
}

/// The rows of `list`, without the count (usable inside a transaction).
pub async fn rows(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    f: Filter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<LinkRow>, sqlx::Error> {
    sqlx::query_as!(
        LinkRow,
        "SELECT l.id, l.from_workspace_id, l.to_workspace_id, w.id AS partner_id,
                w.name AS partner_name,
                coalesce(nullif(btrim(w.profile->>'company_name'), ''), w.name)
                    AS \"partner_display_name!\",
                l.fields, l.granted_at, l.accepted_at, l.revoked_at
         FROM supply_links l
         JOIN workspaces w ON w.id = CASE WHEN l.from_workspace_id = $1
                                          THEN l.to_workspace_id ELSE l.from_workspace_id END
         WHERE (l.from_workspace_id = $1 OR l.to_workspace_id = $1)
           AND ($2::uuid IS NULL OR l.id = $2)
           AND ($5::text IS NULL OR $5 = CASE WHEN l.revoked_at IS NOT NULL THEN 'revoked'
                                             WHEN l.accepted_at IS NOT NULL THEN 'live'
                                             ELSE 'pending' END)
           AND ($6::text IS NULL OR ($6 = 'outgoing') = (l.from_workspace_id = $1))
         ORDER BY l.granted_at DESC, l.id DESC LIMIT $3 OFFSET $4",
        workspace_id,
        f.id,
        limit,
        offset,
        f.status,
        f.direction,
    )
    .fetch_all(db)
    .await
}

/// Accept a pending link addressed to `to`; false when it isn't pending.
pub async fn accept(
    db: impl PgExecutor<'_>,
    id: Uuid,
    to: Uuid,
    by: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE supply_links SET accepted_by = $3, accepted_at = now()
         WHERE id = $1 AND to_workspace_id = $2 AND accepted_at IS NULL AND revoked_at IS NULL",
        id,
        to,
        by,
    )
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Revoke a link `workspace_id` is a side of (a revoked one stays as it was).
pub async fn revoke(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE supply_links SET revoked_by = $3, revoked_at = now()
         WHERE id = $1 AND (from_workspace_id = $2 OR to_workspace_id = $2)
           AND revoked_at IS NULL",
        id,
        workspace_id,
        by,
    )
    .execute(db)
    .await?;
    Ok(())
}
