//! Workflow routes (executions, incidents). Paths live in each handler's `#[utoipa::path]`.

use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppState,
    workflows::{handlers, wf11_customer_view::handlers as wf11},
};

/// Each handler checks its integration permission; four-eyes runs in the service.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list))
        .routes(routes!(handlers::get))
        .routes(routes!(handlers::retry))
        .routes(routes!(handlers::resolve))
        .routes(routes!(handlers::incidents))
        .routes(routes!(handlers::get_incident))
        .routes(routes!(handlers::verify_incident))
        .routes(routes!(handlers::resolve_incident))
        .routes(routes!(wf11::create, wf11::list))
        .routes(routes!(wf11::get))
}
