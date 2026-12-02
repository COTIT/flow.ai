//! WF-17 routes, mounted under /v1. Reads need `integration.view`, limits `integration.manage`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::limits, handlers::update_limits))
        .routes(routes!(handlers::create))
        .routes(routes!(handlers::get))
}
