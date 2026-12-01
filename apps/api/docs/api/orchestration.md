# Order-to-fulfilment workflows (WF-07)

Contract: `docs/integrations/contracts.md` §11.11, §11.19. A workflow is a list of steps from a fixed library. No expressions, no code. Verzo may draft one; a person other than the author publishes it. Tested against in-process fakes only.

## Spec v1

```jsonc
{ "v": 1, "title": "Wholesale order",
  "steps": [
    { "key": "so", "kind": "trigger", "library": "sales_order_created",
      "params": { "pair_id": "<wf07_custom pair>", "system": "odoo" } },
    { "key": "artwork", "kind": "approval", "library": "approval",
      "params": { "permission": "integration.approve" }, "instructions": "Check the artwork." },
    { "key": "shipped", "kind": "wait_until", "library": "wait_fulfillment",
      "params": { "system": "odoo", "deadline_hours": 72 } },
    { "key": "invoice", "kind": "manual_handoff", "library": "manual_handoff",
      "instructions": "Create the invoice in NetSuite." } ] }
```

| library | kind | systems (gate) | changes data | outputs |
|---|---|---|---|---|
| `sales_order_created` | trigger | odoo (L11), netsuite (L10) | no | `amount` |
| `approval` | approval | flow | no | — |
| `check_stock` | action | odoo (L11) | no | `short_qty`; params `{"stock_pair_id"}` (a WF-04 pair); Odoo trigger only |
| `request_purchasing` | action | odoo (L12) | yes | params `{"replenish_pair_id"}` (a WF-06 pair): queues WF-06's scan; WF-06 writes after its own approval |
| `wait_fulfillment` | wait_until | odoo (L11), netsuite (L13) | no | `done_deliveries` |
| `invoice_after_fulfillment` | action | netsuite (L14) | yes | — |
| `manual_handoff` | manual_handoff | flow | no | — |

Validation (`ValidationReport.errors[].code`):
- `unknown_capability`: a library key that does not exist.
- `missing_field`: shape problems (keys, kinds, trigger first and only once, pair, `deadline_hours` 1..720, hand-off instructions, condition paths and numbers).
- `side_effect_without_approval`: a step that changes data needs its own approval step after the previous one that changed data.
- `capability_unavailable`: a step on another system than the trigger (`wait_fulfillment`), invoicing without a NetSuite trigger, or a data-changing step whose capability failed the connection's last probe.

Conditions: `{"left": "<earlier step>.output.<output>", "op": "eq|ne|gt|gte|lt|lte|exists", "right": "<decimal text>"}`, compared in SQL `numeric`. On any step, false skips that step. A `condition` step (no library) that is false ends the run `succeeded` and skips the rest.

## Runs

- Job `wf07_tick` (every minute, system): for each published, not retired workflow whose pair is active, reads confirmed Odoo sale orders (`state = 'sale'`) changed since the cursor `wf07:<definition>` (starting at publish time, 100 per tick) and starts one run per order on the newest published version. The correlation id is `vz-` + md5(definition + order ref), so an order never starts a second run of the same workflow.
- Then it moves up to 50 live runs one step each, with a CAS on `(current_step, status)`.
- Approval: an `approval_requests` row (`wf07_custom`, `subject_ref = wf07:<run>:<step>`, amount 0 `XXX`). The requester is the version's publisher, so four eyes keeps them from approving their own process. Decided with the existing approvals routes. Rejected or returned: the run fails. When no step that changes data follows before the next approval, the approve's execution is cancelled (`no_write_step`).
- Wait for fulfilment (Odoo): outgoing `stock.picking` of the sale order, stored in `ext_records` (`delivery`). Met when at least one is `done` and none is open. Past `deadline_hours`, it opens one incident `waiting_data` (category `missing`), keeps the run `waiting_data` and keeps reading.
- Check stock: the order's lines against Odoo on-hand stock at the WF-04 pair's locations (quants at `internal` locations only, as WF-04); `short_qty` = Σ max(0, ordered − on hand), in SQL. An order unit that differs from the stock unit, or a WF-04 pair with no locations, hands the step to a person.
- Request purchasing: queues WF-06's scan for the chosen WF-06 pair; the RFQ is written by WF-06 after its own proposal approval. The WF-07 approval's execution is closed unsent (`sent_to_replenishment`) and shown on the step.
- Hand-off, a read the provider refuses (403, 404, auth), or a capability the last probe says is missing: the step becomes `handed_off` and the run `waiting_handoff` until a person resumes it. A 429 or timeout retries on the next tick.

Fields read: Odoo `sale.order` `name, currency_id, amount_untaxed, date_order, state, write_date`; `stock.picking.type` `id` (`code = outgoing`); `stock.picking` `name, sale_id, date_done, state, write_date`. Same lists as WF-05; L11 covers them.

## Routes

| method + path | permission | notes |
|---|---|---|
| POST `/v1/workspace/{workspace}/workflows/definitions/validate` | `integration.manage` | `{"spec"}`; 200 `{"data":ValidationReport}`; 422 not an object; saves nothing |
| POST `…/workflows/definitions` | `integration.manage` | `{"key","title","steps"}`; new key → v1, known key → next draft; 201 `{"data":{"definition_id","version"}}` |
| GET `…/workflows/definitions?page=&page_size=` | `integration.view` | with versions |
| GET `…/workflows/definitions/{definition}` | `integration.view` | versions newest first, each with `spec` and `validation` |
| POST `…/definitions/{definition}/versions/{version}/test` | `integration.manage` | dry run; reads at most the newest order and its deliveries; `writes` always 0; 422 `definition_invalid` |
| POST `…/definitions/{definition}/versions/{version}/publish` | `integration.manage` | `Idempotency-Key`; 403 `four_eyes_required`, 409 `version_already_published`, 422 `definition_invalid`, 422 `gate_not_passed` (a data-changing step whose live gate is open, D-73) |
| POST `…/definitions/{definition}/retire` | `integration.manage` | no new runs; runs in progress finish on their version |
| GET `…/workflows/runs?definition=&status=&page=&page_size=` | `integration.view` | `status` one value or a comma list; 422 unknown |
| GET `…/workflows/runs/{run}` | `integration.view` | steps with output, due time, approval id, execution |
| POST `…/workflows/runs/{run}/resume` | `integration.manage` | `{"reason"}` + `Idempotency-Key`; from `waiting_handoff` or `waiting_data`; 409 `run_state_changed` |
| POST `…/workflows/runs/{run}/cancel` | `integration.manage` | `{"reason"}` + `Idempotency-Key`; closes approvals nobody acted on and executions that never wrote; never undoes a write; event `run_cancelled`; 409 `run_state_changed` |

Every route answers 404 for another workspace's workflow, version or run. Pairs accept `workflow_key: "wf07_custom"` (Odoo source, NetSuite target).
