# PO, receipt and bill matching (WF-02)

Contract: `docs/integrations/contracts.md` §11.3 (review cases), §11.6 (matching), §11.18. Odoo triad only; the NetSuite triad waits for live gates L7 and L10. Read-only: nothing is written to Odoo or NetSuite and no payment is touched.

## How a PO is checked

- Job `wf02_match_scan` (hourly): the system run queues one job per active `wf02_match` pair with `triad_owner = odoo`; the pair job reads confirmed POs (`state = 'purchase'`) whose `write_date` is after the cursor `wf02_match:<pair>` and queues `wf02_match_po` per PO (dedupe `<pair>:<po_ref>`, concurrency `wf02:<pair>`).
- Zoho Inventory (`triad_owner = zoho_inventory`, single-system pair, contracts §12.8): the scan checks the daily call budget, lists `GET /purchaseorders` (a read run, counted in the budget) and queues POs whose `last_modified_time` is after the cursor plus open POs (not `closed`, `cancelled`, `billed`, `draft`) without a match run in the last 24 hours. The PO job reads `GET /purchaseorders/{id}` and `GET /bills/{id}` per bill; received = line `quantity_received`, billed = SQL sum of bill-line quantities of bills not `void` (any casing; drafts count and are labelled). GET only; over budget the run fails as `transient` without a call. Refs: `zoho_inventory:<connection>:purchaseorder:<id>` / `…:purchaseorder.line:<line_item_id>`.
- `wf02_match_po` reads the PO, its lines, control policies, receipts, bills and bill lines into one `ext_read_runs` row (`search_read` only), then compares every line in one SQL statement:
  - control = ordered when the product's `purchase_method` is `purchase`, else received;
  - tolerance on a base x = `greatest(qty_abs, |x| × qty_pct / 100)` from `match_tolerances` (PO currency; no row = exact);
  - reasons: `currency_mismatch` (a bill in another currency), `over_received`, `over_billed`;
  - result: `mismatch` (any reason), `awaiting_receipt`, `awaiting_bill`, `matched`, `within_tolerance`.
- Same records and tolerances as an earlier run → no new run, no new case.
- A `mismatch` opens one case per line and reason; a later `matched`/`within_tolerance` line closes it `resolved_verified`; a cancelled PO or a vanished line closes it `superseded`.
- A permanent read failure (for example a 403) records a `failed` run with its class; the PO shows `unverifiable`. A 429 retries.

UNVERIFIED until L11: `purchase_method` read through `product.product`; whether a receipt or bill changes the PO `write_date`.

## Routes

| method + path | permission | notes |
|---|---|---|
| GET `/v1/workspace/{workspace}/workflows/matches?pair=&result=&page=&page_size=` | `integration.view` | latest run per PO; 422 unknown result or bad pair id |
| GET `…/workflows/matches/{po_ref}` | `integration.view` | percent-encoded `odoo:<connection>:purchase.order:<id>`; lines with sources; `payment_state` is Odoo's own value |
| POST `…/workflows/matches/{po_ref}/rerun` | `integration.view` | 202 `{"message":"ok"}`; 404 for a PO never matched in this workspace |
| GET `…/review-cases?workflow_key=&status=&page=&page_size=` | `integration.view` | 422 unknown key or status |
| GET `…/review-cases/{case}` | `integration.view` | one case; 404 for an unknown, malformed or foreign id |
| POST `…/review-cases/{case}/decide` | `integration.reconcile` | body `{"decision":"accept"\|"request_correction","reason","snapshot_seen"}` + `Idempotency-Key`; 409 `snapshot_stale` (newer check, PO changed in Odoo, or Odoo unreadable), 409 `review_case_already_decided`, 422 fields |
| GET `…/integrations/pairs/{pair}/tolerances` | `integration.view` | per currency |
| POST `…/integrations/pairs/{pair}/tolerances` | `integration.manage` | full replace `{"tolerances":[{"currency_ref","qty_pct","qty_abs","amount_pct","amount_abs_minor"}]}`; numbers as strings, zero or more; one per currency |

Every route answers 404 for another workspace's PO, case or pair.

A case carries `title`: what it is about in words, from SQL at read time. WF-02: the PO's `name` and the line's product from the snapshot the case cites (`P00042 · Honey 500g`); WF-04: the scope label and the mapped item (`Main WH · Honey`). Null when the snapshot has neither.
