//! API integration tests: products, pricing, storefront, assistant, Flow, mail, jobs,
//! integrations and workflows.
//! The suite is split over the `tests/api_*.rs` crates so no single compile outgrows CI's memory
//! (one ~97k-line crate peaked at 15.3 GB). Feature files stay in `tests/api/`; files that call
//! each other's helpers (`crate::other::…`) share a crate. New file: declare it in one crate below;
//! `every_file_is_a_module` in `api_core.rs` fails otherwise.

#[path = "common/mod.rs"]
mod common;

#[path = "api/advisor.rs"]
mod advisor;
#[path = "api/approvals.rs"]
mod approvals;
#[path = "api/approvals_schema.rs"]
mod approvals_schema;
#[path = "api/assistant.rs"]
mod assistant;
#[path = "api/assistant_batches.rs"]
mod assistant_batches;
#[path = "api/assistant_capability_auth.rs"]
mod assistant_capability_auth;
#[path = "api/assistant_gaps.rs"]
mod assistant_gaps;
#[path = "api/assistant_identity.rs"]
mod assistant_identity;
#[path = "api/assistant_mail_recipients.rs"]
mod assistant_mail_recipients;
#[path = "api/assistant_price_import.rs"]
mod assistant_price_import;
#[path = "api/assistant_retention.rs"]
mod assistant_retention;
#[path = "api/cross_reports.rs"]
mod cross_reports;
#[path = "api/discounts.rs"]
mod discounts;
#[path = "api/email_profiles.rs"]
mod email_profiles;
#[path = "api/email_templates.rs"]
mod email_templates;
#[path = "api/files.rs"]
mod files;
#[path = "api/flow_conversations.rs"]
mod flow_conversations;
#[path = "api/flow_scenes.rs"]
mod flow_scenes;
#[path = "api/group_entities.rs"]
mod group_entities;
#[path = "api/imports.rs"]
mod imports;
#[path = "api/integrations.rs"]
mod integrations;
#[path = "api/integrations_schema.rs"]
mod integrations_schema;
#[path = "api/jobs.rs"]
mod jobs;
#[path = "api/load_deals.rs"]
mod load_deals;
#[path = "api/load_jobs.rs"]
mod load_jobs;
#[path = "api/netsuite.rs"]
mod netsuite;
#[path = "api/office_provider.rs"]
mod office_provider;
#[path = "api/pdf_templates.rs"]
mod pdf_templates;
#[path = "api/price_corrections.rs"]
mod price_corrections;
#[path = "api/pricing.rs"]
mod pricing;
#[path = "api/product_brands.rs"]
mod product_brands;
#[path = "api/product_bulk_runs.rs"]
mod product_bulk_runs;
#[path = "api/product_category_link.rs"]
mod product_category_link;
#[path = "api/product_fields.rs"]
mod product_fields;
#[path = "api/product_images.rs"]
mod product_images;
#[path = "api/product_master_guards.rs"]
mod product_master_guards;
#[path = "api/product_variants.rs"]
mod product_variants;
#[path = "api/products.rs"]
mod products;
#[path = "api/quick_search.rs"]
mod quick_search;
#[path = "api/scheduled_reports.rs"]
mod scheduled_reports;
#[path = "api/searches.rs"]
mod searches;
#[path = "api/send_message.rs"]
mod send_message;
#[path = "api/special_offers.rs"]
mod special_offers;
#[path = "api/storefront.rs"]
mod storefront;
#[path = "api/storefront_connections.rs"]
mod storefront_connections;
#[path = "api/storefront_design.rs"]
mod storefront_design;
#[path = "api/storefront_design_edits.rs"]
mod storefront_design_edits;
#[path = "api/storefront_preview_links.rs"]
mod storefront_preview_links;
#[path = "api/webhook_endpoints.rs"]
mod webhook_endpoints;
#[path = "api/webhook_events.rs"]
mod webhook_events;
#[path = "api/wf02_match.rs"]
mod wf02_match;
#[path = "api/wf02_schema.rs"]
mod wf02_schema;
#[path = "api/wf03_schema.rs"]
mod wf03_schema;
#[path = "api/wf04_schema.rs"]
mod wf04_schema;
#[path = "api/wf04_stock.rs"]
mod wf04_stock;
#[path = "api/wf05_schema.rs"]
mod wf05_schema;
#[path = "api/wf06_replenishment.rs"]
mod wf06_replenishment;
#[path = "api/wf06_schema.rs"]
mod wf06_schema;
#[path = "api/wf07_orchestration.rs"]
mod wf07_orchestration;
#[path = "api/wf07_schema.rs"]
mod wf07_schema;
#[path = "api/wf08_dispatch.rs"]
mod wf08_dispatch;
#[path = "api/wf08_schema.rs"]
mod wf08_schema;
#[path = "api/wf09_ic_recon.rs"]
mod wf09_ic_recon;
#[path = "api/wf09_schema.rs"]
mod wf09_schema;
#[path = "api/wf10_in_transit.rs"]
mod wf10_in_transit;
#[path = "api/wf10_schema.rs"]
mod wf10_schema;
#[path = "api/wf11_customer_view.rs"]
mod wf11_customer_view;
#[path = "api/wf11_parties.rs"]
mod wf11_parties;
#[path = "api/wf11_schema.rs"]
mod wf11_schema;
#[path = "api/wf12_close_pack.rs"]
mod wf12_close_pack;
#[path = "api/wf12_schema.rs"]
mod wf12_schema;
#[path = "api/wf13_ic_bill.rs"]
mod wf13_ic_bill;
#[path = "api/wf14_schema.rs"]
mod wf14_schema;
#[path = "api/wf14_vendor_dedupe.rs"]
mod wf14_vendor_dedupe;
#[path = "api/wf15_item_onboard.rs"]
mod wf15_item_onboard;
#[path = "api/wf15_schema.rs"]
mod wf15_schema;
#[path = "api/wf16_ic_order.rs"]
mod wf16_ic_order;
#[path = "api/wf17_credit_exposure.rs"]
mod wf17_credit_exposure;
#[path = "api/wf18_bank_change.rs"]
mod wf18_bank_change;
#[path = "api/wf18_schema.rs"]
mod wf18_schema;
#[path = "api/wf19_access_review.rs"]
mod wf19_access_review;
#[path = "api/wf20_group_ar.rs"]
mod wf20_group_ar;
#[path = "api/wf21_fx_rates.rs"]
mod wf21_fx_rates;
#[path = "api/wf22_return.rs"]
mod wf22_return;
#[path = "api/workflows.rs"]
mod workflows;
