# Cross-ERP reports (WF-05)

Read-only reports that join an Odoo snapshot with a NetSuite snapshot (contracts §11.9, §11.17). Nothing is written in either system: Odoo is read with `search_read` only, NetSuite with GET only. Odoo amounts are operational; NetSuite holds the final accounting values (D-52). Verified against the documented contracts (facts packs), not against a live system.

All routes need `Authorization: Bearer <token>`, an active membership of `{workspace}` and `integration.view`. Another workspace's run, pair or definition is 404.

## Templates

| `key` | Left (Odoo) | Right (NetSuite) | Window |
|---|---|---|---|
| `fulfilled_without_invoice` | done outgoing `stock.picking` (`date_done`) | invoices whose `createdFrom` is the NetSuite sales order whose `externalId` is the pair's `so_external_id_template` applied to the Odoo `sale_id` | `date_done` from local midnight of `date_from` to local midnight after `date_to`, workspace `general.timezone` (UTC when unset); bounds computed in SQL |
| `rfq_vs_po` | `purchase.order` in WF-01 eligible states | the NetSuite purchase order WF-01 linked (`external_links`, `linked`) | Odoo `write_date` in the window: "changed in window", not "ordered" |
| `shipped_not_invoiced` (Zoho Inventory single-system pair only) | Zoho sales order lines (`GET /salesorders/{id}`) with `quantity_shipped > quantity_invoiced`; orders `void`/`draft` left out | none: every row is `unmatched`; amount = (shipped − invoiced) × `rate` rounded to the order's `price_precision` in SQL, before discounts and tax | SO `date` (a plain date) from `date_from` to `date_to`; reads stop at the daily call budget or 100 Zoho calls per run (`partial`, `page_limit`) |
| `shipped_not_invoiced` (Sayla Office-only pair) | Posted shipments whose recognition no invoice holds (`shipments::port::unbilled`, in-process) | none: every row is `unmatched`; amount = the recognition net (after discount, before tax) in major units, in SQL; one row per shipment, not per line | shipment accounting date from `date_from` to `date_to` |

Match states: no candidate → `unmatched`; more than one NetSuite sales order (or linked PO) → `ambiguous` (all candidates listed, none picked); one sales order with at least one invoice → `matched` (the row cites the invoices). The row amount is Odoo `amount_untaxed` in the Odoo currency name.

NetSuite invoices are listed with `tranDate ON_OR_AFTER` the earliest matched sales order's `tranDate` (`m/d/yyyy`), `limit` 1000, `offset` a multiple of it, until `hasMore` is false. NetSuite `Date` fields are stored as plain dates, never shifted.

A read stops at 100,000 rows: the run is `partial` with `partial_reason` `row_ceiling` (NetSuite documents this ceiling; for Odoo it is our own cap).

A template that does not read the pair's systems answers 422 on `template_key` ("This report does not fit the systems of the selected pair."); `shipped_not_invoiced` needs a Zoho Inventory or Sayla Office pair, the others an Odoo + NetSuite pair.

Setup: create the pair with `POST …/integrations/pairs` and `workflow_key: "wf05_report"`, activate it, then save its `so_external_id_template` with `POST …/integrations/pairs/{pair}/join-rules/so_external_id_template` (`docs/api/integrations.md`). Office: Settings → Integrations.

Limits: a run covers at most 366 days (years 2000 to 2100). Starting the same report (pair, template, dates) while one is queued or running answers with that run. At most 10 saved definitions per member. NetSuite records read one by one stop at 5,000 per run (`partial`, `page_limit`). Deliveries without a sale order are left out; a sale order's amount counts on its first delivery only.

## GET /v1/workspace/{workspace}/reports/cross/templates

200 `{data: [{key, title, params: ["date_from", "date_to"]}]}`.

## POST /v1/workspace/{workspace}/reports/cross/runs

Body `{template_key, pair_id, date_from, date_to}` (yyyy-mm-dd, `date_from <= date_to`). Any other key fails on `params` (Verzo cannot pass raw filters). Optional `Idempotency-Key`.

202 `{data: {report_run_id}}`; queues job `wf05_report_run`. 404 when the pair is unknown, foreign, inactive or not a report pair. 422 field errors.

## GET /v1/workspace/{workspace}/reports/cross/runs/{run}?match_state=&page=&page_size=

200 `{data: ReportRun}`: `id`, `template_key`, `pair_id`, `status` (`queued` | `running` | `succeeded` | `partial` | `failed`), `partial_reason`, `error_category` (when failed: `transient`, `authorization`, `data`, `conflict`, `missing`, `unknown_outcome`), `tz`, `date_from`, `date_to`, `as_of` (oldest read time of the two snapshots), `totals` (`{currency_ref, match_state, amount, count}` summed in SQL at read time), `counts` (`matched`, `unmatched`, `ambiguous`), `rows` (one page, default 50, max 200; `left` and `right` records with `record_id`, `kind`, `ext_id`, `label`). 422 for an unknown `match_state`.

## POST /v1/workspace/{workspace}/reports/cross/definitions

Body `{template_key, pair_id, params: {date_from, date_to}, saved}`. 201 `{data: {report_definition_id}}`. Saved definitions feed the `cross_erp_exceptions` scheduled report (`docs/api/scheduled_reports.md`).

## GET /v1/workspace/{workspace}/reports/cross/definitions

200 `{data: [{id, template_key, pair_id, params, saved, created_by: {user_id, name}, created_at}]}`, newest first, at most 200.
