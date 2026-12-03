# Customer returns when sale and stock sit apart (WF-22)

A customer sends goods back from a posted invoice. The invoice lives in the selling entity's ERP; the stock lives in another entity's ERP. One proposal covers both writes: a return receipt in the stock ERP and a credit note in the selling ERP. One person proposes, another approves once. The credit note is made only after the return receipt is read back as received: no credit without goods (D-W20). Contracts §16.9–§16.14.

Paths are under `/v1/workspace/{workspace}`.

| Method | Path | Permission | Success | Errors |
|---|---|---|---|---|
| POST | `/workflows/returns` `{"sale_entity_id","stock_entity_id","invoice_ext_id","lines":[{"invoice_line_ext_id","qty"}]}` + `Idempotency-Key` | `integration.approve` | 201 `{"data": ReturnProposal}` | 404 entity, 422 fields, 422 `entity_not_active` |
| GET | `/workflows/returns?status=&page=&page_size=` | `integration.view` | 200 page of `ReturnProposal` | 422 `status` |
| GET | `/workflows/returns/{proposal}` | `integration.view` | 200 `{"data": ReturnProposal}` | 404 |
| POST | `/workflows/returns/{proposal}/submit` `{"target_entity_ids":[stock, sale]}` + `Idempotency-Key` | `integration.approve` | 200 `{"data": ReturnProposal}` | 404, 409 `proposal_state_changed`, 422 fields, 422 `gate_not_passed`, 422 `no_eligible_approver` |

## Create

- Sayla reads the posted invoice from the selling entity's ERP into a read run (`ext_read_runs.purpose = 'wf22_return'`, records `invoice` + `invoice_line`). `invoice_ext_id` is the ERP id or the invoice number. A draft, cancelled or unknown invoice, or a credit note, is 422 on `invoice_ext_id`.
- `invoice_line_ext_id` names a line by its id, or by the item's id or name on that invoice when exactly one line holds it (case-insensitive). Unknown, ambiguous or repeated lines are 422 on `lines.N.invoice_line_ext_id`.
- All numbers are computed in SQL (`repo::build`), in `numeric`:
  - quantity left = invoiced − quantities in other returns of the invoice that are waiting for approval, running, done or partly done; a larger `qty` is 422 on `lines.N.qty`;
  - line `amount` = `qty` × invoiced unit price (as read; else line total ÷ invoiced quantity), rounded half away from zero to the currency's decimals;
  - `amount` = the sum of the line amounts.
- The stock ERP's item id comes from the confirmed group item links (Y2); when both entities share one connection the id is the same. In the stock ERP the selling entity is the partner from the counterparty row (stock entity → selling entity).
- Blocked (status `blocked`, never submittable): `unmapped:item:<source id>`, `counterparty_not_set`, `connection_inactive:<entity>`, `provider_not_supported:<entity>` (Sayla Office).
- A draft or blocked return of the same invoice becomes `superseded`. While one is waiting for approval or running, a second is 422 on `invoice_ext_id`. Two creates at the same moment: one draft, the other 422 on `invoice_ext_id` (the one-open index decides), never a 500.

## Submit and approve

- Submit: the caller repeats the two entities it saw; a difference is 409 `proposal_state_changed`. Until live gate W2-L13 passes, submit is 422 `gate_not_passed` ("Writing to Odoo for this workflow is not verified yet.") and the draft stays.
- The approval request has no pair, `subject_ref` `wf22:<proposal id>`, `amount_minor` = `round(amount × 10^decimals)` in SQL. The requester cannot decide (403 `four_eyes_required`). A declined proposal is `rejected` and is not resubmitted.
- Approve inserts **one** execution: the return receipt (`target_step` `return_receipt`, target = the stock entity). The credit step stays `waiting` with no execution.

## Steps

`return_proposal_steps`, one row per write:

| step | starts as | then |
|---|---|---|
| `return_receipt` (stock entity) | `pending` | `executing` on approve → `done` / `linked` once verified, else `failed` |
| `credit_note` (selling entity) | `waiting` | `executing` in the transaction that verifies the receipt → `done` / `linked` / `failed`; `skipped` when the receipt failed |

- Receipt verify (`wf22_execute`, `wf22_reconcile`): the document is found by its correlation id, its quantities equal the approved ones (SQL compare, when the ERP read gives quantities) and the ERP shows the goods booked in (ERPNext `docstatus` 1, Odoo picking `done`, NetSuite return authorization `orderStatus` F or G, Zoho `receive_status` `received`). Sayla creates the document as a draft; a person books the goods in. Until then the execution waits in `awaiting_reconciliation` and `wf22_reconcile` reads again (up to 100 checks, hourly once backed off).
- The transaction that marks the receipt `succeeded` inserts the credit note's execution (`target_step` `credit_note`, unique per request), starts its step and enqueues its job. Nothing else can start a credit note. A credit execution whose receipt step is not `done` / `linked` blocks itself (`receipt_not_verified`).
- A failed or blocked receipt makes the credit step `skipped` for good and the proposal `failed`. Retrying the receipt later can still bring the goods in (`partially_done`), but no credit note is made under that approval; a new return needs a new approval.
- Each write is at most once (W1: attempt row before the one create, reconcile by correlation id, a person grants any further attempt) with its own expectation (X4). A document already carrying the correlation id is linked, never created again.
- Credit verify: read back; an untaxed total that differs from the approved amount (SQL compare) is `succeeded_with_variance`.
- Proposal status: both steps good → `done`; a step still running → `executing`; receipt good and credit failed or skipped → `partially_done`; receipt failed → `failed`.

## ERP documents (documented contracts, UNVERIFIED until W2-L13)

| ERP | return receipt | credit note | handle |
|---|---|---|---|
| NetSuite | `returnAuthorization` | `creditMemo` (`createdFrom` the invoice) | `externalId` |
| ERPNext | Delivery Note `is_return` (draft, negative quantities) | Sales Invoice `is_return`, `return_against` (draft) | `verzo_correlation_id` |
| Zoho Inventory | `salesreturns` | `creditnotes` (draft) | `salesreturn_number` / `creditnote_number` |
| Odoo | `stock.return.picking` wizard on the one matching done delivery (none or several: refused) | `account.move` `out_refund` (draft) | picking `origin` / move `ref` |
