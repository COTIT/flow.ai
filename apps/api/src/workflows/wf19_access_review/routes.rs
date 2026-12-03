//! WF-19 routes, mounted under /v1. All need `integration.manage` (D-W17); nothing writes to an ERP.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::rights, handlers::update_rights))
        .routes(routes!(handlers::create, handlers::list))
        .routes(routes!(handlers::get))
}
