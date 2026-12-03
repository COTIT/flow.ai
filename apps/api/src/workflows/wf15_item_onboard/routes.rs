//! WF-15 routes, mounted under /v1. Reads need `integration.view`, proposals
//! `integration.approve`, templates `integration.manage`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::create, handlers::list))
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::submit))
        .routes(routes!(handlers::template, handlers::save_template))
}
