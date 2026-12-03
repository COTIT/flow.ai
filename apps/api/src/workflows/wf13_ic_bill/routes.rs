//! WF-13 routes, mounted under /v1. Reads need `integration.view`; scan and submit
//! `integration.approve`. Approve / reject stay the approvals routes.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list))
        .routes(routes!(handlers::scan))
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::submit))
}
