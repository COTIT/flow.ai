# Group credit exposure check (WF-17)

Contracts §16.7, §16.11, §16.12, §16.14. Read-only: nothing is written to any ERP. The group credit limit lives in Sayla only (D-W16). Exposure is summed and compared per currency in SQL; nothing is converted between currencies (D-W04). No review cases (W-18).

## Limits

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/parties/{party}/credit-limits` | `integration.view` | — | `{"data":[{"currency_ref","limit_minor","currency_decimals"}]}` by currency | 404 |
| POST | `/v1/workspace/{workspace}/group/parties/{party}/credit-limits` | `integration.manage` | `{"limits":[{"currency_ref","limit_minor","currency_decimals"}]}` full replace | `{"message":"ok"}` | 404, 422 |

- `currency_ref` 1..64 characters, stored upper case, once per list; `limit_minor` a whole number ≥ 0 (minor units); `currency_decimals` 0..6. At most 50 currencies.
- 422 field `party` when the party is not a group customer. Currencies left out are removed.

## Runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/credit-exposure/runs` | `integration.view` | `{"party_id"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 (unknown party or not a customer), 422 (bad id) |
| GET | `/v1/workspace/{workspace}/workflows/credit-exposure/runs/{group_run}` | `integration.view` | — | `{"data":CreditExposure}` (also while running) | 404 |

- One source per entity holding a confirmed record of the party. A paused entity is `skipped` / `entity_paused`, a switched-off connection `connection_inactive`, a Sayla Office entity `not_supported` (no open-balance port yet). A second POST while one runs answers with that run.
- Job `wf17_run` (`dedupe_key = <group_run_id>`, no concurrency key, W-28) reads each running source, stores the exposure lines and finishes the run in one transaction.

## What one run reads (one `ext_read_runs` row per entity)

| ERP | Open invoices | Open orders | ERP limit (display only) |
|---|---|---|---|
| Odoo | `account.move` `out_invoice`, posted, `payment_state` not paid / partial: `amount_residual` | `sale.order` state `sale`, not fully invoiced: `amount_to_invoice` | `res.partner.credit_limit` |
| ERPNext | `Sales Invoice` submitted, `outstanding_amount > 0` | `Sales Order` submitted, `per_billed < 100`: `grand_total`, unbilled part in SQL | `Customer.credit_limits` row of the company |
| NetSuite | `invoice` `amountRemaining GREATER 0` (q grammar unverified, W2-L8) | `salesOrder` pending fulfillment / billing: `total` (a partly billed order counts in full) | `customer.creditLimit` |
| Zoho Inventory | `invoices?customer_id=`, not paid / void / draft: `balance` | `salesorders`, not void / draft / closed / invoiced: `total` | none |

Field names follow A-Q6 / R2-N7; live check is gate G9.

## Exposure

- `credit_exposure_lines` per run, entity and currency (SQL `INSERT … SELECT` at run end): `open_invoices`, `open_orders` of records whose customer id is a confirmed link of the party now; suggested or rejected links never count.
- `fresh` = the entity's source succeeded. A failed or skipped entity carries its last fresh lines from an earlier run with `fresh = false`: never assumed zero. With no earlier lines the entity shows only its source reason.
- Per currency (SQL at read time): every limit currency plus every currency with exposure. `exposure` = sum, rounded to the limit's decimals (2 without a limit). `over` = `true` when the fresh part × 10^decimals > `limit_minor`; `false` when within and every source succeeded; `null` otherwise or without a limit.

## CreditExposure

```json
{ "group_run_id": "…", "status": "running|succeeded|partial|failed", "party_id": "…", "sources": [GroupRunSource],
  "per_currency": [ { "currency_ref": "KES", "limit_minor": 300000, "decimals": 2, "exposure": "3060.50", "over": true,
                      "entities": [ { "entity_id": "…", "open_invoices": "1160.50", "open_orders": "1000.00",
                                      "fresh": true, "erp_limit": "2000.00" } ] } ] }
```

## WF-08 dispatch credit line

`DispatchPlan.credit` (contracts §16.11): `null` when the order's customer is not a confirmed group customer on the plan's connection; else `{"party_id","state","group_run_id","per_currency"}`. A check of a customer with a group limit starts (or joins) a WF-17 run in the same transaction. `state`: `no_limit` (no limit row), `over` (a currency over), `unknown` (still reading, or an entity not fresh), `within`. Informational only: the plan's options, blocks and approval are unchanged.

Until live gates pass, screens and voice say "checked against documented API".
