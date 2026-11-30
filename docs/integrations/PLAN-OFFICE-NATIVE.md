# Sayla Office as a native provider (plan rev 0, N0)

Status: **DRAFT, waiting for parent approval.** Docs only. No code until the parent approves §9.

**Why.** The deck's "CONTROL" is this repo's Office module (user, 2026-11-30: "office module is like the v2 improved of control 360"). A customer who runs Sayla Office as its ERP must get every workflow: WF-01, WF-02, WF-04, WF-05, WF-06, WF-07 and `wf08_dispatch`. The legacy PHP CONTROL 360 work is superseded ([PLAN-CONTROL.md](PLAN-CONTROL.md), WIP commit `347bac7a8`, not for merge; [facts/control-360.md](facts/control-360.md) kept as legacy reference).

**Sources.** Code at `347bac7a8` (base `79c9e9c37`). Paths below are relative to `apps/api/` unless they start with `docs/`. Sibling plans read: `PLAN-WF02-07.md`, `PLAN-ZOHO.md`, `PLAN-WF08-DISPATCH.md` (branch `claude/dispatch-wf-b2f261`), notes `b3-wf06-plan.md`, `b4-wf07-plan.md`, `b22-wf04-plan.md`.

**Rules kept.** Money and quantity maths only in SQL `numeric` (bigint minor units where Office stores them). Every port takes `ws: Uuid` and filters by it; every new route and port has a cross-workspace refusal test. Business rules stay in the owning module; workflows call a small **port** per module, never a module's `repo.rs` or private service helpers. Strict TDD. Pre-release: no feature flags.

---

## 0. The honest answer

Office already does most of what the workflows ask a remote ERP to do, often better: POs with receipts and three-way bill matching, stock per warehouse/bin/lot with reservations, orders that reserve on confirm, partial shipments, invoices from shipments. So "Office as provider" is mostly **wiring, not new ERP features**. What is missing is small and listed per workflow in §2; the biggest gaps are:

1. **No purchase request entity** (the "request to approve" is a draft PO).
2. **No `external_ref` on POs** (no find-by-external-id, so no exactly-once create from another system).
3. **No reorder suggestion logic** (min/max levels exist, no proposal maths).
4. **No pick-list or backorder entity** (a draft shipment is the pick list; the unshipped remainder of an open order is the backorder).
5. **Approvals require an integration pair** (`approval_requests.pair_id` FK), and `approvals::dto::WORKFLOW_KEYS = ["wf01_purchase"]` (`src/modules/approvals/dto.rs:19`) while the DB allows three keys (`migrations/20261130120000_wf02_match.up.sql:9-11`).
6. **Write services need an HTTP-shaped actor**: `&WorkspaceAccess` + `Command<…>` with an Idempotency-Key (`src/http/workspace.rs:26`, `src/idempotency.rs:275`). A workflow job has neither.

---

## 1. Architecture: in-process provider through ports

**Provider key `office`.** One connection row per workspace, `provider = 'office'`, no config keys, no secret, no host. It stands for "this workspace's own Office". It makes pairs work unchanged: Odoo → Office (WF-01 target), Office → NetSuite (WF-01 source, WF-04), Office alone (WF-02, WF-05, WF-06, WF-07, WF-08, using the single-connection pair rule that Zoho ZW3 and WF-08 Q2 already add). Probe = the ports answer; always `active` unless the workspace lacks the module permission.

**No HTTP.** The Office adapter calls ports in the same process and the same Postgres. Analogy: the other ERPs are suppliers we phone; Office is our own back room, we walk in through a marked door.

**Reads → same snapshot.** Office reads land in the existing X1/X2 snapshot (`ext_read_runs`, `ext_records`; writer `src/integrations/snapshot.rs`), with the same record kinds Odoo/NetSuite/Zoho use. One `INSERT … SELECT` from Office tables into `ext_records`, so every workflow's comparison SQL stays provider-neutral and no row passes through Rust. A read is a consistent SQL snapshot, not a page walk.

