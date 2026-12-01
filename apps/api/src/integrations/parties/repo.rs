//! Y2 SQL (contracts §16.5). Every query filters `workspace_id`.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{DecidedBy, Party, PartyLink};

/// One page of party ids (newest label order) and the total.
pub async fn page(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    kind: Option<&str>,
    q: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<Uuid>, i64), sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT p.id, count(*) OVER () AS "total!"
           FROM group_parties p
           WHERE p.workspace_id = $1
             AND ($2::text IS NULL OR p.kind = $2)
             AND ($3::text IS NULL OR p.label ILIKE $3 OR p.id::text ILIKE $3
                  OR EXISTS (SELECT 1 FROM group_party_links l WHERE l.workspace_id = $1
                             AND l.party_id = p.id AND l.ext_id ILIKE $3))
             AND ($4::text IS NULL OR EXISTS (SELECT 1 FROM group_party_links l
                  WHERE l.workspace_id = $1 AND l.party_id = p.id AND l.status = $4))
           ORDER BY p.label, p.id
           LIMIT $5 OFFSET $6"#,
        ws,
        kind,
        q,
        status,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok((rows.into_iter().map(|r| r.id).collect(), total))
}

/// Parties with their links, in the order of `ids`.
pub async fn load(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Party>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT p.id, p.kind, p.label, l.id AS "link_id?", l.entity_id AS "entity_id?",
                  e.legal_name AS "entity_label?", l.ext_id AS "ext_id?",
                  l.match_basis AS "match_basis?", l.status AS "status?",
                  l.decided_by, l.decided_at,
                  NULLIF(trim(concat_ws(' ', u.first_name, u.last_name)), '') AS decider_name,
                  u.email AS "decider_email?"
           FROM unnest($2::uuid[]) WITH ORDINALITY AS want (id, n)
           JOIN group_parties p ON p.workspace_id = $1 AND p.id = want.id
           LEFT JOIN group_party_links l ON l.workspace_id = $1 AND l.party_id = p.id
           LEFT JOIN group_entities e ON e.workspace_id = $1 AND e.id = l.entity_id
           LEFT JOIN users u ON u.id = l.decided_by
           ORDER BY want.n, e.legal_name, l.ext_id"#,
        ws,
        ids,
    )
    .fetch_all(db)
    .await?;
    let mut out: Vec<Party> = Vec::new();
    for r in rows {
        if out.last().is_none_or(|p| p.id != r.id) {
            out.push(Party {
                id: r.id,
                kind: r.kind,
                label: r.label,
                links: vec![],
            });
        }
        let (Some(id), Some(entity_id), Some(last)) = (r.link_id, r.entity_id, out.last_mut())
        else {
            continue;
        };
        last.links.push(PartyLink {
            id,
            entity_id,
            entity_label: r.entity_label.unwrap_or_default(),
            ext_id: r.ext_id.unwrap_or_default(),
            match_basis: r.match_basis.unwrap_or_default(),
            status: r.status.unwrap_or_default(),
            decided_by: r.decided_by.map(|user_id| DecidedBy {
                user_id,
                name: r.decider_name.or(r.decider_email).unwrap_or_default(),
            }),
            decided_at: r.decided_at,
        });
    }
    Ok(out)
}

/// Kind of party `id`, if it is in `ws`.
pub async fn kind(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT kind FROM group_parties WHERE workspace_id = $1 AND id = $2",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// How many of `ids` are entities of `ws`.
pub async fn entities_found(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM group_entities WHERE workspace_id = $1 AND id = ANY($2)"#,
        ws,
        ids
    )
    .fetch_one(db)
    .await
}

/// New manual party.
pub async fn insert_party(
    db: &mut PgConnection,
    ws: Uuid,
    kind: &str,
    label: &str,
    by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO group_parties (workspace_id, kind, label, created_by) VALUES ($1, $2, $3, $4)
         RETURNING id",
        ws,
        kind,
        label,
        by
    )
    .fetch_one(db)
    .await
}

/// Manual confirmed link (unique violation = taken).
pub async fn insert_manual_link(
    db: &mut PgConnection,
    ws: Uuid,
    party: Uuid,
    kind: &str,
    entity: Uuid,
    ext_id: &str,
    by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
             status, decided_by, decided_at)
         VALUES ($1, $2, $3, $4, $5, 'manual', 'confirmed', $6, now())
         RETURNING id",
        ws,
        party,
        kind,
        entity,
        ext_id,
        by
    )
    .fetch_one(db)
    .await
}

/// A link locked for a decision.
pub struct LinkRow {
    pub ext_id: String,
    pub status: String,
}

pub async fn lock_link(
    db: &mut PgConnection,
    ws: Uuid,
    party: Uuid,
    link: Uuid,
) -> Result<Option<LinkRow>, sqlx::Error> {
    sqlx::query_as!(
        LinkRow,
        "SELECT ext_id, status FROM group_party_links
         WHERE workspace_id = $1 AND party_id = $2 AND id = $3 FOR UPDATE",
        ws,
        party,
        link
    )
    .fetch_optional(db)
    .await
}

/// Set a decision (unique violation on confirm = taken).
pub async fn decide(
    db: &mut PgConnection,
    ws: Uuid,
    link: Uuid,
    status: &str,
    by: Uuid,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE group_party_links SET status = $3, decided_by = $4, decided_at = now(), reason = $5,
             updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        ws,
        link,
        status,
        by,
        reason
    )
    .execute(db)
    .await?;
    Ok(())
}

/// `true` when `e` is a unique violation.
pub fn is_unique(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .and_then(|d| d.code())
        .is_some_and(|c| c == "23505")
}
