# Vendor bank-detail change control (WF-18)

Contracts §16.6, §16.7, §16.8, §16.11, §16.12. Read-only: Sayla reads vendor bank records, compares masked values and records call-backs. It never edits bank details, never blocks or releases a payment.

## Job

- `wf18_run` runs daily at 04:00 UTC. The system job fans out one workspace job per workspace with an active entity (`dedupe_key = wf18_run:daily`, `concurrency_key = group:<workspace>`). There is no run route (§16.11).
- One group run (`workflow_key = wf18_bank_change`) reads each entity once (`ext_read_runs.purpose = wf18_bank_change`): Odoo `res.partner` (`supplier_rank > 0`) + `res.partner.bank`, ERPNext `Supplier` + `Bank Account` (`party_type = Supplier`). These are WF-14's reads; bills are not read.
- Sources: paused entity `entity_paused`, switched-off connection `connection_inactive`; NetSuite (SuiteApp record, gate W2-L9), Zoho Inventory (no bank details) and Sayla Office are `skipped` / `not_supported`.
- Without a configured credentials key the job does nothing (bank values cannot be hashed).

## Bank numbers (Y7)

Stored only in WF-14's `vendor_bank_snapshots`: `last4` and `sha256(workspace salt ‖ normalised number)`. The full number is never stored, logged, returned or spoken. Screens and voice show the last 4 characters only.

## Change detection (SQL)

For each bank record read in this run, compared with the snapshots before it (from WF-14 or WF-18 runs):

- the same record's previous hash differs → change;
- a new record on a vendor seen before, with a hash that vendor never held in that entity → change;
- a vendor's first snapshot → nothing.

Each change opens one case (open once per subject): reason `bank_details_changed`, subject `bank:<entity_id>:<partner ext id>:<bank ext id>`, on the entity where it changed, citing that entity's read run. A later run never closes it: only a person does.

Evidence (inside `ReviewCase.evidence`):

```json
{ "record_ids": ["…"], "summary": "Bank details changed for Mwanzo Packaging in Manufacturing (Odoo): last 4 digits 0912 → 4471; other entities hold Distribution 0912",
  "vendor_label": "Mwanzo Packaging", "before_last4": "0912", "after_last4": "4471",
  "others": [ { "entity_id": "…", "last4": "0912" } ],
  "callbacks": [ { "recorded_by": { "user_id": "…", "name": "Ada" }, "called_at": "…", "contact_name": "Jane", "outcome": "confirmed" } ] }
```

`others` = the latest last 4 of the same group vendor (WF-14 vendor links not rejected) in other entities. `callbacks` is added when the case is read.

## Call-backs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/review-cases/{case}/callbacks` | `integration.reconcile` | `{"called_at","contact_name","outcome","note"?}` + `Idempotency-Key` | 201 `{"data":{"callback_id"}}` | 403, 404 (not a WF-18 case), 409 `review_case_already_decided`, 422 |

- `called_at`: RFC 3339, not in the future. `contact_name`: 1..200. `outcome`: `confirmed`, `refused`, `no_answer`. `note`: up to 2000, stored, never returned.
- The number called always comes from the previous master data (`number_source = previous_master_data`, the only allowed value). Rows are append-only.
- Only while the case is `open`.

## Closing a case

`POST /review-cases/{case}/decide` (unchanged route):

- `accept` needs a `confirmed` call-back recorded by someone other than the decider: none → 409 `callback_required` ("Record a confirming call-back by another person before closing this case."); only the decider's own → 403 `four_eyes_required` ("Another person must close this case.").
- `request_correction` needs no call-back.

## Visibility

WF-18 cases appear in `GET /review-cases` and `GET /review-cases/{case}` only for callers with `integration.reconcile`. Without it: not listed, `?workflow_key=wf18_bank_change` → 403, the case → 404.

Until gates pass, screens and voice say "checked against documented API".
