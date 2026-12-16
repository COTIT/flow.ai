//! Survey routes. Paths live in each handler's `#[utoipa::path]`.

use axum::extract::DefaultBodyLimit;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{AppState, modules::farm_surveys::handlers as h};

/// Every handler runs the farm guard.
pub fn private() -> OpenApiRouter<AppState> {
    // Compressed photo answers are base64 in JSON. Keep other routes at the global limit.
    let answer = OpenApiRouter::new()
        .routes(routes!(h::answer))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024));
    OpenApiRouter::new()
        .routes(routes!(h::list, h::create))
        .routes(routes!(h::eligibility))
        .routes(routes!(h::get, h::update, h::delete_draft))
        .routes(routes!(h::set_incentive_cap))
        .routes(routes!(h::copy))
        .routes(routes!(h::swap_questions))
        .routes(routes!(h::add_question))
        .routes(routes!(h::replace_question, h::remove_question))
        .routes(routes!(h::publish))
        .routes(routes!(h::close))
        .merge(answer)
        .routes(routes!(h::submission))
        .routes(routes!(h::request_correction))
        .routes(routes!(h::corrections))
        .routes(routes!(h::results))
        .routes(routes!(h::vouchers))
}
