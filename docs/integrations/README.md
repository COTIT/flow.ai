# Verzo integrations (WF-01)

WF-01: an Odoo 19 draft RFQ goes to a Flow approval, then exactly one NetSuite `purchaseOrder` is created.

- Plan: [PLAN.md](PLAN.md)
- Contracts: [contracts.md](contracts.md)
- Facts packs (documented contract, not observed behaviour): [facts/odoo-19.md](facts/odoo-19.md), [facts/netsuite-rest.md](facts/netsuite-rest.md)
- Sandbox setup and live smoke kit: [SANDBOX.md](SANDBOX.md)
- Wave 2 (multi-ERP groups, research + plan, not built): [WAVE2-PLAN.md](WAVE2-PLAN.md), evidence [research/wave2-sources.md](research/wave2-sources.md); facts round R5 (G1..G12) recorded in the four facts packs under "R5 (wave 2)"; gates W2-L1..W2-L14 below
- Zoho Inventory (third provider, draft): [PLAN-ZOHO.md](PLAN-ZOHO.md), [facts/zoho-inventory.md](facts/zoho-inventory.md) (gates Z-L1..Z-L16), [ZOHO-BROWSER-PROMPT.md](ZOHO-BROWSER-PROMPT.md)
- ERPNext / Frappe v16 (fourth provider, draft): [PLAN-ERPNEXT.md](PLAN-ERPNEXT.md), [facts/erpnext.md](facts/erpnext.md) (gates E-L1..E-L16)
- Sayla Office as a native provider (the deck's "CONTROL", draft N0): [PLAN-OFFICE-NATIVE.md](PLAN-OFFICE-NATIVE.md). Legacy PHP CONTROL 360 (superseded, reference only): [PLAN-CONTROL.md](PLAN-CONTROL.md), [facts/control-360.md](facts/control-360.md).

Wording rule (PLAN §8): until every gate below is passed, say "verified against documented contract", never "integrated with Odoo/NetSuite".

## LIVE gates

A gate passes only when its live test runs green against a real sandbox and its observed blocks are copied into the facts pack. L4 is mandatory for any production claim.

| Gate | What it proves | Test (`apps/api/src/integrations/live.rs`) | Status | Run date | Facts updated |
|---|---|---|---|---|---|
| L1 | Odoo end-to-end read on a real Custom-plan v19 instance | `live_l1_odoo_read` | passed (self-hosted Odoo 19.0-20261123 Community, not a Custom-plan instance) | 2026-11-30 | facts/odoo-19.md: L1 live run, O1, O5, UNVERIFIED 2–5, 8, 10 |
| L2 | NetSuite create / duplicate externalId behaviour | `live_l2_netsuite_create_and_duplicate_external_id` | open | — | — |
| L3 | Required purchaseOrder fields (location/subsidiary) under a real account's features | `live_l3_netsuite_required_fields` | open | — | — |
| L4 | Approval routing (mandatory) | `live_l4_netsuite_approval_routing` | open | — | — |
| L5 | M2M token + permissions on a least-privilege role | `live_l5_netsuite_m2m_least_privilege` | open | — | — |
| L6 | Currency/vendor restrictions | `live_l6_netsuite_currency_vendor_restriction` | open | — | — |
| L11 | Odoo least-privilege read bot reads every R2-O1..O8 model; combined record rules. UNVERIFIED for WF-02 (B2.1): `purchase_method` read through `product.product` (Q1); a receipt or bill bumps `purchase.order.write_date` (Q6) | `live_l11_odoo_ops_reads` | passed (self-hosted Odoo 19.0-20261123 Community); Q1, Q6 (bill create; receipt by earlier shell probe), `'|'` domain VERIFIED | 2026-11-30 | facts/odoo-19-ops.md: "Gate run L11 / L12", R2 #1, #6 |
| L12 | `action_replenish` with the least-privilege write bot | `live_l12_odoo_action_replenish` | passed (self-hosted Odoo 19.0-20261123 Community; write bot with `stock.group_stock_manager`): draft RFQ as OdooBot, second orderpoint merges as one line; no-vendor → HTTP 500 `RedirectWarning` | 2026-11-30 | facts/odoo-19-ops.md: "Gate run L11 / L12", R2 #7 |
| L17 | WF-08 dispatch on Odoo: bot reads the order, `action_assign`, `action_split_transfer` (80/56/24), second split refused, `message_post` + read-back | `live_l17_odoo_dispatch_split` | passed (self-hosted Odoo 19.0-20261123 Community; dispatch bot `stock.group_stock_user` + `sales_team.group_sale_salesman_all_leads`) | 2026-11-30 | facts/odoo-19-ops.md: "Gate run L17", R4 #3–#5 |
| W2-L1 | Odoo GL lines (`account.move.line`, `account.account`) read with the least-privilege bot; SQL trial balance equals Odoo's figures on the L1 database (R5 G1, G5, G9, G10) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L2 | NetSuite SuiteQL GL columns + permissions; `currencyRate` SuiteQL columns (R5 G2, G10) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L3 | ERPNext GL Entry list + Trial Balance `frappe.desk.query_report.run` call (R5 G3) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L4 | NetSuite intercompany transfer order + item receipt reads (OneWorld); paired intercompany field (R5 G12) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L5 | Odoo draft vendor bill (`in_invoice`) create + lookup by handle; no duplicate on retry (R5 G4, G6) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L6 | NetSuite standalone `vendorBill` create with `externalId`, duplicate behaviour; which vendor tax-id field is filled (R5 G5, G6) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L7 | ERPNext draft Purchase Invoice with correlation field (R5 G6) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L8 | Zoho bill create + lookup by `bill_number` / `reference_number`; contact tax-id field per edition; foreign-currency bill `exchange_rate` direction (R5 G5, G6, G10) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L9 | NetSuite Entity Bank Details record readable over REST/SuiteQL | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L10 | Item create per platform + find-existing; ERPNext Contact email fields (R5 G5, G7) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L11 | Sales order create per platform + correlation lookup; customer tax-id field (NetSuite, Zoho) (R5 G5, G8) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L12 | NetSuite employee roles read | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L13 | Return + credit documents per platform; unapplied amount on payments (NetSuite, Zoho, ERPNext) (R5 G9, G11) | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
| W2-L14 | Odoo Online **Custom** plan instance works with the same bot setup | not written yet (V6; name frozen in contracts.md §13) | open | — | — |
