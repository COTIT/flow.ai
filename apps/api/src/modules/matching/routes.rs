//! Matching routes. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Reads need `integration.view`, decide `integration.reconcile`, tolerance writes `integration.manage`.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list))
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::rerun))
        .routes(routes!(handlers::cases))
        .routes(routes!(handlers::case_one))
        .routes(routes!(handlers::decide))
        .routes(routes!(handlers::tolerances, handlers::save_tolerances))
}
