//! Attention route, mounted under /v1. Path lives in the handler's `#[utoipa::path]`.

use super::advisor;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{AppState, modules::attention::handlers};

/// Routes for this module; the handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .route(
            "/workspace/{workspace}/attention/live",
            super::stream::route(),
        )
        .routes(routes!(advisor::advisor, advisor::update))
        .routes(routes!(handlers::summary))
        .routes(routes!(handlers::priorities))
        .routes(routes!(handlers::set_mark))
        .routes(routes!(handlers::delete_mark))
}
