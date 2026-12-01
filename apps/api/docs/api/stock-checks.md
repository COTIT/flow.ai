# Cross-system stock check (WF-04)

Contract: `docs/integrations/contracts.md` §11.8 (stock), §11.3 (review cases), §11.19. Read-only: nothing is adjusted in Odoo or NetSuite (D-44). Only on-hand stock is compared (D-41).

## How a check runs

- Job `wf04_stock_check` (hourly): the system run queues one job per active `wf04_stock` pair (dedupe `wf04_stock_check:<pair>`, concurrency `netsuite:<netsuite connection>`). The pair job finishes the pair's oldest `running` check (one queued by the run-now route), or starts one.
- Odoo read (`search_read` only, one `ext_read_runs` row): each mapped product's `uom_id` (`product.product`), the scope locations' `usage` (`stock.location`), and the quants (`stock.quant`) of the mapped products in exactly the scope locations (paged).
- NetSuite read (GET only, one `ext_read_runs` row): `GET /inventoryItem/{id}?expandSubResources=true` per mapped item; the `locations` element of each scope location gives `quantityOnHand`. A 404 means the item is gone (`item_not_found`).
- One SQL statement compares every (product mapping × location scope):
  - Odoo on hand = Σ `stock.quant.quantity` over the scope's exact Odoo locations with usage `internal`; NetSuite on hand = the location's `quantityOnHand`; `diff = odoo − netsuite`;
  - result, first that applies: `unit_unmapped` (the product's Odoo unit has no `uom` mapping on the pair), `stale` (a side was read longer ago than `stock_freshness_minutes`), `not_expected_equal` (scope `expected_equal = false`), `discrepancy` + `item_not_found`, `qty_unknown` (Zoho target only: Zoho gave `""` or no row for the location; target quantity null, no case; contracts §12.10), `equal`, `within_threshold` (`|diff| ≤ stock_threshold`), `discrepancy`.
- A `discrepancy` opens (or refreshes) one case `stock_discrepancy` per subject `stock:<scope>:<mapping>`; for up to 50 discrepancy lines per check the last 20 done `stock.move.line` rows into or out of the scope are read as explanations and cited in the evidence. A later `equal`/`within_threshold` closes the case `resolved_verified`; a removed mapping or scope closes it `superseded`.
- A permanent read failure (401, 403, bad connection) fails the check with its class; a 429 or 5xx retries; the last attempt fails the check with `transient`.

UNVERIFIED: NetSuite `locations` sublist shape and the unit of its quantities (L9), NetSuite read permission (L13), Odoo `'|'` domain over JSON-2 (L11 step).

## Pair settings

`POST …/integrations/pairs` accepts `workflow_key: "wf04_stock"` (Odoo source, NetSuite target). Config: `stock_freshness_minutes` int 1..1440 (default 60), `stock_threshold` decimal string ≥ 0 (default `"0"`). Products and units are mapped with the existing mapping routes (`product`: Odoo `product.product` id → NetSuite `inventoryItem` id; `uom`: Odoo unit id).

## Routes

| method + path | permission | notes |
|---|---|---|
| GET `/v1/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes` | `integration.view` | `{"data":[{"id","odoo_location_ids","netsuite_location_id","expected_equal","label"}]}` |
| POST `…/integrations/pairs/{pair}/stock-scopes` | `integration.manage` | `{"scopes":[{"odoo_location_ids":["8"],"netsuite_location_id":"3","expected_equal":false,"label":"Main WH"}]}`; upsert by NetSuite location, absent ones deleted; 409 `scope_in_use` when a removed scope has check history; 422 ids (Odoo digits, 1..50; NetSuite `[0-9A-Za-z_-]`, one per scope), label 1..100 |
| POST `…/workflows/stock-checks` | `integration.view` | `{"pair_id"}` + `Idempotency-Key`; 202 `{"data":{"stock_check_id"}}`; a running check of the pair answers with its id (no second job); 404 unknown pair |
| GET `…/workflows/stock-checks?pair=&page=&page_size=` | `integration.view` | newest first, no lines; `counts` per result from SQL; `error_category` (never the raw class); 422 bad pair id |
| GET `…/workflows/stock-checks/{stock_check}?result=` | `integration.view` | with `lines` (`item_label`, `scope_label`, quantities as strings, fetch times, `result`, `reasons`, `case_id`); 422 unknown result |

Review cases: `GET …/review-cases?workflow_key=wf04_stock`, `POST …/review-cases/{case}/decide` (Office labels `accept` "Explained"). Decide on a WF-04 case checks status and that no newer check refreshed the case (409 `snapshot_stale`); Odoo is not re-read.

Every route answers 404 for another workspace's pair or check.
