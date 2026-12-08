//! Order routes. Paths live in each handler's `#[utoipa::path]`.

use axum::extract::DefaultBodyLimit;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppState,
    modules::orders::{fake_pay, handlers, storefront, webhook},
};

/// Office routes; each handler runs the workspace guard and its `order.*` permission.
pub fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list, handlers::create))
        .routes(routes!(handlers::get, handlers::update, handlers::delete))
        .routes(routes!(handlers::confirm))
        .routes(routes!(handlers::pick))
        .routes(routes!(handlers::complete))
        .routes(routes!(handlers::cancel))
        .routes(routes!(handlers::returns))
        .routes(routes!(handlers::invoice))
        .routes(routes!(handlers::refund))
        .routes(routes!(handlers::events))
        .routes(routes!(handlers::sales_summary))
}

/// Web shop routes (`/storefront/orders`); each handler checks the key's `checkout:write`.
pub fn storefront() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(storefront::create))
        .routes(routes!(storefront::get))
        .routes(routes!(storefront::payment))
        .routes(routes!(storefront::shipping_options))
}

/// Provider webhooks (no auth; `build_app` puts them behind the IP rate limit). Stripe sends
/// the whole object (3 to 8 KB): 64 KiB like the JSON routes.
pub fn public() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(webhook::receive))
        .routes(routes!(webhook::receive_any))
        .routes(routes!(fake_pay::page, fake_pay::decide))
        .layer(DefaultBodyLimit::max(64 * 1024))
}
