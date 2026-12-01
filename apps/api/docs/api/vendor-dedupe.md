# Group vendor dedupe and duplicate bill check (WF-14)

Contracts §16.5, §16.6, §16.7, §16.8, §16.11. Read-only: nothing is written to any ERP and no payment is ever blocked (D-W13). Amounts are decimal strings compared in SQL; nothing is converted between currencies.

## Runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/vendor-dedupe/runs` | `integration.view` | `{}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 403, 422 (body not an object) |
| GET | `/v1/workspace/{workspace}/workflows/vendor-dedupe/runs/{group_run}` | `integration.view` | — | `{"data":VendorDedupeRun}` | 404 |
| GET | `/v1/workspace/{workspace}/workflows/vendor-dedupe/runs?page=&page_size=` | `integration.view` | — | paginated summaries (`candidates` count) | — |

- One run reads every entity of the workspace. A second POST while one runs answers 202 with that run's id. With no entity at all the run finishes `failed` at once.
- Sources: a paused entity is `skipped` / `entity_paused`, a switched-off connection `connection_inactive`, a Sayla Office entity `not_supported`.
- Job `wf14_run` (`concurrency_key = group:<workspace>`): POST queues it with the run id; the schedule runs daily at 03:00 UTC and fans out one workspace job (`dedupe_key = wf14_run:daily`).
- `POST /group/parties/scan {"kind":"vendor"}` (`integration.reconcile`) starts the same run.

## What one run reads (one `ext_read_runs` row per entity)

| ERP | Vendors (`partner`, raw: name, tax id, roles) | Bank records (`partner_bank`) | Bills (`bill`, last 366 days) |
|---|---|---|---|
| Odoo | `res.partner` `supplier_rank > 0`, `vat` | `res.partner.bank` `acc_number` | `account.move` `in_invoice` of the company, `ref` |
| ERPNext | `Supplier` `tax_id` | `Bank Account` `party_type = Supplier`, `iban` else `bank_account_no` | `Purchase Invoice` of the company, `bill_no`, docstatus 2 = cancelled |
| NetSuite | `vendor` `taxIdNum` else `vatRegNumber` | none (SuiteApp record, gate W2-L9) | `vendorBill` of the subsidiary, `tranId` |
| Zoho Inventory | `contacts` with `contact_type = vendor` | none (not in Inventory) | `bills`, `reference_number` (G6 open, W2-L8) |

## Bank numbers (Y7)

- A bank record's number is kept only as `last4` and `number_hash = sha256(salt ‖ normalised number)` in `vendor_bank_snapshots`. Normalised = upper case, spaces and dashes removed.
- The salt is 32 random bytes per workspace in `group_hash_salts`, sealed with the server credentials key under path `group:bank_hash_salt`. No route returns it. Without a configured credentials key, bank records are read but not hashed (no bank-hash suggestions).
- `partner_bank` records keep only bank name, currency and active flag. The full number is never stored, logged, returned or spoken.

## Suggestions and duplicates

- Vendor links (Y2, kind `vendor`): SQL equality on the normalised tax id first, then on the bank hash for records the tax-id arm did not link; a party is created only for a key that two or more entities share. Links stay `suggested` until a person decides them with `POST /group/parties/{party}/links/{link}/decide` (D-W08).
- A duplicate candidate = one confirmed group vendor, the same normalised vendor invoice number (upper case, spaces, dots and dashes removed), currency and amount (numeric equality) on non-cancelled bills in two or more entities. Two such bills in one entity are left to that ERP's own check.
- One review case per candidate: reason `duplicate_bill`, subject `dupbill:<vendor party>:<normalised ref>:<currency>`, on the entity holding the latest bill, evidence `record_ids` and a summary. A later fully succeeded run that no longer shows it closes it as `resolved_verified`.

## VendorDedupeRun

```json
{ "group_run_id": "…", "status": "running|succeeded|partial|failed", "sources": [GroupRunSource],
  "suggested_links": 4,
  "candidates": [ { "vendor_party_id": "…", "vendor_label": "Mavuno Supplies", "normalized_ref": "INV778",
                    "currency_ref": "KES", "amount": "1500.00",
                    "bills": [ { "entity_id": "…", "record_id": "…", "ext_id": "61", "label": "BILL/2026/0061", "state": "posted" } ],
                    "case_id": "…|null" } ] }
```

Until live gates pass, screens and voice say "checked against documented API".
