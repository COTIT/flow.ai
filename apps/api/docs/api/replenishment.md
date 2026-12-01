# Low-stock replenishment (WF-06)

Contract: `docs/integrations/contracts.md` §11.10, §11.20. Odoo owns stock and reorder rules; Flow proposes Odoo's own quantity, asks a person to approve, then asks Odoo once to reorder (`stock.warehouse.orderpoint.action_replenish`). Odoo drafts the request for quotation; the purchase approval and the NetSuite purchase order stay WF-01. No payment is touched.

## How proposals are made

- Job `wf06_scan` (hourly): the system run queues one job per active `wf06_replenish` pair (dedupe `wf06_scan:<pair>`, concurrency `wf06:<pair>`); `POST …/replenishment/scan` queues the same job.
- The pair job reads into one `ext_read_runs` row (`search_read` only): orderpoints with `trigger = 'manual'` (automatic ones are Odoo's own, D-62), their products (`uom_id`, `product_tmpl_id`), vendor prices (`product.supplierinfo`), currency decimals, and open RFQ lines (`draft`, `sent`, `to approve`). NetSuite: `GET inventoryItem/{id}` of each product mapped on the pair, body `quantityOnOrder` (all locations; a failed read leaves the hint "not checked").
- One SQL statement makes or refreshes one proposal per orderpoint with `qty_to_order > 0`:
  - `qty` = Odoo's `qty_to_order` (it already nets open RFQs and confirmed POs);
  - estimate vendor: the orderpoint's pinned vendor price, else a valid price for this quantity (largest `min_qty`, then lowest price); `est_cost = round(price × qty, currency decimals)` in SQL, labelled estimate;
  - blocked reasons: `missing_supplier` (no vendor price at all), `rfq_linked_to_netsuite_po` (an open RFQ of the product has a WF-01 link, D-63), `unmapped` (no `product` mapping on the pair), `netsuite_on_order_unacknowledged` (NetSuite on order > 0 and not acknowledged).
- Open `draft`/`blocked` proposals are refreshed; later states are left alone. A proposal whose rule no longer needs stock is `superseded` (a pending request is invalidated). A rejected proposal is not proposed again while Odoo's quantity is unchanged.

## Approval and the write

- `submit` creates an approval request: `workflow_key = 'wf06_replenish'`, `subject_ref` = orderpoint ref, `required_permission = 'integration.approve'`, amount = the estimate in minor units (0 without a price), fingerprint sha256 in SQL. Four eyes: the submitter cannot approve.
- Approve → proposal `executing`, execution queued. Reject or return → `rejected`; resubmit is refused (the next scan proposes again).
- `wf06_execute` (dedupe = execution id): claim or take over, W1 gate, pre-checks (pair active, connection usable, approver still allowed, a fresh read of the rule and the product's open RFQ lines). A rule that is gone, now automatic, or wants another quantity cancels the execution and supersedes the proposal. Then the write intent (attempt row + X4 expectation) is committed, and Odoo is called once with `{"ids":[<orderpoint>]}`.
- Outcome: HTTP 200 → read back; a new or grown draft RFQ line for the product → `succeeded`, proposal `done` with the RFQ ref. An Odoo exception body means nothing was written (JSON-2 transaction): `AccessError` blocks (`permission_denied`, the bot needs `stock.group_stock_manager`), other refusals fail the execution and the proposal (category `data`). No answer, or no Odoo exception body → ambiguous → `wf06_reconcile`.
- `wf06_reconcile` only reads (up to 10 checks with backoff); then a person resolves it with the execution routes (`allow_retry` grants exactly one more call; `close_no_po` closes it and supersedes the proposal).

UNVERIFIED: the model behind orderpoint `supplier_id`, `product_tmpl_id` on `product.product`, the RFQ id in the notification link (observed live, undocumented), Odoo's vendor choice, NetSuite `quantityOnOrder` (L9).

## Routes

| method + path | permission | notes |
|---|---|---|
| GET `/v1/workspace/{workspace}/workflows/replenishment?pair=&status=&page=&page_size=` | `integration.view` | newest first; 422 unknown status or bad pair id |
| POST `…/workflows/replenishment/scan` | `integration.approve` | `{"pair_id"}`; 202 `{"message":"ok"}`; 404 unknown, foreign or non-WF-06 pair |
| POST `…/workflows/replenishment/{proposal}/submit` | `integration.approve` | `Idempotency-Key`; 201 `{"data":{"approval_request_id"}}`; 409 `proposal_state_changed` unless `draft` |
| POST `…/workflows/replenishment/{proposal}/acknowledge` | `integration.approve` | `{"reason"}` (1..2000) + `Idempotency-Key`; 200 `{"data":ReplenishProposal}`; 409 `proposal_state_changed` unless blocked by the NetSuite hint |

Every route answers 404 for another workspace's proposal or pair.

Sayla Office pairs (contracts §15.9): one Office connection is both sides; proposals come from Office stock below its minimum, and an approved proposal becomes one Office draft purchase order (`external_ref` = proposal id) in the same transaction as the execution. The approver also needs `purchaseorder.create`.

Zoho Inventory pairs (contracts §12.12): one Zoho connection is both sides; proposals come from active manual purchase rules per location at or below their reorder level, and an approved proposal becomes one Zoho draft purchase order. A rule whose newest PO sent by Sayla is still open in Zoho (not received, closed, cancelled or billed) gets no new proposal. Each proposal carries `source_provider` (`odoo`, `office`, `zoho_inventory`), the system the rule lives in, so the screen can name it (for example in the `missing_supplier` text).
