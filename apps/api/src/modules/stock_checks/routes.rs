//! Stock routes. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Reads and run-now need `integration.view`, scope writes `integration.manage`.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::scopes, handlers::save_scopes))
        .routes(routes!(handlers::create, handlers::list))
        .routes(routes!(handlers::get))
}
