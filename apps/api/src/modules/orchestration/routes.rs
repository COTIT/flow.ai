//! WF-07 routes. Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use super::handlers;
use crate::AppState;

/// Definitions need `integration.manage` to change and test, `integration.view` to read; runs
/// read with `integration.view`, resume / cancel with `integration.manage`.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::validate))
        .routes(routes!(handlers::create, handlers::list))
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::test))
        .routes(routes!(handlers::publish))
        .routes(routes!(handlers::retire))
        .routes(routes!(handlers::runs))
        .routes(routes!(handlers::run))
        .routes(routes!(handlers::resume))
        .routes(routes!(handlers::cancel))
}
