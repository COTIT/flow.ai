//! Workflow engine contract (WF-01, contracts.md §3-§5.5): execution state helpers with
//! claim/takeover/fencing, append-only events, incidents, job dispatch seam, HTTP routes.

pub mod dispatch;
mod dto;
pub mod events;
pub mod executions;
pub mod fanout;
mod handlers;
pub mod incidents;
pub mod recovery;
mod repo;
pub mod routes;
mod service;
pub mod wf01_purchase;
pub mod wf02_match;
pub mod wf04_stock;
pub mod wf05_report;
pub mod wf06_replenish;
pub mod wf07_custom;
pub mod wf08_dispatch;
pub mod wf09_ic_recon;
pub mod wf10_in_transit;
pub mod wf11_customer_view;
pub mod wf12_close_pack;
pub mod wf13_ic_bill;
pub mod wf14_vendor_dedupe;
pub mod wf15_item_onboard;
pub mod wf16_ic_order;
pub mod wf17_credit_exposure;
pub mod wf18_bank_change;
pub mod wf19_access_review;
pub mod wf20_group_ar;
pub mod wf21_fx_rates;
pub mod wf22_return;

#[cfg(test)]
pub(crate) mod testkit;
