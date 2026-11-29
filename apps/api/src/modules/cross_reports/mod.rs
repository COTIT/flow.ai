//! WF-05 cross-ERP reports over the HTTP edge (contracts §11.9): templates, runs, saved
//! definitions. The job in `workflows::wf05_report` does the reading and the join.

pub mod dto;
pub mod handlers;
pub mod repo;
pub mod routes;
pub mod service;
