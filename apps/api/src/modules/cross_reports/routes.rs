//! Cross-report routes. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Every route needs `integration.view`.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::templates))
        .routes(routes!(handlers::create_run))
        .routes(routes!(handlers::get_run))
        .routes(routes!(
            handlers::create_definition,
            handlers::list_definitions
        ))
}
