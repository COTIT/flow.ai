# Item onboarding (WF-15)

One new item in several ERPs of the group with one approval (contracts §16.9-§16.11). Writing to
Odoo, NetSuite, Zoho Inventory and ERPNext waits for live gate W2-L10; Sayla Office targets work now.
Prices are never set (D-W14).

## Item templates

`GET /v1/workspace/{workspace}/group/entities/{entity}/item-template` (`integration.view`)
→ `{"data": {"entity_id", "defaults": {}, "updated_at": null}}` until saved.

`POST …/item-template` (`integration.manage`), body `{"defaults": {"code_rule": "RT-{code}", "uom",
"category", "tax"}}`: text values only (≤ 100 characters), `code_rule` must contain `{code}`,
other keys refused. 200 `{"message":"ok"}`; 404 unknown or foreign entity; 422 fields.

## Proposals

`POST /v1/workspace/{workspace}/workflows/item-onboarding` (`integration.approve`, `Idempotency-Key`)

```json
{"label": "Maize flour 2 kg", "fields": {"code": "MF-2KG", "uom": "Units"}, "target_entity_ids": ["…"]}
```

- `fields.code` required (letters, digits, space, `- _ . /`); `fields` keys `code`, `uom`, `category`, `tax`.
- 1 to 20 distinct entities, all of this workspace (404 otherwise) and active (422 `entity_not_active`).
- Per entity: `name` = label, `code` = the template's `code_rule` applied, other fields from the body
  over the template. Required: every ERP `name`, `code`; ERPNext also `category` (item group), `uom`.
- Dry-run read per unblocked target (an X1 read run with `item` records): an existing code sets
  `result_ext_id` and will be linked, not created; more than one is `code_not_unique`; an unusable
  connection is `connection_inactive`. Blocked targets never execute.
- 201 `{"data": ItemProposal}`; status `draft`, or `blocked` when every target is blocked.

`GET …/item-onboarding?status=&page=&page_size=` (`integration.view`): `Paginated<ItemProposal>`, newest
first, 422 unknown status. `GET …/item-onboarding/{proposal}`: `{"data": ItemProposal}`, 404 foreign.

`POST …/item-onboarding/{proposal}/submit` (`integration.approve`, `Idempotency-Key`), body
`{"target_entity_ids": [...]}` = every `pending` target. One approval request (no pair, amount 0
`XXX`, fingerprint sha256 in SQL), proposal `pending_approval`.

| status | code | when |
|---|---|---|
| 404 | | unknown or foreign proposal |
| 409 | `proposal_state_changed` | not a draft, or the entities differ |
| 422 | `gate_not_passed` | an ERP target's gate (W2-L10) has not passed |
| 422 | `no_eligible_approver` | nobody else can approve |

Approve / reject stay the approvals routes; the requester gets 403 `four_eyes_required`. Resubmit is
refused (409 `approval_not_resubmittable`).

## After approval

One execution per pending target (`target_step = item_create`), job `wf15_execute` each. Existing
code → linked without a create. Otherwise write intent (attempt + expectation) before one create,
read back, verify the code. Unclear outcome → `awaiting_reconciliation` + `wf15_reconcile` (reads
only). After verify: target `done` / `linked`, a confirmed group `item` link (`match_basis code`,
decided by the approver) and a `product` mapping on each pair between two good targets'
connections. Retry and resolve stay the execution routes; a retry re-opens only that target.

Proposal: every executed target good → `done`; some failed and some good, none running →
`partially_done`; all failed → `failed`.

## ItemProposal

```json
{"id", "label", "fields", "status", "approval_request_id", "requested_by": {"user_id", "name"},
 "item_party_id", "created_at", "updated_at",
 "targets": [{"entity_id", "entity_label", "provider", "fields", "status",
              "blocked_reasons": [{"code": "missing_field", "entity": "uom"}],
              "gate": {"id": "W2-L10", "passed": false}, "execution": ExecutionSummary | null,
              "result_ext_id"}]}
```

Target status: `pending`, `blocked`, `executing`, `done`, `linked`, `failed`.
