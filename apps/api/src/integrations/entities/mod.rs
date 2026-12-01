//! Y1 entity registry (contracts §16.4, WF-09 first): legal entities = (connection, company /
//! subsidiary / org) and how each appears in another's books. Customer-declared, never guessed.

pub mod dto;
pub mod handlers;
pub mod repo;
pub mod routes;
pub mod service;
