# Intercompany orders (WF-16)

A confirmed purchase order from one group entity (the buyer) to another (the seller) becomes one proposal: the draft sales order Sayla would create in the seller entity, at the purchase order's price (D-W15). After another person approves, Sayla creates exactly one draft sales order carrying a correlation id and records the PO → SO link (`external_links`, read by WF-10 and WF-13). The order stays a draft; a person confirms it in the seller's ERP (D-W12). Contracts §16.10–§16.14.

Paths are under `/v1/workspace/{workspace}`.

| Method | Path | Permission | Success | Errors |
|---|---|---|---|---|
| GET | `/workflows/ic-orders?status=&page=&page_size=` | `integration.view` | 200 page of `IcProposal` | 422 `status` |
| GET | `/workflows/ic-orders/{proposal}` | `integration.view` | 200 `{"data": IcProposal}` | 404 |
| POST | `/workflows/ic-orders/scan` `{"pair_id"}` | `integration.approve` | 202 `{"message":"ok"}` | 404 pair, 422 `pair_id`, 422 `counterparty_not_set` |
| POST | `/workflows/ic-orders/{proposal}/submit` `{"target_entity_id","amount"}` + `Idempotency-Key` | `integration.approve` | 200 `{"data": IcProposal}` | 404, 409 `proposal_state_changed`, 422 fields, 422 `gate_not_passed`, 422 `no_eligible_approver` |

## Rules

- A scan (job `wf16_scan`, every 15 minutes per active pair, or the scan route) reads every route of the pair: a buyer entity on the pair's source connection and a seller entity on its target connection that name each other as counterparties (both ways). Only confirmed purchase orders to the seller's partner id are read: Odoo `purchase.order` in `purchase`/`done`, NetSuite approved `PurchOrd`, ERPNext submitted Purchase Orders, Zoho issued purchase orders. RFQs and drafts are skipped.
- Lines are mapped with the pair's mappings (`product`, `uom`, `currency`). An unmapped line blocks the proposal (`unmapped:<entity>:<id>`). `account` is always null on orders.
- The amount is the untaxed total as read (or the sum of lines when the ERP gives none), copied exactly; the line price is the PO price. The approval amount in minor units is computed in SQL; an amount finer than the currency is `amount_not_exact`.
- A changed PO supersedes its open proposal (draft, blocked or waiting for approval) and gets a new one; an approval of the old one then creates nothing (execution `cancelled`, `source_changed`).
- Submit: the caller repeats the seller entity and the amount shown; any difference (SQL equality) is 409 `proposal_state_changed`. Until live gate W2-L11 passes, every ERP seller is 422 `gate_not_passed` ("Writing to Odoo for this workflow is not verified yet."). A Sayla Office seller is hand-off only.
- Approve and reject use the approvals routes; the requester cannot decide (403 `four_eyes_required`). A declined proposal is `rejected` and is not resubmitted.
- Execution (`wf16_execute`, `wf16_reconcile`): an existing order with the correlation id is linked, never duplicated (NetSuite `salesOrder` `externalId`, ERPNext Sales Order `verzo_correlation_id`, Zoho `salesorder_number`, Odoo `sale.order` `client_order_ref`); otherwise one create after the write intent, then a read-back (still a draft, untaxed total equal in SQL, else `succeeded_with_variance`). An unclear answer goes to reconcile, which only reads.

`IcProposal` is the same body as [ic-bills](ic-bills.md); `source_label` is the PO number and `result_ext_id` the sales order id.