**Writes → same transaction as the execution.** The execution step that writes (WF-01 create PO, WF-06 create draft PO, WF-07/WF-08 reserve, ship, invoice) runs the port call **and** the `workflow_executions` transition in one DB transaction. Commit = done; rollback = nothing happened. So an Office write is never "ambiguous": no expectations, no read-back repair, no WF-03 recovery arm. That is the main reason to call in-process instead of looping back through our own HTTP API.

**Actor.** Office writes record who did them (events, `created_by`). The port takes `Actor { user_id, via: "workflow", execution_id }`: the approving user (four-eyes already proved they may approve) is the actor; the port re-checks the module permission for that user in that workspace (the same granted-permission check `WorkspaceAccess` applies, `src/http/workspace.rs:26-31`). No new system user.

**Ports (one file per module, `src/modules/<m>/port.rs`).** Plain types only (`ws: Uuid`, `&mut PgConnection`, `Actor`, DTO structs), no axum, no `Command`. Each port function wraps the module's existing service/repo code; where a service only exists behind `WorkspaceAccess` + `Command`, the module splits it into `*_in(tx, ws, actor, input)` (the pattern `shipments::create_locked` already uses, `src/modules/shipments/service.rs:202`) and the HTTP service calls that. Idempotency for port writes = the execution id (one execution, one write; DB unique keys below), not the HTTP Idempotency-Key.

| Port | Functions (new unless cited) | Wraps |
|---|---|---|
| `purchasing::port` | `snapshot_orders(tx, ws, run, filter)`; `find_by_external_ref(tx, ws, ext)`; `create_draft_in(tx, ws, actor, NewOrder{external_ref, …})`; `confirm_in(tx, ws, actor, id)` | `service::get` :178, `list` :191, `create` :333, `confirm` :467; receipts `receive` (`receipts.rs:246`) |
| `payables::port` | `snapshot_bills_for_orders(tx, ws, run, po_ids)` (bills, lines, `supplier_bill_matches`) | `bills.rs` read paths; matches table `migrations/20261118140000_payables.up.sql:171` |
| `stock::port` | `snapshot_levels(tx, ws, run, filter)` (on hand, reserved, min, max per product × warehouse, bins/lots summed in SQL); `reserve_in(tx, ws, actor, wants, cause)` | `stock::repo::level` (`src/modules/stock/repo.rs:313`), `stock::reserve::reserve` (`reserve.rs:214`), `release` :270 |
| `orders::port` | `snapshot_order(tx, ws, run, id)` (lines, picked, reserved, shipped via shipments); `confirm_in`, `pick_in`, `invoice_in`; `add_event` | `orders::service::confirm` :873 (reserves via `hold` :394), `pick` :897, `invoice` :1466, `events` :1513 |
| `shipments::port` | `create_draft_in(tx, ws, actor, order, lines)`; `post_in` | `create_locked` :202, `post_locked` :378 |
| `approvals` | unchanged API; `WORKFLOW_KEYS` grows per wave | `requests.rs:123` `upsert_revision`, `service.rs:260` `decide` |

A test per port proves another workspace's ids are refused (`NotFound`), and a lint-style test (`ports_only.rs`) greps `src/workflows/**` and `src/integrations/providers/office/**` for `modules::<m>::(repo|service)` and fails if any appear: workflows use ports only.

---

## 2. Workflow by workflow

### WF-01 request → approval → PO

