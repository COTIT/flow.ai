//! Published notices are immutable. A new revision needs a fresh, personal decision.
use crate::{
    AppError, AppState,
    error::ValidationErrorBody,
    http::{
        farm::FarmAccess,
        response::{Data, Envelope, MessageBody},
        workspace::NOT_ALLOWED,
    },
};
use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PrivacySettings {
    revision: i32,
    text_en: String,
    text_sw: String,
    reminder_en: Option<String>,
    reminder_sw: Option<String>,
    accepted: bool,
    sms: bool,
    sms_available: bool,
}
#[derive(Deserialize, ToSchema)]
pub struct PublishPrivacyNotice {
    expected_revision: i32,
    text_en: String,
    text_sw: String,
    reminder_en: Option<String>,
    reminder_sw: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct PrivacyChoice {
    revision: i32,
    accepted: bool,
    sms: bool,
}

async fn settings(
    db: impl sqlx::PgExecutor<'_>,
    a: &FarmAccess,
) -> Result<PrivacySettings, AppError> {
    Ok(sqlx::query_as("SELECT coalesce(n.revision,0) AS revision,coalesce(n.text_en,'') AS text_en,coalesce(n.text_sw,'') AS text_sw,
        n.reminder_en,n.reminder_sw,coalesce(c.accepted,false) AS accepted,
        coalesce(c.sms AND c.phone=u.phone,false) AS sms,
        (n.reminder_en IS NOT NULL AND u.phone IS NOT NULL AND u.email IS NULL AND $3) AS sms_available
        FROM users u LEFT JOIN LATERAL (SELECT * FROM farm_privacy_notices WHERE workspace_id=$1 ORDER BY revision DESC LIMIT 1) n ON true
        LEFT JOIN LATERAL (SELECT * FROM farm_privacy_choices WHERE workspace_id=$1 AND user_id=u.id AND revision=n.revision ORDER BY recorded_at DESC,id DESC LIMIT 1) c ON true
        WHERE u.id=$2 AND u.deleted_at IS NULL")
        .bind(a.workspace_id).bind(a.user_id).bind(a.person_id.is_some()).fetch_one(db).await?)
}

#[utoipa::path(get,path="/workspace/{workspace}/farm/privacy",tag="farm_records",
 operation_id="farm_records_privacy",summary="Read the current notice and my own choices",
 params(("workspace"=Uuid,Path,description="Workspace id")),
 responses((status=200,body=Envelope<PrivacySettings>,description="Revision zero means unpublished"),(status=403,body=MessageBody,description="Membership required")),security(("bearer"=[])))]
pub async fn read(
    State(state): State<AppState>,
    access: FarmAccess,
) -> Result<Data<PrivacySettings>, AppError> {
    Ok(Data(settings(&state.db, &access).await?))
}

#[utoipa::path(put,path="/workspace/{workspace}/farm/privacy",tag="farm_records",
 operation_id="farm_records_privacy_publish",summary="Publish a bilingual notice and optional approved pickup reminder",
 params(("workspace"=Uuid,Path,description="Workspace id")),request_body=PublishPrivacyNotice,
 responses((status=200,body=Envelope<PrivacySettings>,description="Published"),(status=403,body=MessageBody,description="Farm admin required"),
 (status=409,body=MessageBody,description="Notice changed"),(status=422,body=ValidationErrorBody,description="Invalid notice")),security(("bearer"=[])))]
pub async fn publish(
    State(state): State<AppState>,
    access: FarmAccess,
    Json(n): Json<PublishPrivacyNotice>,
) -> Result<Data<PrivacySettings>, AppError> {
    if !access.is_admin() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    for v in [&n.text_en, &n.text_sw] {
        if !(1..=10000).contains(&v.trim().chars().count()) {
            return Err(AppError::field(
                "text_en",
                "Both notice translations are required (up to 10000 characters).",
            ));
        }
    }
    if n.reminder_en.is_some() != n.reminder_sw.is_some()
        || [&n.reminder_en, &n.reminder_sw]
            .into_iter()
            .flatten()
            .any(|s| !(1..=320).contains(&s.trim().chars().count()))
    {
        return Err(AppError::field(
            "reminder_en",
            "Provide both reminder translations or neither (up to 320 characters).",
        ));
    }
    let mut tx = access.begin(&state.db).await?;
    super::shared_phone::lock_key(&mut tx, access.workspace_id, "privacy").await?;
    let rows=sqlx::query("INSERT INTO farm_privacy_notices(workspace_id,revision,text_en,text_sw,reminder_en,reminder_sw,published_by)
        SELECT $1,$2::integer+1,$3,$4,$5,$6,$7 WHERE $2=(SELECT coalesce(max(revision),0) FROM farm_privacy_notices WHERE workspace_id=$1)")
        .bind(access.workspace_id).bind(n.expected_revision).bind(n.text_en.trim()).bind(n.text_sw.trim()).bind(n.reminder_en).bind(n.reminder_sw).bind(access.user_id).execute(&mut *tx).await?;
    if rows.rows_affected() == 0 {
        return Err(AppError::Conflict(
            "Privacy notice changed. Reload it before saving.",
        ));
    }
    tx.commit().await?;
    Ok(Data(settings(&state.db, &access).await?))
}

#[utoipa::path(put,path="/workspace/{workspace}/farm/privacy/choice",tag="farm_records",
 operation_id="farm_records_privacy_choose",summary="Record or withdraw my own acceptance and optional pickup reminders",
 params(("workspace"=Uuid,Path,description="Workspace id")),request_body=PrivacyChoice,
 responses((status=200,body=Envelope<PrivacySettings>,description="Saved"),(status=403,body=MessageBody,description="Membership required"),
 (status=409,body=MessageBody,description="Notice changed"),(status=422,body=ValidationErrorBody,description="Invalid choice")),security(("bearer"=[])))]
pub async fn choose(
    State(state): State<AppState>,
    access: FarmAccess,
    Json(c): Json<PrivacyChoice>,
) -> Result<Data<PrivacySettings>, AppError> {
    let mut tx = access.begin(&state.db).await?;
    super::shared_phone::lock_key(&mut tx, access.workspace_id, "privacy").await?;
    let current = settings(&mut *tx, &access).await?;
    if c.revision == 0 || c.revision != current.revision {
        return Err(AppError::Conflict(
            "Privacy notice changed. Reload it before saving.",
        ));
    }
    if c.sms && (!c.accepted || !current.sms_available) {
        return Err(AppError::field(
            "sms",
            "Reminders require acceptance and a linked mobile account.",
        ));
    }
    sqlx::query(
        "INSERT INTO farm_privacy_choices(workspace_id,user_id,revision,accepted,sms,phone)
       SELECT $1,id,$3,$4,$5,CASE WHEN $5 THEN phone END FROM users WHERE id=$2",
    )
    .bind(access.workspace_id)
    .bind(access.user_id)
    .bind(c.revision)
    .bind(c.accepted)
    .bind(c.sms)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Data(settings(&state.db, &access).await?))
}
