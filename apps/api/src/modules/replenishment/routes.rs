//! Replenishment routes. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// List needs `integration.view`; scan, submit and acknowledge `integration.approve` (R-32).
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list))
        .routes(routes!(handlers::scan))
        .routes(routes!(handlers::submit))
        .routes(routes!(handlers::acknowledge))
}
