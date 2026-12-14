//! Farmer logins (G11): an officer issues a temporary password for a registered person's phone;
//! the farmer signs in with phone + password and must choose their own before anything else
//! counts (surveys refuse a temporary password). Optional SMS sign-in lives in farm_sms.

pub mod dto;
pub mod google;
pub mod handlers;
pub mod repo;
pub mod routes;
pub mod rules;
pub mod service;
