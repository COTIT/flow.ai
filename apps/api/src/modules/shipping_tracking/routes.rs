//! Tracking routes. Paths live in each handler's `#[utoipa::path]`.

use axum::extract::DefaultBodyLimit;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{AppState, modules::shipping_tracking::handlers};

/// Office routes; each handler runs the workspace permission guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(handlers::shipments_refresh_tracking))
}

/// Provider webhooks (no auth; behind the IP rate limit). EasyPost events are a few KB.
pub fn public() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::shipping_webhook))
        .layer(DefaultBodyLimit::max(64 * 1024))
}
