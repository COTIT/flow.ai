# Intercompany bills (WF-13)

A posted invoice from one group entity to another becomes one proposal: the draft bill Sayla would create in the other entity. After another person approves, Sayla creates exactly one draft bill carrying a correlation id. The bill stays a draft; a person posts it in the target ERP (D-W12). Contracts §16.10–§16.14.

Paths are under `/v1/workspace/{workspace}`.

| Method | Path | Permission | Success | Errors |
|---|---|---|---|---|
| GET | `/workflows/ic-bills?status=&page=&page_size=` | `integration.view` | 200 page of `IcProposal` | 422 `status` |
| GET | `/workflows/ic-bills/{proposal}` | `integration.view` | 200 `{"data": IcProposal}` | 404 |
| POST | `/workflows/ic-bills/scan` `{"pair_id"}` | `integration.approve` | 202 `{"message":"ok"}` | 404 pair, 422 `pair_id`, 422 `counterparty_not_set` |
| POST | `/workflows/ic-bills/{proposal}/submit` `{"target_entity_id","amount"}` + `Idempotency-Key` | `integration.approve` | 200 `{"data": IcProposal}` | 404, 409 `proposal_state_changed`, 422 fields, 422 `gate_not_passed`, 422 `no_eligible_approver` |

## Rules

- A scan reads every route of the pair: a source entity on the pair's source connection and a target entity on its target connection that name each other as counterparties (both ways). Only posted invoices to that partner are read.
- Lines are mapped with the pair's mappings (`product`, `uom`, `account`, `currency`). An unmapped line blocks the proposal (`unmapped:<entity>:<id>`); a credit note is listed as `blocked` `credit_note` and never mirrored (D-W11).
- The amount is the untaxed total as read (or the sum of lines when the ERP gives none), copied exactly. The approval amount in minor units is computed in SQL; an amount finer than the currency is `amount_not_exact`.
- Submit: the caller repeats the target entity and the amount shown; any difference (SQL equality) is 409 `proposal_state_changed`. A target whose live gate has not passed is 422 `gate_not_passed` ("Writing to ERPNext for this workflow is not verified yet."). Odoo (W2-L5) and Sayla Office targets are hand-off only: the screen shows the lines to key by hand.
- Approve and reject use the approvals routes; the requester cannot decide (403 `four_eyes_required`). A declined proposal is `rejected` and is not resubmitted; a changed source makes a new proposal.
- Execution: an existing bill with the correlation id is linked, never duplicated; otherwise one create after the write intent, then a read-back. An unclear answer goes to reconcile, which only reads.

## IcProposal

```json
{ "id": "uuid", "pair_id": "uuid", "source_entity_id": "uuid", "target_entity_id": "uuid",
  "source_record_ext_id": "ACC-SINV-1", "source_label": "ACC-SINV-1", "target_provider": "erpnext",
  "status": "draft", "blocked_reasons": [{"code": "unmapped", "entity": "item", "source_id": "ITEM-2"}],
  "lines": [{"source_line_ext_id": "…", "item": {"source_id": "ITEM-1", "target_id": "ITEM-1-M", "label": "Maize"},
             "uom": {"source_id": "Nos", "target_id": "Nos"}, "account": {"source_id": "Sales - HQ", "target_id": "Purchases - MF"},
             "qty": "10", "price_unit": "100.00", "subtotal": "1000.00"}],
  "currency_ref": "KES", "amount": "1160.50", "gate": {"id": "W2-L7", "passed": false},
  "approval_request_id": null, "execution": null, "result_ext_id": null,
  "as_of": "2026-12-02T09:00:00Z", "created_at": "…", "updated_at": "…" }
```

Statuses: `draft`, `blocked`, `pending_approval`, `approved`, `executing`, `done`, `failed`, `rejected`, `superseded`.
