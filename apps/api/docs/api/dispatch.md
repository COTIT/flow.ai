# Order dispatch (WF-08)

Contract: `docs/integrations/contracts.md` §14. Plan: `docs/integrations/PLAN-WF08-DISPATCH.md`. Facts: `docs/integrations/facts/odoo-19-ops.md` R4-D1..D7. Odoo, and NetSuite for reads and `wait` (doc-copied fake); NetSuite writes wait for live gate L18. Odoo calls verified against the 19.0 source and live gate L17 (local Odoo 19 CE, 2026-11-30). The Odoo user needs Inventory / User and Sales / All Documents (a plain salesman sees only its own orders).

"Can this order ship today?" One check reads one Odoo sales order, its open delivery and free stock, and offers options. Shipping options change Odoo only after another person approves.

## How an order is checked

- `POST …/workflows/dispatch/checks` reads `sale.order` (by name), the open `stock.picking`s, their `stock.move`s and `product.product` `free_qty` (warehouse context) into one `ext_read_runs` row (≤ 4 bounded reads, 200 moves at most).
- SQL function `wf08_plan_lines` splits each line: reserved now, free stock shared across lines in move order, ship now, backorder, Odoo's forecast date. All quantities are `numeric`.
- Blocked reasons (no option offered): `order_not_confirmed`, `no_open_delivery`, `several_deliveries`, `multi_step_route` (pick/pack before delivery), `picked_lines`.
- Options: `ship_all` (everything free), `split` (some free, rest backordered), `wait` (nothing free). A new check of the same order supersedes a `proposed` plan.

## After a choice

- `wait`: plan `waiting`; nothing is written, no approval.
- `ship_all` / `split`: approval request `wf08:<plan>` (`integration.approve`, four eyes); plan `pending_approval`. Reject → plan `rejected`; resubmit is refused (check again instead).
- Approve → job `wf08_execute`: precheck read (plan unchanged, else the approval is invalidated and the plan superseded), then one intent row per step in `dispatch_write_steps` before each call:
  1. `reserve` — `stock.picking/action_assign` (skipped as `not_needed` when already reserved exactly);
  2. `split` — `stock.picking/action_split_transfer` (split only; creates the backorder);
  3. `note` — `sale.order/message_post` internal note naming pick list, backorder and date.
- An unknown answer (timeout) → `wf08_reconcile` reads Odoo to settle that step, never resends it, then continues the steps not started. Odoo refusals fail the plan with a readable reason. Plan `done` with `result {pick_list_name, backorder_name?, note_posted}`.

## Routes

| method + path | permission | notes |
|---|---|---|
| POST `/v1/workspace/{workspace}/workflows/dispatch/checks` | `integration.view` | body `{"pair_id","order"}`; 201 plan with lines; 422 `pair_not_active`, `order_not_found`, `order_too_large`, `erp_unreachable`; 409 `dispatch_in_progress` |
| GET `…/workflows/dispatch?pair=&status=&page=&page_size=` | `integration.view` | newest first; no lines |
| GET `…/workflows/dispatch/{plan}` | `integration.view` | lines and the latest attempt's Odoo steps |
| POST `…/workflows/dispatch/{plan}/submit` | `integration.view` | body `{"option"}` + `Idempotency-Key`; 409 `dispatch_plan_changed`; 422 `dispatch_blocked`, `dispatch_option_unavailable`, `no_eligible_approver` |

Pairs: `workflow_key = wf08_dispatch` takes a source (Odoo or NetSuite) connection only; a target is refused. Every route answers 404 for another workspace's plan or pair.

## NetSuite

- Check: `GET salesOrder?q=tranId IS "<order>"` (exactly one match), then `GET salesOrder/<id>?expandSubResources=true` (≤ 200 lines). Each open line (`isClosed` false, `quantity − quantityFulfilled > 0`): ship now = `quantityCommitted` capped at the open quantity, rest backorder; date = the order's `shipDate`. Blocked: `no_open_delivery`, `picked_lines` (`quantityPicked > 0`).
- Submit: `wait` works. `ship_all` / `split` → 422 `gate_not_passed` "Preparing NetSuite orders is not verified yet." until live gate L18 (a fulfillment may also create an invoice, R2-N7). No NetSuite write code exists yet.
- Errors and messages name NetSuite ("No sales order with that number in NetSuite.", "NetSuite could not answer: …").

Zoho Inventory pairs (contracts §12.14): a single-system dispatch pair on a Zoho connection. Check looks the order up by its `salesorder_number` in up to five list pages, reads the order and the available stock at each line's location, and plans in SQL (open = quantity − packed). A plan is blocked `multi_location` when open lines sit at more than one location. `ship_all` and `split` answer 422 `gate_not_passed` ("Preparing Zoho Inventory orders is not verified yet.") until the picklist write passes its live gate; `wait` works.
