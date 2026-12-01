//! Stock (Laravel ERP/Stock): levels per product, warehouse and bin, the movement ledger, and
//! `repo::mutate`, the one stock writer that order flows reuse.

pub mod dto;
pub mod fefo;
pub mod handlers;
pub mod port;
pub mod repo;
pub mod reserve;
pub mod resource;
pub mod routes;
pub mod service;
pub mod sweep;
pub mod value;
