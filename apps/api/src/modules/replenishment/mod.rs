//! WF-06 replenishment edge (contracts §11.10): list proposals, scan now, submit for approval,
//! acknowledge the NetSuite on-order hint. Approve/reject run through the approvals routes.

mod dto;
mod handlers;
pub(crate) mod repo;
pub mod routes;
mod service;
