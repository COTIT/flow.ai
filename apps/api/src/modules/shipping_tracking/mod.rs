//! Parcel tracking that never goes stale (docs/api/shipping.md): provider webhook intake,
//! inbox drain, adaptive sweep, webhook health, Refresh now.

pub mod handlers;
pub mod repo;
pub mod routes;
pub mod service;
