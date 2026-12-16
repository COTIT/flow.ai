use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

pub(super) struct Farmer {
    pub id: Uuid,
    pub password_hash: String,
    pub sw: bool,
}

/// Recheck the login phone, registration and live role on both request and verify.
/// Locking the user serializes verification with officer password resets.
pub(super) async fn farmer(
    db: impl PgExecutor<'_>,
    phone: &str,
) -> Result<Option<Farmer>, sqlx::Error> {
    sqlx::query_as!(Farmer,
        r#"SELECT u.id, u.password_hash, (u.locale = 'sw') AS "sw!"
           FROM users u
           WHERE u.phone = $1 AND u.deleted_at IS NULL AND u.email IS NULL AND NOT u.must_change_password
             AND NOT EXISTS (SELECT 1 FROM workspace_members wm WHERE wm.user_id = u.id AND wm.active)
             AND NOT EXISTS (SELECT 1 FROM farm_memberships m WHERE m.user_id = u.id AND m.revoked_at IS NULL AND m.role <> 'farmer')
             AND EXISTS (SELECT 1 FROM farm_memberships m
                 JOIN workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL AND coalesce(w.meta->>'demo', '') <> 'true'
                 JOIN farm_persons p ON p.workspace_id = m.workspace_id AND p.village_id = m.village_id
                    AND p.user_id = u.id AND p.deleted_at IS NULL AND p.phone = u.phone
                 WHERE m.user_id = u.id AND m.role = 'farmer' AND m.revoked_at IS NULL)
           FOR UPDATE OF u"#, phone)
        .fetch_optional(db).await
}

/// Resending rotates the code without renewing the guess budget.
pub(super) async fn put(
    db: impl PgExecutor<'_>,
    user: Uuid,
    nonce: Uuid,
    digest: &[u8],
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query!(
        "INSERT INTO farm_login_otp AS c (user_id, nonce, digest, expires_at)
         VALUES ($1, $2, $3, now() + interval '5 minutes')
         ON CONFLICT (user_id) DO UPDATE SET nonce = excluded.nonce, digest = excluded.digest,
            expires_at = excluded.expires_at, sent_at = now(),
            requests = CASE WHEN c.window_start < now() - interval '15 minutes' THEN 1 ELSE c.requests + 1 END,
            attempts = CASE WHEN c.window_start < now() - interval '15 minutes' THEN 0 ELSE c.attempts END,
            window_start = CASE WHEN c.window_start < now() - interval '15 minutes' THEN now() ELSE c.window_start END
         WHERE c.sent_at <= now() - interval '1 minute'
           AND (c.window_start < now() - interval '15 minutes' OR (c.requests < 3 AND c.attempts < 5))",
        user, nonce, digest
    ).execute(db).await?.rows_affected() == 1)
}

pub(super) struct Challenge {
    pub nonce: Uuid,
    pub digest: Vec<u8>,
}

pub(super) async fn attempt(
    db: impl PgExecutor<'_>,
    user: Uuid,
) -> Result<Option<Challenge>, sqlx::Error> {
    sqlx::query_as!(
        Challenge,
        "UPDATE farm_login_otp SET attempts = attempts + 1
        WHERE user_id = $1 AND attempts < 5 AND expires_at > clock_timestamp() RETURNING nonce, digest",
        user
    )
    .fetch_optional(db)
    .await
}

pub(super) async fn consume(db: impl PgExecutor<'_>, user: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE farm_login_otp SET expires_at = '-infinity'::timestamptz WHERE user_id = $1",
        user
    )
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn prune(db: &PgPool) -> Result<u64, sqlx::Error> {
    Ok(
        sqlx::query!("DELETE FROM farm_login_otp WHERE sent_at < now() - interval '1 hour'")
            .execute(db)
            .await?
            .rows_affected(),
    )
}

#[derive(sqlx::FromRow)]
pub(super) struct Voucher {
    pub phone: String,
    pub body: String,
    pub choice: Uuid,
}

/// Check current consent on enqueue and delivery. A shared phone gets no reminder.
pub(super) async fn voucher(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<Voucher>, sqlx::Error> {
    sqlx::query_as("SELECT u.phone, c.id AS choice,
               CASE WHEN u.locale='sw' THEN n.reminder_sw ELSE n.reminder_en END AS body
           FROM farm_vouchers v
           JOIN farm_survey_responses r ON r.id=v.response_id AND r.deleted_at IS NULL
           JOIN farm_persons p ON p.id=r.person_id AND p.deleted_at IS NULL AND p.workspace_id=v.workspace_id
           JOIN users u ON u.id=p.user_id AND u.phone=p.phone AND u.deleted_at IS NULL AND u.email IS NULL
           JOIN farm_memberships m ON m.workspace_id=v.workspace_id AND m.village_id=v.village_id
             AND m.user_id=u.id AND m.role='farmer' AND m.revoked_at IS NULL
           JOIN workspaces w ON w.id=v.workspace_id AND w.deleted_at IS NULL AND coalesce(w.meta->>'demo', '') <> 'true'
           JOIN LATERAL (SELECT * FROM farm_privacy_notices WHERE workspace_id=w.id ORDER BY revision DESC LIMIT 1) n ON true
           JOIN LATERAL (SELECT * FROM farm_privacy_choices WHERE workspace_id=w.id AND revision=n.revision AND user_id=u.id
               ORDER BY recorded_at DESC,id DESC LIMIT 1) c ON true
           WHERE v.id=$1 AND v.workspace_id=$2 AND v.status='issued' AND v.expires_at>now()
             AND c.accepted AND c.sms AND c.phone=u.phone AND n.reminder_en IS NOT NULL
             AND NOT EXISTS(SELECT 1 FROM farm_persons other WHERE other.workspace_id=w.id AND other.id<>p.id AND other.phone=p.phone AND other.deleted_at IS NULL)
             AND NOT EXISTS(SELECT 1 FROM farm_phone_reviews pr WHERE pr.household_id=v.household_id AND pr.decision IS DISTINCT FROM 'approved')")
        .bind(id).bind(ws).fetch_optional(db).await
}
