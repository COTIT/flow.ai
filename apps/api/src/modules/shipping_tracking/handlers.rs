//! HTTP edge for tracking: the provider webhook (no bearer; signature checked with the
//! workspace secret, ids only, always fast) and Refresh now (one rate-limited re-fetch).

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};

use crate::{
    AppState,
    error::AppError,
    http::{
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    modules::{shipments::dto::ShipmentResource, shipping_tracking::service},
};
use uuid::Uuid;

permissions! {
    Get => "shipment.get",
}

/// shipping_webhook: Carrier tracking event for one workspace.
#[utoipa::path(
    post, path = "/shipping/webhooks/{provider}/{workspace}", tag = "shipping",
    operation_id = "shipping_webhook", summary = "Carrier tracking event",
    description = "EasyPost signs with `X-Hmac-Signature` (HMAC-SHA256 of the raw body, workspace webhook secret); the v2 headers are checked when present. Only the event and tracker ids are read; the tracker is re-fetched. Empty 200 whatever the body holds, within EasyPost's 7 s. At most 64 KiB.",
    params(("provider" = String, Path, description = "`easypost` (or `fake` in debug builds)"), ("workspace" = Uuid, Path, description = "Workspace id")),
    request_body(content = String, content_type = "application/json", description = "The provider's event object"),
    responses((status = 200, description = "Received (empty body)")),
)]
pub async fn shipping_webhook(
    State(state): State<AppState>,
    Path((provider, workspace)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    service::receive(&state, &provider, &workspace, &headers, &body).await?;
    Ok(StatusCode::OK)
}

/// shipments_refresh_tracking: Re-fetch a shipment's tracking now.
#[utoipa::path(
    post, path = "/workspace/{workspace}/orders/{order}/shipments/{shipment}/tracking/refresh", tag = "shipments",
    operation_id = "shipments_refresh_tracking",
    summary = "Re-fetch a shipment's tracking now",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("order" = Uuid, Path, description = "Order id"), ("shipment" = Uuid, Path, description = "Shipment id")),
    responses(
        (status = 200, body = Envelope<ShipmentResource>, description = "Shipment with fresh `tracking`"),
        (status = 403, body = MessageBody, description = "Missing permission or inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, order or shipment, or no label"),
        (status = 429, body = MessageBody, description = "Refreshed too recently; `Retry-After`", headers(("Retry-After" = u64, description = "Seconds to wait before retrying"))),
        (status = 503, body = MessageBody, description = "Shipping not configured, or provider unavailable", headers(("Retry-After" = u64, description = "Seconds to wait before retrying"))),
    ),
    security(("bearer" = []))
)]
pub async fn shipments_refresh_tracking(
    State(state): State<AppState>,
    access: Can<Get>,
    Path((_, order, shipment)): Path<(String, String, String)>,
) -> Result<Data<ShipmentResource>, AppError> {
    let id = |raw: &str| Uuid::parse_str(raw).map_err(|_| AppError::NotFound);
    let shipment =
        service::refresh(&state, access.workspace_id, id(&order)?, id(&shipment)?).await?;
    Ok(Data(shipment))
}