| Role | Exists in Office | Missing | Smallest honest plan |
|---|---|---|---|
| **Target** (Odoo RFQ approved → PO in Office) | PO create with lines, money in SQL (`purchasing/repo.rs:376`, `:149-152`); idempotent create by header key only (`purchasing/service.rs:341,353`) | `purchase_orders.external_ref` (no column; `migrations/20261115170000_purchasing.up.sql:36-60`) | Migration: `external_ref text NULL`, unique `(workspace_id, external_ref)` partial `WHERE external_ref IS NOT NULL`. `OfficeSink` implements `PurchaseOrderSink` (`src/integrations/capability.rs:232`): `find_by_external_id` → port lookup; `create` → `create_draft_in` + confirm per pair config, inside the execution transaction, `CreateOutcome::Created` or `Conflict` on the unique key (never `Ambiguous`). Mappings (vendor, product, uom, currency) reuse `integration_mappings` |
| **Source** (Office draft PO is the request; approved → NetSuite/Odoo PO) | Draft PO state (`purchasing.up.sql:40-41`), `updated_at` (:60) | No purchase-request entity; `PurchaseRequestSource::list_eligible_ids(after_id: i64)` (`capability.rs:213`) cannot carry UUIDs | Draft PO = request (D-N2). `OfficeSource` implements `PurchaseRequestSource`; cursor = `(updated_at, id)` as text. Widen `after_id: i64` to an opaque `&str` cursor in the trait (ERPNext D-E4/D-E5 need the same; one change for all) |
| **Office-only** (approve Office's own draft PO, then confirm it) | Confirm with review fingerprint (`purchasing/service.rs:455,467`) | Approval needs a pair; WF-01 pairs need source + target | Single-system `wf01_purchase` pair, target = source (parent decision 2026-11-30, Zoho ZW3 §12.8) whose execution step is `purchasing::port::confirm_in` (D-N3) |

### WF-02 PO / receipt / bill match

| Exists | Missing | Plan |
|---|---|---|
| Receipts per PO line (`purchasing.up.sql:135,153`), receipt status (`purchasing/service.rs:93-111`), bills with lines and `supplier_bill_matches` bill line ↔ receipt line (`payables.up.sql:112,171`), `bills::match_lines` (`bills.rs:949`). Office already blocks or flags at bill entry | Nothing in Office | Office triad read via `purchasing::port` + `payables::port` into the snapshot (`purchase_order`, `purchase_order_line`, `receipt`, `bill`, `bill_line` kinds). Billed qty per PO line = SQL sum over matches. WF-02's matcher (`src/workflows/wf02_match/repo.rs`) gets one more `CASE provider` arm, like Zoho D-Z3. Value: one cross-workspace review-case queue and voice ("which bills don't match?"), not new matching |

### WF-04 stock vs a second ERP

| Exists | Missing | Plan |
|---|---|---|
| `stocks` per warehouse, shelf/bin, lot, `stock_lvl`, `reserved` `numeric` (`migrations/20261020233158_stock.up.sql:9-21`, lots `20261101100000_stock_lots.up.sql:5`); `stock_reservations` (`20261031150000_orders_payments.up.sql:109`) | Nothing in Office | `stock::port::snapshot_levels` writes one record per product × warehouse (bins and lots summed in SQL) with the kind and key WF-04 freezes (contracts §11.8 after B2.2 merges). Office warehouse ↔ other ERP location through existing `integration_mappings` entity `location`. Exact compare (Office stores `numeric(19,2)`, no float) |

### WF-05 reports

| Exists | Missing | Plan |
|---|---|---|
| Templates `fulfilled_without_invoice`, `rfq_vs_po` need a pair (`migrations/20261121130000_wf05_reports.up.sql:96,115`); posted shipments and unbilled recognitions (`src/modules/shipments/billing.rs:73`); analytics and scheduled reports (`src/modules/scheduled_reports/report.rs:29-36`) | Per-line invoiced quantity (Office bills per shipment recognition or per order, not per line) | Office single-ERP template `shipped_not_invoiced` (same key Zoho ZW4 freezes): rows = posted shipments with no billed recognition, amounts from the stored minor units, totals in SQL. Labelled "by shipment", not "by line". Cross templates with Office on one side reuse the snapshot rows |

### WF-06 replenishment

| Exists | Missing | Plan |
|---|---|---|
| `minimal_stock_level`, `maximum_stock_level` per stock row (`stock.up.sql:20-21`), set by `stock::service::set_requirements` (`src/modules/stock/service.rs:352`); low-stock rule (`src/modules/attention/repo.rs:395-399`); draft PO create | Suggestion maths; preferred supplier per product (none found: `supplier_id` only on POs/bills/discounts) | SQL proposal per product × warehouse: when `available = stock − reserved < min`, `qty = max − available − open_po_qty` (open PO qty from PO lines, SQL). Supplier = the product's last confirmed PO supplier (SQL), else "choose supplier" (D-N5). Approval (`wf06_replenish`), then `purchasing::port::create_draft_in` in the execution transaction, `external_ref` = proposal id |

### WF-07 order to fulfilment

| Exists | Missing | Plan |
|---|---|---|
| Order states `draft … completed` (`orders_payments.up.sql:19-20`); `confirm` reserves (`orders/service.rs:873`, `hold` :394); `pick` (:897); shipments `create`/`post` (`shipments/service.rs:219,428`); invoice from order/shipments (`orders/service.rs:1466`) | Nothing for the steps; WF-07 step library is provider-specific today (B4 plan) | Office step arms in the WF-07 step library: `confirm`, `ship` (draft shipment → post), `invoice`, each one port call inside the step's transaction. Triggers read Office orders by `(updated_at, id)` cursor |

### wf08_dispatch (reserve, pick/pack, backorder, order status)

| Deck step | Office today | Plan (Office arm of PLAN-WF08-DISPATCH) |
|---|---|---|
| Look up order, verify stock | Order lines + `stock` + `stock_reservations` | `orders::port::snapshot_order` + `stock::port::snapshot_levels` → same `dispatch_plan_lines` SQL (open, reserved, free now, short) |
| Reserve | `orders::confirm` → `hold` (`orders/service.rs:873,394`); `stock::reserve::reserve` (`reserve.rs:214`) | step `reserve` → `orders::port::confirm_in` (or `stock::port::reserve_in` for an already-open order) |
| Pick list / packing | Line `picked` quantities (`orders/service.rs:897`); no pick-list document | Pick list = a **draft shipment** with the ship-now quantities (`shipments::port::create_draft_in`); the UI says "Draft shipment SH-… (pick list)", never invents a document name |
| Backorder | No entity; an open order keeps its unshipped remainder | Backorder = the order's open remainder after the draft shipment; shown with the expected date from open PO lines when one exists (SQL), else "no date" |
| Order status / note | `orders::events` (:1513) | `orders::port::add_event` ("Dispatch: SH-… ready, 24 on backorder") |
| Exactly once | — | One transaction per step with the execution transition: no `dispatch_write_steps` ambiguity for Office (the table still records each step) |

---

## 3. Connection, keys, probe

- Migration (N1): `integration_connections.provider` CHECK += `'office'`; unique `(workspace_id) WHERE provider = 'office'` (one per workspace). No secret (`secret_name("office")` returns none; create refuses `secrets`).
- Capability keys for `office`: `purchase_request.list` (WF-01 source), `purchase_order.find_by_external_id`, `purchase_order.create` (target), `purchase_match.read`, `stock_on_hand.read`, `sales_order.list`, `dispatch.read`, `dispatch.prepare`. Probe = each port's read with `LIMIT 0` plus the permission the actor will need; `keys_of("office")` explicit.
- Office UI: Settings → Integrations shows "Sayla Office (this workspace)" as a built-in connection, created on first use, no form. User-facing text says "Sayla".

---

## 4. Migrations (from `20261201200000`, one per wave)

| Wave | Name | Change |
|---|---|---|
| N1 | `20261201200000_office_provider` | provider CHECK += `office`; one-per-workspace index; **replaces** the legacy `control_provider` migration of the WIP commit (never merged) |
| N2 | `<ts>_purchase_external_ref` | `purchase_orders.external_ref` + partial unique `(workspace_id, external_ref)` |
| N3 | — | approvals `WORKFLOW_KEYS` aligned with the DB list per wave (Rust only) |
| N5 | `<ts>_office_wf05` only if ZW4 has not merged | template `shipped_not_invoiced` |

---

## 5. Tests by name (first ones; each wave adds its own)

- Ports: `purchasing_port_refuses_other_workspace`, `stock_port_snapshot_sums_bins_and_lots_in_sql`, `orders_port_confirm_in_reserves_like_http_confirm`, `shipments_port_draft_is_pick_list`, `ports_only_workflows_never_touch_repo_or_service`.
- Provider: `office_connection_one_per_workspace`, `office_connection_has_no_secret`, `office_keys_of_explicit`, `office_probe_checks_permission_of_actor`.
- WF-01: `wf01_office_target_creates_po_once_by_external_ref`, `wf01_office_target_rollback_leaves_no_po_and_execution_queued`, `wf01_office_source_cursor_is_updated_at_and_uuid`, `wf01_office_other_workspace_refused`.
- WF-02/04/05/06/07/08: `wfNN_office_*` mirroring each workflow's Odoo suite, plus `wf06_office_proposal_qty_in_sql`, `wf08_office_split_makes_draft_shipment_and_keeps_remainder_open`, `wf08_office_step_commits_with_execution`.
- Playwright (desktop + 375, fake API and stack): built-in Office connection card; one approval flow per wave through the existing approval screens.

---

## 6. Build waves (parallel where files don't touch; each plans first, commits locally, never pushes)

| Wave | Scope | Depends on |
|---|---|---|
| **N0** | This plan (docs) | — |
| **N-CW0** | Parent rewrites contracts §15 for the Office provider (keys, ports, names) | N0 approved |
| **N1** | `office` connection + migration + probe + `ports_only` test + port skeletons (`purchasing`, `stock`, `orders`, `shipments`, `payables`) with read functions | N-CW0 |
| **N2** | WF-01 Office target + source (external_ref migration, cursor widening in the trait) | N1 |
| **N3** | WF-04 + WF-05 Office reads | N1, WF-04 merged |
| **N4** | WF-02 Office triad | N1, Zoho ZW3 (single-connection pairs, neutral matcher) |
| **N5** | WF-06 Office proposals + create draft PO | N2 (external_ref), WF-06 merged |
| **N6** | WF-07 + wf08 Office step arms | N1, WF-07 and WF-08 merged |

---

## 7. What this does not do

- No HTTP loopback to our own API; no new ERP features beyond `external_ref` and the replenishment SQL.
- No pick-list or backorder tables (D-N6); no per-line invoiced quantity.
- No changes to the legacy CONTROL 360 (PHP); its SQL-injection observation was reported to the parent.

## 8. Risks

- Port extraction touches hot modules (`orders`, `purchasing`, `shipments`). Each port wave refactors one module behind its existing HTTP tests (all must stay green) before adding workflow code.
- In-process writes inherit Office's own rules (stock checks, permissions). That is wanted: a workflow cannot do what a user with the same rights couldn't.

## 9. Open questions (recommended default first)

| # | Question | Default | Alternative |
|---|---|---|---|
| D-N1 | Call Office in-process or via its HTTP API | In-process through ports, same transaction as the execution | Loop back through `/v1` with an app key (adds ambiguity, recovery, a token to store) |
| D-N2 | WF-01 "request" in Office | Draft PO is the request | Add a purchase-request entity (new module) |
| D-N3 | Office-only approval of Office's own PO | Single-system `wf01_purchase` pair with target = source (Office on both sides; parent 2026-11-30), step `confirm_in` | Approvals without any pair (changes `approval_requests.pair_id` FK) |
| D-N4 | Actor for workflow writes | The approving user, permission re-checked by the port | A per-workspace system user |
| D-N5 | WF-06 supplier | Last confirmed PO supplier for the product, else ask | Add a preferred-supplier field to products |
| D-N6 | Pick list / backorder documents | Draft shipment = pick list; open remainder = backorder | New `pick_lists` / `backorders` tables |
| D-N7 | Source cursor type | Widen `PurchaseRequestSource` cursor from `i64` to opaque text (also fixes ERPNext D-E4/D-E5) | Office-only adapter outside the trait |
| D-N8 | Legacy CONTROL WIP commit `347bac7a8` | Keep on this branch, never merge; N1 reuses nothing from it except test patterns | Revert it now |
