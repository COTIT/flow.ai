//! Optional SMS for phone-only farmer accounts. Never put codes or numbers in job payloads.
mod handlers;
mod provider;
mod repo;
mod service;

pub use provider::FarmSms;
pub(crate) use repo::prune;
pub(crate) use service::{deliver, enqueue};

use crate::AppState;
use utoipa_axum::{router::OpenApiRouter, routes};

pub(crate) fn public() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::request))
        .routes(routes!(handlers::verify))
}

#[cfg(test)]
mod tests;
