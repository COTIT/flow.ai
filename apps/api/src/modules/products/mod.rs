//! Products (Laravel ERP/Product): catalog CRUD, prices with VAT, price history, default
//! variant, bundles, barcode lookup.

pub mod approval;
pub(crate) mod approval_repo;
pub mod dto;
pub mod handlers;
pub mod port;
pub mod pricing;
pub mod repo;
pub mod resource;
pub mod routes;
pub mod service;
