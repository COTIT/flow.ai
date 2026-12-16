//! Bounded evidence for an order. No public image URLs or catalogue exposure.
use crate::{
    AppError, AppState,
    error::ValidationErrorBody,
    http::{
        farm::FarmAccess,
        response::{Data, Envelope, MessageBody},
        workspace::NOT_ALLOWED,
    },
};
use axum::{
    Json,
    extract::{Path, State},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct AddDemandPhoto {
    pub id: Uuid,
    pub caption: String,
    /// Base64 JPEG, at most 300 KB after decoding.
    pub jpeg: String,
}
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct DemandPhoto {
    id: Uuid,
    caption: String,
    jpeg: String,
    created_at: DateTime<Utc>,
}
#[derive(Serialize, ToSchema)]
pub struct DemandPhotos {
    photos: Vec<DemandPhoto>,
}

fn scope(access: &FarmAccess, demand: &str) -> Result<Uuid, AppError> {
    if !access.manages() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    Uuid::parse_str(demand).map_err(|_| AppError::NotFound)
}

#[utoipa::path(get,path="/workspace/{workspace}/farm/buyer-demands/{demand}/photos",tag="farm_market",
 operation_id="farm_market_demand_photos",summary="Read the demand's private photos",
 params(("workspace"=Uuid,Path,description="Workspace id"),("demand"=Uuid,Path,description="Demand id")),
 responses((status=200,body=Envelope<DemandPhotos>,description="Demand evidence"),
 (status=403,body=MessageBody,description="Managers only"),(status=404,body=MessageBody,description="Unknown demand")),security(("bearer"=[])))]
pub async fn list(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, demand)): Path<(String, String)>,
) -> Result<Data<DemandPhotos>, AppError> {
    let id = scope(&access, &demand)?;
    let ws = access.workspace_id;
    super::service::demand(&state, &access, &demand).await?;
    let photos=sqlx::query_as("SELECT p.id,p.caption,replace(encode(p.jpeg,'base64'),chr(10),'') AS jpeg,p.created_at FROM farm_demand_photos p JOIN farm_buyer_demands d ON d.id=p.demand_id WHERE d.workspace_id=$1 AND d.id=$2 AND d.deleted_at IS NULL ORDER BY p.created_at DESC,p.id")
      .bind(ws).bind(id).fetch_all(&state.db).await?;
    Ok(Data(DemandPhotos { photos }))
}

#[utoipa::path(post,path="/workspace/{workspace}/farm/buyer-demands/{demand}/photos",tag="farm_market",
 operation_id="farm_market_demand_add_photo",summary="Add a captioned JPEG to an open demand",
 params(("workspace"=Uuid,Path,description="Workspace id"),("demand"=Uuid,Path,description="Demand id")),request_body=AddDemandPhoto,
 responses((status=200,body=Envelope<DemandPhoto>,description="Saved or replayed"),
 (status=403,body=MessageBody,description="Managers only"),(status=404,body=MessageBody,description="Unknown demand"),
 (status=409,body=MessageBody,description="Closed, full or conflicting photo"),(status=422,body=ValidationErrorBody,description="Invalid image or caption")),security(("bearer"=[])))]
pub async fn add(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, demand)): Path<(String, String)>,
    Json(input): Json<AddDemandPhoto>,
) -> Result<Data<DemandPhoto>, AppError> {
    let id = scope(&access, &demand)?;
    let caption = input.caption.trim();
    if caption.is_empty() || caption.chars().count() > 200 {
        return Err(AppError::field(
            "caption",
            "Enter a caption of up to 200 characters.",
        ));
    }
    let bytes = (input.jpeg.len() <= 400000)
        .then(|| STANDARD.decode(&input.jpeg).ok())
        .flatten()
        .filter(|b| {
            b.ends_with(&[0xff, 0xd9])
                && crate::modules::farm_documents::service::content_type(b) == Some("image/jpeg")
        })
        .ok_or_else(|| AppError::field("jpeg", "Choose a JPEG of at most 300 KB."))?;
    let mut tx = access.begin(&state.db).await?;
    let open:bool=sqlx::query_scalar("SELECT status='open' AND window_end >= (now() AT TIME ZONE 'Africa/Dar_es_Salaam')::date FROM farm_buyer_demands WHERE workspace_id=$1 AND id=$2 AND deleted_at IS NULL FOR UPDATE")
       .bind(access.workspace_id).bind(id).fetch_optional(&mut *tx).await?.ok_or(AppError::NotFound)?;
    let replay=sqlx::query_scalar::<_,DateTime<Utc>>("SELECT created_at FROM farm_demand_photos WHERE demand_id=$1 AND id=$2 AND jpeg=$3 AND caption=$4 AND added_by=$5")
       .bind(id).bind(input.id).bind(&bytes).bind(caption).bind(access.user_id).fetch_optional(&mut *tx).await?;
    let created_at = if let Some(at) = replay {
        at
    } else {
        if !open {
            return Err(AppError::Conflict("This demand is no longer open."));
        }
        sqlx::query_scalar("INSERT INTO farm_demand_photos (id,demand_id,caption,jpeg,added_by) SELECT $1,$2,$3,$4,$5 WHERE (SELECT count(*) FROM farm_demand_photos WHERE demand_id=$2)<3 ON CONFLICT DO NOTHING RETURNING created_at")
       .bind(input.id).bind(id).bind(caption).bind(bytes).bind(access.user_id).fetch_optional(&mut *tx).await?.ok_or(AppError::Conflict("Photo already used or the three-photo limit was reached."))?
    };
    tx.commit().await?;
    Ok(Data(DemandPhoto {
        id: input.id,
        caption: caption.into(),
        jpeg: input.jpeg,
        created_at,
    }))
}
