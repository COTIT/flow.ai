//! Y5 group chart (contracts §16.7, WF-12): the group's own accounts and, per entity, which group
//! account each ERP account rolls into. Declared by group finance, never guessed.

pub mod dto;
pub mod handlers;
pub mod repo;
pub mod routes;
pub mod service;
