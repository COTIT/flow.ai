//! WF-18 routes, mounted under /v1. The call-back route needs `integration.reconcile`; nothing
//! writes to an ERP. Cases list and decide through `modules::matching` (§16.6 visibility).

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Routes for this module; each handler runs the workspace guard.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(handlers::create))
}
