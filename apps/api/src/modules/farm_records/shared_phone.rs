//! Shared contacts never grant access to another person's login or incentives.
use super::{phone::normalize_phone, service::path_id};
use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        farm::FarmAccess,
        json::{Rules, Validate, ValidatedJson},
        list::{Page, Paginated},
        response::{Data, Envelope, Message, MessageBody},
        workspace::NOT_ALLOWED,
    },
};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub const HOLD: &str = "this household needs shared phone approval before receiving incentives";

pub async fn lock_key(c: &mut PgConnection, ws: Uuid, key: &str) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("farm:{ws}:{key}"))
        .execute(c)
        .await?;
    Ok(())
}

pub async fn lock_household(c: &mut PgConnection, household: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT id FROM farm_households WHERE id = $1 FOR UPDATE")
        .bind(household)
        .fetch_one(c)
        .await?;
    Ok(())
}

pub async fn blocked(db: impl PgExecutor<'_>, household: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM farm_phone_reviews
        WHERE household_id = $1 AND decision IS DISTINCT FROM 'approved')",
    )
    .bind(household)
    .fetch_one(db)
    .await
}

/// The caller holds the household lock. A fresh read after taking the phone
/// lock sees a simultaneous registration that committed while we waited.
pub async fn record(
    c: &mut PgConnection,
    access: &FarmAccess,
    household: Uuid,
    person: Uuid,
    phone: &str,
    acknowledged: bool,
) -> Result<(bool, bool), AppError> {
    lock_key(c, access.workspace_id, phone).await?;
    let (shared, same): (bool, bool) = sqlx::query_as(
        "SELECT count(*) > 0, coalesce(bool_or(m.household_id = $3), false)
         FROM farm_persons p JOIN farm_household_members m ON m.person_id = p.id
         JOIN farm_households h ON h.id = m.household_id AND h.deleted_at IS NULL
         WHERE p.workspace_id = $1 AND p.phone = $2 AND p.deleted_at IS NULL AND p.id <> $4",
    )
    .bind(access.workspace_id)
    .bind(phone)
    .bind(household)
    .bind(person)
    .fetch_one(&mut *c)
    .await?;
    if shared && !acknowledged {
        return Err(AppError::field(
            "shared_phone_acknowledged",
            "confirm that the farmer shares this phone number",
        ));
    }
    if shared && !same {
        sqlx::query("INSERT INTO farm_phone_reviews (workspace_id,village_id,household_id,phone,registered_by)
            SELECT workspace_id,village_id,id,$2,$3 FROM farm_households WHERE id = $1 AND workspace_id = $4
            ON CONFLICT (household_id,phone) DO NOTHING")
            .bind(household).bind(phone).bind(access.user_id).bind(access.workspace_id).execute(&mut *c).await?;
    }
    Ok((shared, blocked(c, household).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct ContactCheck {
    /// Contact number to check for shared use before registering a household.
    phone: String,
}

#[derive(Serialize, ToSchema)]
pub struct ContactHint {
    shared: bool,
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/phone-check", tag = "farm_records",
    operation_id = "farm_records_phone_check", summary = "Check a contact in the caller's staff villages",
    params(("workspace" = Uuid, Path, description = "Workspace id")), request_body = ContactCheck,
    responses(
        (status = 200, body = Envelope<ContactHint>, description = "Only exact matches in staff scope"),
        (status = 403, body = MessageBody, description = "Staff access required"),
        (status = 422, body = ValidationErrorBody, description = "Invalid Tanzanian mobile number"),
    ),
    security(("bearer" = []))
)]
pub async fn check(
    State(state): State<AppState>,
    access: FarmAccess,
    Json(input): Json<ContactCheck>,
) -> Result<Data<ContactHint>, AppError> {
    if !access.is_staff() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let scope = access.staff_scope();
    let phone = normalize_phone(&input.phone).map_err(|e| AppError::field("phone", e))?;
    let shared = sqlx::query_scalar("SELECT EXISTS(SELECT FROM farm_persons
        WHERE workspace_id = $1 AND phone = $2 AND deleted_at IS NULL AND ($3 OR village_id = ANY($4)))")
        .bind(access.workspace_id).bind(phone).bind(scope.all).bind(scope.villages).fetch_one(&state.db).await?;
    Ok(Data(ContactHint { shared }))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReviewQuery {
    #[param(value_type = Option<i64>)]
    page: Option<String>,
    #[param(value_type = Option<i64>)]
    page_size: Option<String>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PhoneReview {
    id: Option<Uuid>,
    household_id: Uuid,
    household: String,
    village: String,
    phone_suffix: String,
    created_at: DateTime<Utc>,
    status: String,
    reason: Option<String>,
    can_review: bool,
    #[serde(skip)]
    total: i64,
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/phone-reviews", tag = "farm_records",
    operation_id = "farm_records_phone_reviews", summary = "Review additional households and audit historical shared numbers",
    params(("workspace" = Uuid, Path, description = "Workspace id"),ReviewQuery),
    responses(
        (status = 200, body = Paginated<PhoneReview>, description = "Pending reviews first, with historical records marked read-only"),
        (status = 403, body = MessageBody, description = "Operations or farm administrator access required"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(q): Query<ReviewQuery>,
) -> Result<Json<Paginated<PhoneReview>>, AppError> {
    if !access.manages() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let rows = sqlx::query_as::<_,PhoneReview>(
        "WITH reviews AS (
           SELECT r.id, r.household_id, r.phone, r.created_at, coalesce(r.decision,'pending') AS status,
                  r.reason, r.decision IS NULL AND farm_phone_reviewer_eligible(r, $2) AS can_review
           FROM farm_phone_reviews r WHERE r.workspace_id = $1
           UNION ALL
           SELECT NULL, d.household_id, d.phone, NULL, 'historical', NULL, false
           FROM farm_historical_shared_phones d WHERE d.workspace_id = $1
         )
         SELECT r.id, h.id AS household_id, h.label AS household, v.name AS village,
                right(r.phone, 4) AS phone_suffix, coalesce(r.created_at,h.created_at) AS created_at,
                r.status, r.reason, r.can_review, count(*) OVER () AS total
         FROM reviews r JOIN farm_households h ON h.id = r.household_id AND h.deleted_at IS NULL
         JOIN farm_villages v ON v.id = h.village_id
         ORDER BY (r.status = 'pending') DESC, created_at, h.id, r.phone LIMIT $3 OFFSET $4")
        .bind(access.workspace_id).bind(access.user_id).bind(page.size).bind(page.offset()).fetch_all(&state.db).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Json(Paginated::new(rows, total, page)))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PhoneDecision {
    approve: bool,
    #[schema(value_type = String, max_length = 500)]
    reason: Option<String>,
}
impl Validate for PhoneDecision {
    type Valid = (bool, String);
    fn validate(self, r: &mut Rules) -> Option<Self::Valid> {
        Some((self.approve, r.text("reason", self.reason, 500)))
    }
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/phone-reviews/{review}", tag = "farm_records",
    operation_id = "farm_records_phone_decide", summary = "Approve or reject an additional household",
    params(("workspace" = Uuid, Path, description = "Workspace id"),("review" = Uuid, Path, description = "Review id")),
    request_body = PhoneDecision,
    responses(
        (status = 200, body = MessageBody, description = "Decision recorded"),
        (status = 403, body = MessageBody, description = "Independent operations or farm administrator review required"),
        (status = 404, body = MessageBody, description = "No such review in this workspace"),
        (status = 409, body = MessageBody, description = "A reviewer already decided this case"),
        (status = 422, body = ValidationErrorBody, description = "Missing or invalid decision reason"),
    ),
    security(("bearer" = []))
)]
pub async fn decide(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    ValidatedJson((approve, reason)): ValidatedJson<PhoneDecision>,
) -> Result<Message, AppError> {
    if !access.manages() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let mut tx = access.begin(&state.db).await?;
    let id = path_id(&id)?;
    let (eligible, decided): (bool,bool) = sqlx::query_as(
        "SELECT farm_phone_reviewer_eligible(r, $3), r.decision IS NOT NULL
         FROM farm_phone_reviews r JOIN farm_households h ON h.id = r.household_id AND h.deleted_at IS NULL
         WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE OF r")
        .bind(access.workspace_id).bind(id).bind(access.user_id).fetch_optional(&mut *tx).await?.ok_or(AppError::NotFound)?;
    if !eligible {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    if decided {
        return Err(AppError::Conflict(
            "This shared phone review is already complete.",
        ));
    }
    sqlx::query("UPDATE farm_phone_reviews SET decision = $2, reason = $3, reviewed_by = $4, reviewed_at = now() WHERE id = $1")
        .bind(id).bind(if approve {"approved"} else {"rejected"}).bind(reason).bind(access.user_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Message("ok"))
}
