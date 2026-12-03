# Group receivables (WF-20)

Contracts §16.2, §16.6, §16.7, §16.11, §16.12, §16.14. Read-only: nothing is written to any ERP and Sayla books no journal (D-W18). Matching, ageing buckets and totals are SQL per currency; nothing is converted between currencies (D-W04).

## Runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/group-ar/runs` | `integration.view` | `{"party_id"?,"as_of"?}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 (unknown party or not a customer), 422 (bad id or date) |
| GET | `/v1/workspace/{workspace}/workflows/group-ar/runs/{group_run}` | `integration.view` | — | `{"data":GroupArRun}` (also while running) | 404 |
| GET | `/v1/workspace/{workspace}/workflows/group-ar/statements/{party}?as_of=` | `integration.view` | — | `{"data":GroupArStatement}` | 404 (unknown party or not a customer), 422 (bad date) |

- No `party_id` = every group customer. `as_of` (`YYYY-MM-DD`) is the ageing date; none = the day the statement is read. The same question while one runs answers with that run.
- One source per entity holding a confirmed customer record (of the party, or of any customer). A paused entity is `skipped` / `entity_paused`, a switched-off connection `connection_inactive`, a Sayla Office entity `not_supported` (no payments port yet).
- Job `wf20_run` (`dedupe_key = <group_run_id>`, `concurrency_key = "group:<workspace>"`) reads each running source, then matches, opens cases and finishes the run in one transaction.

## What one run reads (one `ext_read_runs` row per entity)

| ERP | Open invoices (`invoice`, amount = open) | Unapplied payments (`payment`, amount = total, qty = unapplied) | G9 |
|---|---|---|---|
| Odoo | `account.move` `out_invoice`, posted, not paid / partial: `amount_residual`, `invoice_date`, `invoice_date_due` | `account.payment` inbound customer, `in_process` / `paid`, not reconciled; unapplied = the one open receivable `account.move.line` residual (payment currency), sign flipped; several lines = not matched | documented contract only |
| NetSuite | `invoice` `amountRemaining GREATER 0`: `tranDate`, `dueDate` | `customerPayment` `unapplied GREATER 0`: `payment`, `unapplied` | documented contract only |
| ERPNext | `Sales Invoice` submitted, `outstanding_amount > 0`: `posting_date`, `due_date` | `Payment Entry` Receive / Customer, submitted, `unallocated_amount > 0`: `paid_amount`, `paid_from_account_currency` | verified (source) |
| Zoho Inventory | `invoices?customer_id=`, not paid / void / draft: `balance`, `date`, `due_date` | `customerpayments` (one list, filtered by customer here): `amount`, `unused_amount` | documented contract only |

`GroupArRun.unapplied_label` is `"documented contract only"` while any read entity is Odoo, NetSuite or Zoho.

## Matching and cases

- `group_ar_matches` (one `INSERT … SELECT` per run, never updated): an unapplied payment (qty > 0) of a confirmed customer record in entity A against open invoices of records confirmed for the **same group customer** in any other entity, same currency (compared upper case), open amount = unapplied amount. One invoice = `single`, several = `ambiguous` (listed, never picked). Suggested or rejected links never count.
- One review case per `single` match: `workflow_key = wf20_group_ar`, reason `payment_other_entity`, subject `pay:<entity_id>:<payment ext_id>`, on the entity that received the money, citing its read run. Title: "Payment PBNK1/2026/00011 (500.00 KES) probably for Dist's invoice ACC-SINV-2026-00001". Opened once per subject; a later fully succeeded run that no longer shows the payment resolves it (`resolved_verified`); a customer run only resolves that customer's cases.

## Statement

From the latest succeeded or partial run covering the customer (its own or an every-customer run; a failed run holds no data and is skipped). Open invoices of the customer's confirmed records per entity, dated on or before the ageing date, grouped per currency. Days = ageing date − due date (invoice date when there is none). Buckets `0-30` (includes not yet due), `31-60`, `61-90`, `91+`; totals and buckets are SQL sums of the amounts as read. Before any finished run: `group_run_id` null and no currencies.

```json
{ "party": Party, "as_of": "2026-12-02", "group_run_id": "…", "sources": [GroupRunSource],
  "per_currency": [ { "currency_ref": "KES", "buckets": { "0-30": "1160.50", "31-60": "0", "61-90": "500.00", "91+": "0" },
                      "total": "1660.50",
                      "items": [ { "entity_id": "…", "ext_id": "5", "label": "INV/2026/0005", "doc_date": "2026-10-18",
                                   "due_date": "2026-11-17", "open": "1160.50", "days": 15 } ] } ] }
```

## GroupArRun

```json
{ "group_run_id": "…", "status": "running|succeeded|partial|failed", "party_id": "…|null", "as_of": "…|null",
  "sources": [GroupRunSource], "unapplied_label": "documented contract only|null",
  "matches": [ { "party_id": "…", "party_label": "Duka Bora", "state": "single|ambiguous", "case_id": "…|null",
                 "payment": { "entity_id", "record_id", "ext_id", "label", "amount", "unapplied", "currency_ref" },
                 "invoices": [ { "entity_id", "record_id", "ext_id", "label", "open" } ] } ] }
```

## Scheduled report

`scheduled_reports.report = group_customer_statement` (needs `integration.view`): each group customer's open total and past-due part per currency from the latest finished every-customer run (at most 50 customers, largest past due first); `skipped_empty` when nothing is open. Each slot also starts a fresh every-customer run for the next mail; a failure there never loses the mail.

Until live gates pass, screens and voice say "checked against documented API".
