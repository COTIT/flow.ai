//! Party routes, mounted under /v1. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{AppState, integrations::parties::handlers};

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::search, handlers::create))
        .routes(routes!(handlers::add_link))
        .routes(routes!(handlers::decide))
        .routes(routes!(handlers::scan))
}
