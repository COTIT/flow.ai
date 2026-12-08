//! Nav prefs routes, mounted under /v1. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{AppState, modules::nav_prefs::handlers};

/// Every handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::set_pins))
        .routes(routes!(handlers::record_visit))
}
