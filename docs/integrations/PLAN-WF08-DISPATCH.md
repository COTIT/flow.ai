# WF-08 order dispatch (`wf08_dispatch`) — plan rev 1

Status: **waiting for parent approval.** No code written. Branch `claude/dispatch-wf-b2f261` (base `79c9e9c37`).

**Why:** the pitch deck's headline workflow (Anthony uses it with clients) must really run.

| Deck claim (p2, p3/p12, p6) | What WF-08 does in Odoo | Fact |
|---|---|---|
| "Can this order ship today?" 1. look up the order (items, quantities, promised ship date) | read `sale.order` (`name`, `state`, `commitment_date`, `expected_date`, `picking_policy`, `warehouse_id`) and its open delivery `stock.move` rows | R2-O6, R3-F2, R4-D1, R4-D2 |
| 2. verify stock (availability; warehouse confirms exceptions) | per line in SQL: ordered, reserved, free now, short, expected date of the short part (Odoo `forecast_expected_date`) → options; a short order needs approval | R2-O5, R4-D2 |
| "80 ordered · 56 available · 24 due Thursday" → "ship 56 now and backorder 24?" | option `split` | R4-D2 |
| operations lead approves the split | existing approval request, four-eyes, `integration.approve` | contracts §3.1 |
| "Inventory: 24 units reserved" / "reserve 56" | `stock.picking.action_assign` | R4-D4 |
| "Warehouse: Pick list PK-204 created" / "create the pick list, backorder 24" | `stock.picking.action_split_transfer`: the original delivery keeps the reserved part (the pick list, state Ready); a new backorder delivery holds the rest. Nothing is shipped | R4-D5 |
| "Sales order: Order status updated / Ready for dispatch"; "update the order so the next team can act" | note on the order (`sale.order.message_post`, internal note) naming pick list, backorder and expected date. Odoo has no writable dispatch status (R4-D1) | R4-D6 |
| "Changes applied and logged after approval" / "verify the ERP changes" | WF-01 at-most-once execution, events, X4 expectation, read-back verify | contracts §3.2, §11.3 |
| Voice or chat "Prepare this order for dispatch." | two Verzo tools (check, submit) | §11.12 pattern |

UI wording stays honest: "Pick list = delivery WH/OUT/00012 (Ready in Odoo)", never "PK-204 created" unless Odoo named it so.

Inputs read: CLAUDE.md, `verzo-360-api` skill, `contracts.md` (v1.2 + §12), `PLAN-WF02-07.md` §1, §2, §9–§12, facts packs, sibling plans B3 (WF-06) and B4 (WF-07), `workflows/{executions,dispatch}.rs`, `recovery/expectations.rs`, Odoo 19.0 source at the pinned commit. New facts: `facts/odoo-19-ops.md` **R4-D1..D7**, `facts/netsuite-rest-ops.md` **R4-N1**.

---

## 1. Flow and states

```
voice/chat "Can S00042 ship today?"         ──► POST …/dispatch/checks   (reads Odoo, no write)
   plan `proposed` with options + per-line table   ◄──
"Ship 56 now, backorder 24"                  ──► POST …/dispatch/{plan}/submit {"option":"split"}
   plan `pending_approval` + approval_requests row (wf08_dispatch)
ops lead approves (existing approvals routes, four-eyes)
   plan `executing` + workflow_executions `queued` + wf08_execute job (same tx)
wf08_execute: claim → precheck (re-read, compare in SQL) → steps reserve → split → note → verify
   plan `done` (execution `succeeded`)   |  `failed`  |  `superseded` (order changed)
```

**Options** (computed in SQL from the read snapshot; only valid ones are offered):
- `ship_all`: every line `free_now ≥ open qty` → steps `reserve` (if any move not fully reserved), `note`.
- `split`: some line short and at least one line has stock now → `reserve`, `split`, `note`.
- `wait`: always offered when short; **no ERP write, no approval** — answer only ("24 expected Thursday 3 Dec"); plan → `waiting` (terminal).
- Nothing available at all → only `wait`.

**`dispatch_plans.status`**: `proposed` → `pending_approval` (submit) → `executing` (approve) → `done` | `failed`; `pending_approval` → `rejected` (reject/return); `proposed` → `waiting` (submit `wait`); any non-terminal pre-execution → `superseded` (a newer check for the same order, or precheck saw a change). Blocked plans (`blocked_reasons` ≠ ∅) offer no write option. Terminal: `done`, `failed`, `rejected`, `waiting`, `superseded`.

`blocked_reasons`: `order_not_confirmed` (state ≠ `sale`), `no_open_delivery`, `multi_step_route` (an open non-outgoing picking on the order, R4 #6), `picked_lines` (a move is `picked`: someone is already working it), `connection_inactive`.

---

## 2. Migration `apps/api/migrations/20261201100000_wf08_dispatch.{up,down}.sql`

- `workflow_key` += `wf08_dispatch` on `integration_pairs`, `approval_policies`, `approval_requests`, `workflow_executions`; `exchange_expectations.workflow_key` += `wf08_dispatch`. Lists written cumulatively with the siblings' values (`wf04_stock`, `wf06_replenish`, `wf07_custom`) so merge order 130000 → 150000 → 160000 → this works; down restores the post-WF-07 lists. Parent adjusts if a sibling lands differently.
- **Q2** `integration_pairs.target_connection_id` nullable, `CHECK (target_connection_id IS NOT NULL OR workflow_key IN ('wf08_dispatch'))` (ZW3 plans the same for `wf02_match`/`wf05_report`; whoever merges second widens the list).
- **`dispatch_plans`**: `id, workspace_id` (K1, K2), `pair_id` (composite FK), `order_ref text(1..300)` (`odoo:<conn>:sale.order:<id>`), `order_name text(1..100)`, `picking_ref text(1..300) NULL` (the open delivery), `read_run_id` (composite FK → `ext_read_runs`, purpose `wf08_dispatch`), `promised_at timestamptz NULL` (`commitment_date`, else `expected_date`), `status` CHECK list §1, `blocked_reasons text[]` (`<@` list §1), `option text NULL CHECK IN ('ship_all','split','wait')`, `requested_by uuid NULL REFERENCES users`, `approval_request_id`, `execution_id` (composite FKs), `result jsonb NULL` (`{"pick_list_ref","pick_list_name","backorder_ref","backorder_name","note_ref"}`), `created_at, updated_at`. CHECKs: `status <> 'pending_approval' OR option IN ('ship_all','split')`; `status <> 'done' OR result IS NOT NULL`. Index `dispatch_plans_one_open UNIQUE (workspace_id, pair_id, order_ref) WHERE status IN ('proposed','pending_approval','executing')`; list `(workspace_id, status, id DESC)`.
- **`dispatch_plan_lines`** (one `INSERT … SELECT`, never updated): `plan_id` (composite FK, CASCADE), `move_ref text(1..300)`, `product_ref`, `product_label`, `uom_label`, `open_qty numeric` (move `product_qty`, product default UoM), `reserved_qty numeric`, `free_now_qty numeric` (`least(open − reserved, free_qty share)` in SQL), `ship_now_qty numeric`, `backorder_qty numeric` (= `open − ship_now`, SQL), `expected_at timestamptz NULL` (`forecast_expected_date`), `record_ids uuid[]`. `UNIQUE (plan_id, move_ref)`; `CHECK (ship_now_qty >= 0 AND backorder_qty >= 0)`. Two lines on the same product share free stock: allocated in SQL by move id order (window `sum() OVER`).
- **`dispatch_write_steps`** (**Q1**; AO except set-once, K5 like `workflow_execution_attempts`): `execution_id` (composite FK), `step text CHECK IN ('reserve','split','note')`, `write_intent_at` default `clock_timestamp()`, `sent_at`, `outcome CHECK IN ('done','rejected','not_needed','ambiguous')`, `evidence jsonb` (`{http_status?, error_code?, picking_ids?, message_id?}`), `UNIQUE (execution_id, step)`. Trigger `dispatch_write_steps_set_once`.
- `ext_records.kind` += `delivery_move`, `product_stock` (`sales_order` and `delivery` exist; B1.2 froze the list, so parent confirms the widening); `ext_read_runs.purpose` += `wf08_dispatch`.
- Schema tests `tests/api/wf08_schema.rs` (in `api_catalog.rs`): `wf08_one_open_plan_per_order`, `wf08_write_step_set_once` (UPDATE outcome twice / DELETE refused), `wf08_cross_workspace_fk_refused` (plan → other ws pair, line → other ws plan), `wf08_pair_target_is_source_only_for_dispatch`, `wf08_key_accepted_on_four_tables`.

## 3. Rust layout (reuse; WF-01 and siblings untouched except appended arms)

- `integrations/capability.rs` += `DISPATCH_READ` (`dispatch.read`), `DISPATCH_PREPARE` (`dispatch.prepare`, write); Odoo lists. Not in probe lists (WF-05/WF-02 precedent).
- `integrations/pairs/{dto,service}.rs`: accept `workflow_key: "wf08_dispatch"` with only `source_connection_id` (Odoo or NetSuite; NetSuite writes after L18); activation = source active.
- `modules/approvals/dto.rs` `WORKFLOW_KEYS` += `wf08_dispatch`; one small call in `approvals::service::decide` for reject/return → plan `rejected` (same hook point as B3).
- `workflows/wf08_dispatch/`
  - `read.rs`: Odoo reads through `fetch::odoo_pages` into X1/X2 (purpose `wf08_dispatch`): `sale.order` by `name` (exact `=`) or id; open pickings `[("sale_id","=",so),("state","not in",["done","cancel"])]` with `picking_type_code, state, move_type, backorder_id, name`; their `stock.move` with `product_id, product_uom_qty, product_qty, product_uom, quantity, state, picked, forecast_availability, forecast_expected_date`; `product.product` `free_qty, uom_id, display_name` with context `{"warehouse_id": so.warehouse_id}`. ≤ 200 moves per order (else 422 `order_too_large`).
  - `repo.rs`: one SQL statement builds `dispatch_plan_lines`, `blocked_reasons` and the option set; all quantities `numeric`.
  - `execute.rs` (`wf08_execute`, dedupe execution id, `max_attempts = 5`): `claim`/`takeover` + W1 gate as WF-01; precheck re-reads and compares in SQL (open, reserved, free per move vs snapshot; order state; picking still open; no picked move) → changed: execution `cancelled` (`remote_attempts = 0`), approval `invalidated` `source_changed`, plan `superseded`. Then `begin_attempt` (attempt 1 = the step sequence) + `expectations::register` (`target_kind = 'stock.picking'`, id = picking id, connection = pair source) + `write_intent` event in one tx. Each step: insert `dispatch_write_steps` row (intent) → commit → one JSON-2 call → set outcome:
    1. `reserve`: skipped (`not_needed`) when every move already holds its `ship_now_qty`; else `stock.picking/action_assign {"ids":[p]}`; read back moves; for `split` the reserved qty per move must equal `ship_now_qty` (SQL) — more or less → execution `blocked` `reservation_differs` (sentence: "Odoo reserved a different quantity than approved. Check the order again."), no split.
    2. `split` (option `split` only): `stock.picking/action_split_transfer {"ids":[p]}`; read back: original moves `quantity = product_uom_qty`, new picking with `backorder_id = p` holding the rest (SQL compare).
    3. `note`: `sale.order/message_post {"ids":[so],"body":"Ready for dispatch: … (Verzo vz-…)","message_type":"comment","subtype_xmlid":"mail.mt_note"}` (plain text, escaped by Odoo).
    Then `finish_succeeded` (`target_ref = odoo:<conn>:stock.picking:<p>`), `expectations::met_for_execution`, plan `done` + `result`, one tx.
  - Error mapping (JSON-2 discards the call on an exception, `odoo-19.md` l.40): `UserError`/`ValidationError` → step `rejected` → execution `failed`, expectation `failed` category `data`, plan `failed`, readable sentence; `AccessError`/403 → `blocked` `permission_denied` + connection `degraded`; 401 → `blocked` `connection_unauthorized`; no reply/timeout/5xx after send → step `ambiguous` → `awaiting_reconciliation` + `wf08_reconcile`.
  - `reconcile.rs` (`wf08_reconcile`, dedupe `wf08_reconcile:<exec>`, `max_attempts = 10`): reads only; settles the open step from Odoo state (reserve: move `quantity`; split: a picking with `backorder_id = p` created after intent; note: `mail.message` search by `res_id` + correlation id, L17 #5 — if unreadable the note step stays `ambiguous` and a human resolves). Once settled, it continues the **remaining not-started** steps (each has its own intent row, so none is ever sent twice); never re-sends a step with an open row.
  - `fake_odoo.rs` (test only, B2.1-C precedent): `sale.order`, `stock.picking`, `stock.move`, `product.product`, `action_assign`, `action_split_transfer` (with the three R4-D5 `UserError`s), `message_post`, `mail.message`; scriptable timeout-after-apply, 403, 401, 429; request log.
- `workflows/dispatch.rs` arm `"wf08_dispatch"`: enqueue `wf08_execute` and move plan `pending_approval → executing` (same tx as approve).
- `recovery/sweep.rs` + `expectations.rs`: `wf08_dispatch` arm = execution succeeded → `met`; else `late` with no provider call (reconcile owns reads); connection = pair source (same as WF-06 Q2).
- `modules/dispatch/{mod,routes,handlers,service,repo,dto}.rs`: routes §4.
- `jobs/kinds.rs` += `WF08_EXECUTE`, `WF08_RECONCILE` (no schedule; checks are on demand).

## 4. Routes (all K9/K10/K11; cross-workspace 404 test for each)

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| POST `/workspace/{workspace}/workflows/dispatch/checks` | view | `{"pair_id","order":"S00042"}` + `Idempotency-Key` | 201 `{"data":DispatchPlan}` (**Q3** synchronous, ≤ 4 Odoo reads) | 404 pair, 422 `order_not_found`, 422 `order_too_large`, 503-class provider errors as readable 422 `erp_unreachable` | `workflows_dispatch_check` |
| GET `/workspace/{workspace}/workflows/dispatch?pair=&status=&page=&page_size=` | view | — | list of `DispatchPlan` (no lines) | 422 unknown status | `workflows_dispatch_list` |
| GET `/workspace/{workspace}/workflows/dispatch/{plan}` | view | — | `{"data":DispatchPlan}` with lines, execution, steps | 404 | `workflows_dispatch_get` |
| POST `/workspace/{workspace}/workflows/dispatch/{plan}/submit` | **Q4** view | `{"option":"ship_all\|split\|wait"}` + `Idempotency-Key` | `{"data":DispatchPlan}` (`approval_request_id` set for write options) | 409 `dispatch_plan_changed`, 422 `dispatch_option_unavailable`, 422 `dispatch_blocked` | `workflows_dispatch_submit` |

Approval request: `workflow_key 'wf08_dispatch'`, `subject_ref = order_ref`, `amount_minor 0`, `currency_ref 'XXX'`, `currency_decimals 0` (R-27 precedent), `required_permission 'integration.approve'`, requester = submitter, snapshot `{"v":1,"dispatch":{plan + lines}}`, fingerprint sha256 in SQL. Decided by the existing `approvals_approve|reject|return` routes; resubmit → 409 `approval_not_resubmittable` (a new check makes a new plan).

```jsonc
// DispatchPlan
{ "id", "pair_id", "order_ref", "order_name": "S00042", "status", "blocked_reasons": [], "promised_at": "rfc3339|null",
  "as_of": "rfc3339", "tz": "Europe/Bucharest", "options": ["ship_all"|"split"|"wait"], "option": "split|null",
  "summary": { "open_qty": "80", "ship_now_qty": "56", "backorder_qty": "24", "expected_at": "rfc3339|null" },   // sums in SQL
  "lines": [ { "product_label","uom_label","open_qty","reserved_qty","free_now_qty","ship_now_qty","backorder_qty","expected_at" } ],
  "approval_request_id": "uuid|null", "execution": ExecutionSummary|null,
  "steps": [ { "step":"reserve|split|note", "outcome":"done|rejected|not_needed|ambiguous|null", "at" } ],
  "result": { "pick_list_name":"WH/OUT/00012", "backorder_name":"WH/OUT/00013|null", "note_posted": true } | null,
  "created_at", "updated_at" }
```

Error codes (§11.13 style, UI maps each to a sentence): 422 `order_not_found` "No confirmed sales order with that number in Odoo."; 422 `order_too_large` "This order has too many lines to prepare here. Use Odoo."; 422 `erp_unreachable` "Odoo could not be reached. Try again in a minute."; 409 `dispatch_plan_changed` "This plan changed. Check the order again."; 422 `dispatch_option_unavailable` "That option is not possible for this order now."; 422 `dispatch_blocked` "This order cannot be prepared here: <reason sentence>." Execution reasons += `reservation_differs`.

## 5. Verzo (assistant tools + voice policy)

`operation-policy.json`: `workflows_dispatch_check` (execute, risk `read`, no effects — writes only a Sayla plan row, no ERP write; `integration.view`), `workflows_dispatch_get` (execute, read), `workflows_dispatch_submit` (execute, risk `write`, `confirmationFields: ["option"]`, `integration.view`; the ERP write still needs another person's approval). `workflows_dispatch_list` and approvals stay `internal`. `office-parity.json` entries, catalog regenerate, authorities hashes, `pnpm --filter @verzo/office voice:check` green before each commit. Utterances covered by the catalog descriptions: "Can S00042 ship today?", "Prepare this order for dispatch", "Ship 56 now and backorder the rest". Verzo never computes quantities: it reads `summary`/`lines` from the API.

## 6. UI (Office + Flow; shared code in `packages/ui`)

- `packages/ui/src/components/integrations/dispatch.tsx`: `DispatchPlanCard` (order, promise date, line table ordered / ready now / backorder / expected, option buttons, one primary action), `DispatchResult` (reserved, pick list, backorder, note, verified time), `DispatchApprovalCard` for the shared approvals screen. Notice/EmptyState for every state; "as of", time zone, "verified against documented contract" label until L17 passes. i18n en/nl/sw. api-client hooks + OpenAPI regen.
- Office `/integrations/dispatch` (list + detail, "Check an order" input) + nav entry under Integrations. Flow: the approvals area renders `DispatchApprovalCard` for `wf08_dispatch` (Flow stays simple: one primary action "Approve split"). No new Flow nav item.
- Design: copy the closest approved template (WF-06 proposal card / purchase approval card); interface-kit loaded before UI work.

## 7. Tests (strict TDD; each written first and seen red)

Engine `workflows/wf08_dispatch/tests.rs` (fake Odoo):
`wf08_check_reads_order_and_lines`, `wf08_options_ship_all_when_enough`, `wf08_options_split_80_56_24` (deck case, numbers from SQL, expected date = forecast), `wf08_options_wait_only_when_none_free`, `wf08_two_lines_same_product_share_free_stock`, `wf08_blocked_multi_step_route`, `wf08_blocked_picked_lines`, `wf08_blocked_order_not_confirmed`, `wf08_new_check_supersedes_open_plan`, `wf08_approved_split_calls_assign_split_note_once`, `wf08_ship_all_skips_split`, `wf08_reserve_not_needed_when_reserved`, `wf08_concurrent_execute_one_call_each` (8 workers), `wf08_precheck_change_cancels_and_supersedes`, `wf08_reservation_differs_blocks_before_split`, `wf08_split_user_error_fails_readable`, `wf08_timeout_after_split_reconciles_no_resend`, `wf08_reconcile_continues_remaining_steps`, `wf08_note_unprovable_needs_human`, `wf08_access_error_blocks_permission`, `wf08_sweep_marks_met_no_call`, `wf08_quantities_in_sql_numeric`.
HTTP `tests/api/wf08_dispatch.rs`: `wf08_other_workspace_refused` (4 routes + approve another ws's request → 404), `wf08_requester_cannot_approve` (403 `four_eyes_required`), `wf08_submit_idempotent_replay`, `wf08_submit_stale_plan_409`, `wf08_option_unavailable_422`, `wf08_wait_needs_no_approval`, `wf08_reject_marks_plan_rejected`, `wf08_list_status_filter_422`, `wf08_pair_create_source_only`.
Schema: §2. Office vitest: `wf08_submit_requires_confirmation`, `wf08_approve_not_a_tool`.
Playwright (desktop + 375 px, no console errors, no failed requests, no raw codes): `packages/e2e/tests/office/wf08-dispatch.spec.ts` (mocked: check, split options, submit, approved, done; blocked; 409/422 sentences; empty/error), `packages/e2e/tests/flow/wf08-dispatch-approval.spec.ts` (mocked approval card), `packages/e2e/tests-stack/wf08-dispatch.spec.ts` (fake provider, full stack, run last).

## 8. Live gates

- **L17 `live_l17_odoo_dispatch_split`** (`integrations/live.rs`, `#[ignore]`), on a local `odoo:19` CE container per `SANDBOX.md` §1b; `sandbox/odoo_seed.py` += product with 56 on hand, SO for 80 confirmed (`picking_policy` direct), PO for 24 with a Thursday receipt date, dispatch bot (`stock.group_stock_user` + `sales_team.group_sale_salesman`, lowest that works recorded). **Passed 2026-11-30** with `sales_team.group_sale_salesman_all_leads` (plain salesman hid the admin's order); facts "Gate run L17". Proves R4 #2–#5: forecast unit/date, `action_assign`, split result + second-call `UserError`, `message_post` return, `mail.message` read. Results copied to the facts pack, README gate row, SANDBOX section. Docker: start, run, tear down (images and volumes removed, `postgres:18-alpine` kept), via `heavy.sh`.
- **L18 `live_l18_netsuite_dispatch_fulfillment`**: R4-N1 #1–#6. No sandbox; not run.

## 9. NetSuite (second, after Odoo is green)

Reads + options against a doc-copied fake (SO `?expandSubResources=true` lines `quantity`, `quantityCommitted`, `quantityBackOrdered`, `quantityAvailable`, `quantityFulfilled`, `isClosed`). Write = transform to `itemFulfillment` for the committed quantity (R2-N7), built after L18 (D9 built reads/options only: the write is unreachable before L18). **Q5:** submit of a write option on a NetSuite pair answers 422 `gate_not_passed` ("Preparing NetSuite orders is not verified yet.") until L18 passes, because a fulfillment may also create an invoice when Advanced Shipping is off (R2-N7). `check` and `wait` work.

## 10. Build order (each step: red test → green → fmt/clippy/sqlx check/related tests via `~/.genesy/heavy.sh` → `voice:check` → local commit)

D1 facts + this plan (done, docs only) · D2 migration + schema tests · D3 Odoo read + options + `check`/`list`/`get` · D4 submit + approvals arm · D5 execute/verify/reconcile + expectations + sweep arm · D6 OpenAPI/api-client/voice policy · D7 UI + Playwright · D8 L17 live run · D9 NetSuite fake path. Docs (CHANGELOG, `apps/api/docs/api/dispatch.md`, contracts §13 draft for the parent, README gate rows) go in the step that adds the code.

## 11. Open questions (default in bold; I proceed with defaults on "go")

- **Q1 multi-write execution.** WF-01's attempt contract allows one remote write per attempt; dispatch needs up to three Odoo calls. **New set-once `dispatch_write_steps` (one intent row per step; execution attempt 1 covers the sequence; reconcile settles an open step from Odoo state and may continue only not-started steps).** Alt: one execution per step (needs three approvals or WF-07's engine, unmerged).
- **Q2 pair shape.** ~~`target_connection_id` NULL~~ → parent decision 2026-12-01: **single-ERP pair with `target_connection_id = source_connection_id`** (contracts §12.8, as ZW3); `integration_pairs_distinct` widened for `wf08_dispatch`. Alt: require an Odoo+NetSuite pair.
- **Q3 check route.** **Synchronous** (voice answers in one turn; ≤ 4 bounded reads). Alt: 202 + job like WF-05.
- **Q4 submit permission.** **`integration.view`** (submit writes nothing to the ERP; another person with `integration.approve` must approve). Alt: `integration.approve` like WF-06 (R-32).
- **Q5 NetSuite writes.** **Built on fakes, refused at runtime with `gate_not_passed` until L18.** Alt: build reads/options only, no write code.
- **Q6 one-step deliveries only.** **Orders with an open pick/pack step are `blocked` `multi_step_route` ("prepare it in Odoo").** Alt: read the chain (new facts).
- **Q7 "order status updated".** **Internal note on the sale order** (no SO field exists). Alt: no note; Verzo's own record only.
- **Q8 `wait`.** **No ERP write and no approval; Verzo replies with the expected date.** Alt: also post a note.
- **Q9 contracts.** I draft §13 (names above) in `contracts.md` for the parent to accept per the change rule; I touch no other section.

Skipped on purpose (no deck claim): printing the pick list PDF, validating/shipping, carrier labels, customer emails, Zoho/ERPNext dispatch.

## 12. Deviations during build (2026-12-01)

- Approval `subject_ref` is `wf08:<plan_id>` (one request per plan), not the order ref.
- Blocked reason `several_deliveries` added; `connection_inactive` dropped (a paused pair answers 422 `pair_not_active` at check time instead).
- Submit refuses with 422 `no_eligible_approver` when nobody else could approve, so a plan never waits forever.
- `dispatch_write_steps` carries `attempt_no`; unique `(execution_id, attempt_no, step)`.
- Contracts section is §14 (parent assignment), not §13.
- Approve and decline also show on the Office dispatch screen for a person who can decide (same approvals routes, same four-eyes rule).
- Q2 changed by the parent: single-ERP pair is target = source (contracts §12.8, like ZW3), not a nullable target; `integration_pairs_distinct` widened for `wf08_dispatch`; shared WF-01/03/05 code untouched.
