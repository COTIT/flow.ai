# CONTROL 360 as a Verzo provider (plan rev 0, C0)

> **Superseded 2026-11-30.** The deck's CONTROL is the Office module, not the legacy PHP CONTROL 360. This plan and its WIP code (commit `347bac7a8`) are not for merge. Current plan: [PLAN-OFFICE-NATIVE.md](PLAN-OFFICE-NATIVE.md).

Status: **DRAFT, waiting for parent approval.** Phase C0 is docs only. No code until the parent approves the decisions in §12.

**Inputs**
- Facts: [facts/control-360.md](facts/control-360.md) (C0 pack, read from the CONTROL source at `706767d5df`; gates **C-L1..C-L14**).
- Templates: [PLAN-ZOHO.md](PLAN-ZOHO.md) (newest provider plan), `apps/api/src/integrations/providers/zoho/*`, [PLAN-WF02-07.md](PLAN-WF02-07.md), [contracts.md](contracts.md) §11–§12.

**Rules this plan obeys** (CLAUDE.md, PLAN-WF02-07 header)
- Money is exact. CONTROL sends quantities and money as decimal **strings** that it has already rounded through a PHP float (facts §5). Verzo parses each string as exact decimal text (never `f64`), binds it as Postgres `numeric`, and does every sum, variance, extension and cents conversion in SQL. Verzo labels these values "as reported by CONTROL" and never claims more precision than 2 decimals for quantities.
- Every table and query filters by `workspace_id`; every new route has a cross-workspace refusal test.
- Business rules live in `apps/api`; Office collects settings and shows results.
- Strict TDD; doc-copied fake (copied from the CONTROL source, the only "doc" there is); live claims only after the gate's `#[ignore]` test runs green.
- Pre-release: no feature flags.
- Brand: every new user-facing string (Office screens, help text, error details, emails) says **Sayla**, never "Verzo". "Verzo" stays only in code names and these internal docs.

---

## 0. The honest answer first

**Can CONTROL be a provider today?** For **reads, yes**, with one workaround. For **writes, not safely yet**.

- CONTROL has a full authenticated REST API (`/v1/workspace/{workspace_uuid}/…`), the same one its web app uses. Orders, stock per warehouse, reservations (partly), pick tasks, shipments, backorders, POs, receipts, vendor bills (incoming invoices), customer invoices and min/max reorder levels are all readable (facts §6–§11).
- It has **no integration access**: the only way to get a token is a human user signing in with email and password; the token has all abilities and never expires (facts §1). There is no "changed since" filter (facts §4), no rate limit (facts §3), webhooks are signed with a hard-coded secret (facts §13), and numbers arrive pre-rounded (facts §5).
- Writes (create PO, change order status, create shipment) exist, but a PO is created in several calls with no durable find-by-external-id (facts §9, §12). A retried create can make a second PO. That fails the WF-01 "exactly one" rule, so no CONTROL write ships until the CONTROL-side items in §11 land or gates C-L8/C-L13 prove a safe path.

So the deck line "CONTROL is integration-ready" is true for **reading** after waves CW1–CW4 and gate C-L1, and must say "read-only" until §11 K1–K5 exist.

---

## 1. What runs with CONTROL, and how

| Workflow | With CONTROL | How | Gate before a production claim |
|---|---|---|---|
| **WF-04** stock discrepancy | **Yes (CW3), after WF-04 merges** | `GET …/products/stocks` (paged, `page_size=100`) → one record per product × warehouse: `stock_lvl`, `minimal_stock_level`, `maximum_stock_level`. `reserved` from this route is the product total (facts §7), so WF-04 compares on-hand only; reservations are shown, not compared, until C-L9 | C-L1, C-L5, C-L7 |
| **WF-05** reports | **Yes (CW4), single-ERP template `shipped_not_invoiced`** (same key as Zoho ZW4) | Order lines carry `qty_shipped` and `qty_billed` (facts §6); rows where shipped > billed; amounts = open qty × `price` in SQL, per currency | C-L1, C-L7 |
| **WF-03** recovery | **Yes, no new code** | CONTROL errors map to `ErrorClass` (§3); incidents and health per connection | — |
| **WF-02** PO / receipt / bill matching | **Partly (CW5), gated** | PO + lines (`quantity`, `quantity_received`, `quantity_closed`) + receipts + linked incoming invoices in one `GET …/erp/purchase-orders/{id}`. CONTROL already runs its own 3-way match (facts §10). Billed qty per PO line is not exposed (C-L10). Default D-C5: Verzo checks ordered vs received itself and **reads** CONTROL's line-match status for billing instead of recomputing it | C-L6, C-L10 |
| **WF-01** source (draft PO to approve) | **Later (CW6), read-only** | Draft POs (`status = draft`) listed newest-first; Verzo approval; target ERP creates the PO. No write to CONTROL | C-L6, C-L11 |
| **WF-01** target (create PO) | **No, until §11 K4+K5 or C-L8+C-L13** | Header + lines are separate calls; no exact list filter for `import_id`/`reference` → no safe retry | C-L8, C-L12, C-L13 |
| **WF-06** replenishment | **Later (CW7)**: read the advice now, write later | Reads `order-advice` / `store-advice` and min/max (facts §7) to propose; creating the PO is the same unsafe write as WF-01 target | C-L9 + WF-01 target gates |
| **WF-07** orchestration | **Later**: triggers can read orders; steps that write wait | `sales_order_created`-style trigger = poll `GET …/orders?order_by=id` for ids above the cursor (ids are UUIDs, so the cursor is `created_at` + uuid, C-L6); write steps (`ready-for-fulfillment`, `fulfilled`, `convert-shipped-to-invoice`) wait for K1–K5 | C-L6, C-L12 |
| **wf08_dispatch** (sibling plan in progress) | **Reads yes, writes later** | `GET …/orders/pickable`, pick tasks (`…/warehouse-picking/tasks`, only where the module is on), shipments, `in_backorder` status. Exact step list follows the sibling's merged contracts; this plan adds read helpers only | C-L1, C-L9 |
| Webhooks | **No** | Hard-coded signing secret `'1212'` (facts §13) → cannot be trusted. Verzo polls | K6 |

---

## 2. Provider module `apps/api/src/integrations/providers/control/`

Same shape as `providers/zoho/` (client + auth + errors + num + probe + fake). Workflow reads stay in workflow modules (`wf04_stock/read.rs` gets `control_stock`, `wf05_report/read.rs` gets `control_orders`, like `zoho_po`).

| File | Holds |
|---|---|
| `mod.rs` | `Client { outbound, base_url, workspace_uuid, secret: KeySource }`; `get_json(path, query)` builds `<base_url>/v1/workspace/<workspace_uuid>/<path>`, adds `Authorization: Bearer <token>`, `Accept: application/json`; `pages(path, query, cap)` walks `page=1..` with `page_size=100` until `meta.current_page >= meta.last_page`, stops at the run cap with `Partial`, and stops with `unreadable` if a page is empty while `last_page` says more. Pacing: at most 2 requests/s per connection (CONTROL has no limiter of its own, facts §3; D-C4) |
| `auth.rs` | Token handling. Secret = the Sanctum token text `<id>|<token>`. Optional one-time exchange (D-C1): `exchange(base_url, email, password)` → `POST <base_url>/v1/login`, require `token_type == "Bearer"` and that `workspace_ids` contains the configured workspace UUID, return the token; email and password are never stored, logged or returned |
| `errors.rs` | Error map (§3) |
| `num.rs` | `dec(&Value) -> Option<Decimal>` accepts a decimal string (`"12.5"`, `"0.00"`) or a number token (exact text); `""`/`null` → `None`; refuses exponents. `uuid(&Value)` accepts only a canonical UUID string |
| `probe.rs` | Capability checks (§5) |
| `fake.rs` (`#[cfg(test)]`) | Fake server (§6) |

Dispatch changes (explicit, no fall-through):
- `capability::keys_of`: add `"control_360" => CONTROL_CAPABILITIES`. Today `_` gives NetSuite's keys.
- `probe::run`: add `("control_360", Mode::Fake(f))` and `("control_360", Mode::Live)` arms (as Zoho). Today the `_` arm sends it to `SinkClient` → "not connected".
- `connections/dto.rs`: `PROVIDERS` += `"control_360"`; `secret_name("control_360") = "api_key"` (existing name, no secret CHECK change); key field = `base_url`; `check_config` arm (§4).
- `SourceClient` / `SinkClient` (WF-01 roles) get **no** CONTROL variant until CW6.

---

## 3. Error map (`providers/control/errors.rs`)

| CONTROL answer | `ErrorClass` | Detail shown (secret-free) |
|---|---|---|
| Not reached (DNS, connect, timeout, address guard) | `Transient` | "CONTROL could not be reached. It will be tried again." |
| 401 | `Auth` | "CONTROL refused the access token. Create a new token for the integration user." |
| 400 `{"message":"Invalid workspace id"}` | `Validation` | "The CONTROL workspace ID is not valid." |
| 403 | `Permission` | "The CONTROL integration user lacks a permission for this read." + path |
| 404 on a record | `NotFound` | "CONTROL has no such record." |
| 404 `"Page Not Found. If error persists, contact us"` (route fallback) | `Unknown` | "CONTROL does not have this API route (version mismatch?)." |
| 422 `{message, errors}` | `Validation` | first field + message (≤ 200 chars) |
| 422 / 400 `{"error": …Idempotency…}` | `Validation` | CONTROL `error` text (only reachable by writes, CW6+) |
| 429 (proxy, if any: C-L4) | `Transient` | "CONTROL is busy. It will be tried again." |
| 500–504 | `Transient` | "CONTROL had a server error. It will be tried again." |
| 2xx not the expected shape | `Unknown` | "CONTROL sent a reply that could not be read (<what>)." |

Messages from CONTROL are translated en/nl (facts §2), so Verzo never matches on message text except the two fixed English strings above; `ProviderError.code` = HTTP status as text (CONTROL has no error codes).

---

## 4. Connection config and secret

**Config** (`integration_connections.config`, checked in `connections/dto.rs::check_config`; unknown keys → 422):
```json
{ "base_url": "https://<host>",            // https only, existing outbound guard, no path
  "workspace_id": "<CONTROL workspace UUID>" }
```
**Secret** (sealed, `integration_secrets`, name `api_key`): the Sanctum token. The create/update secret body for `control_360` accepts either `{"token": "<id>|<token>"}` or, as a one-time exchange (D-C1), `{"email": "...", "password": "..."}`; with the second, the API calls `auth::exchange`, seals only the token, and drops the email and password before the response. Shown masked (`********`) afterwards.

**Integration user** (CONTROL side, documented on the connection screen): a dedicated CONTROL user, member of only this workspace, with a read-only role (exact permission list from C-L3). Never a person's own login: the token has every right that user has and does not expire (facts §1).

---

## 5. Capability keys and probe

| Key | Constant | Probe call | Wave |
|---|---|---|---|
| `auth.token` | `AUTH_TOKEN` (exists) | `GET …/warehouses?page_size=1` → 200 (token valid + workspace reachable + member) | CW1 |
| `stock_on_hand.read` | `STOCK_ON_HAND_READ` (frozen in contracts §11 for WF-04; added by WF-04 or here, whichever lands first) | `GET …/products/stocks?page_size=1` | CW1 |
| `sales_order.list` | `SALES_ORDER_LIST` (frozen in contracts §12 for Zoho ZW4; added by ZW4 or here, whichever lands first) | `GET …/orders?limit=1` | CW1 |
| `purchase_match.read` | `PURCHASE_MATCH_READ` (exists, WF-02) | `GET …/erp/purchase-orders?limit=1` + `GET …/incoming-invoices?page_size=1` | CW5 |

`CONTROL_CAPABILITIES` grows per wave. A probe costs ≤ 5 calls and runs only on save or "Test connection". A 403 on one key marks that key `degraded`, not the connection.

---

## 6. Fake server (`providers/control/fake.rs`, test-only)

A 127.0.0.1 axum server like `providers/zoho/fake.rs`, serving `/v1/login` and `/v1/workspace/{uuid}/{warehouses, products/stocks, orders, orders/{id}, erp/purchase-orders, erp/purchase-orders/{id}, incoming-invoices}` with bodies built from the resource classes cited in the facts pack (`OrderResource`, `ItemResource`, `StockResource`, `PurchaseOrderResource`, `PurchaseOrderItemResource`), an in-memory store and a request log. Adversarial cases, each a named test:

| Case | Expected Verzo behaviour |
|---|---|
| quantity `"0.00"`, `"5.1"`, `"1.13"`, `"12"` | stored exactly as sent in `numeric` (0, 5.1, 1.13, 12) |
| quantity as JSON number `12.5`, as `""`, as `null`, as `"1e3"` | 12.5; NULL; NULL; `unreadable` |
| id not a UUID | `unreadable`, no row stored |
| `meta.last_page = 3`, page 2 empty | stops, `unreadable` |
| no `meta` (plain list from `?limit=`) | single page |
| 401 | `Auth`, connection `unauthorized`, no retry |
| 400 `Invalid workspace id` | `Validation` |
| 403 on `incoming-invoices` only | `purchase_match.read` degraded, others ok |
| fallback 404 text | `Unknown` "route" detail |
| 422 with `errors` | `Validation`, first field shown |
| 500 then 200 | retried, success |
| Dutch error message | mapped by status, not text |
| login: wrong password (401), workspace not in `workspace_ids` | `Auth` / `Validation` "user is not a member of this workspace"; password never in log or response |
| every request | `Bearer` header, token never in URL or log; only `GET` (+ the one `/v1/login` POST) |

---

## 7. Migrations (timestamps from `20261201200000`, one per wave that needs one, reversible)

| Wave | Migration | Change |
|---|---|---|
| CW1 | `20261201200000_control_provider` | `integration_connections.provider` CHECK += `'control_360'`. Down restores the old CHECK, so it fails while CONTROL rows exist (deletes nothing). No secret-name change (`api_key` exists) |
| CW3 | none expected | WF-04's merged tables take a per-provider record kind; if its `ext_records.kind` CHECK lacks `stock_row`, a `<ts>_control_wf04` adds it |
| CW4 | `<ts>_control_wf05` only if Zoho ZW4 has not merged | `template_key` += `'shipped_not_invoiced'`, `ext_records.kind` += `'sales_order_line'` (same names as ZW4; whichever lands second skips it) |
| CW5 | `<ts>_control_wf02` | `pairs` single-connection rule already widened by Zoho ZW3 (D-Z1); if not merged yet, same change |

---

## 8. Workflow details

### 8.1 WF-04 stock (CW3, after the sibling's WF-04 merges)
- Read: `pages("products/stocks")`, ≤ 100 calls per run (10,000 rows). One record per stock row: `item_ref` = product uuid, `location_ref` = warehouse uuid, `qty_on_hand` = `stock_lvl`, raw keeps `minimal_stock_level`, `maximum_stock_level`, `reserved` (product total). Stock rows with a shelf/bin are summed per product × warehouse **in SQL**.
- Mapping: CONTROL warehouse uuid ↔ the other ERP's location via existing `integration_mappings` entity `location`.
- No "changed since": every run is a full read (D-C3); schedule hourly, like WF-04.
- Tolerance: compare with ≥ 0.01 tolerance because CONTROL rounds to 2 decimals (facts §5).

### 8.2 WF-05 `shipped_not_invoiced` (CW4)
- Read: `GET …/orders?in_status[]=partially_shipped&in_status[]=fulfilled&in_status[]=in_transit` paged (exact filter syntax: fake-tested now, live C-L1), then lines from the list body if present, else `GET …/orders/{id}`. Records `sales_order` + `sales_order_line` (`qty` = `quantity`, raw `qty_shipped`, `qty_billed`, `price`).
- SQL: `open_qty = qty_shipped − qty_billed > 0`; `amount = open_qty × price`, rounded to the currency `decimals` in SQL; per currency, no FX.

### 8.3 WF-02 (CW5, gated)
- Read `GET …/erp/purchase-orders/{id}` (lines, receipts, linked incoming invoices) and `GET …/incoming-invoices/{id}/match-results` per linked bill.
- Verzo checks ordered vs received (`quantity`, `quantity_received`, `quantity_closed`) in SQL; billing status = CONTROL's line-match status (`matched/partial_match/unmatched/overridden`), shown as "CONTROL says", not recomputed (D-C5). Never writes.

---

## 9. Office connection UI (CW2)

- `apps/office/app/(app)/settings/integrations/page.tsx`: provider select gains "CONTROL 360". Fields: base URL, workspace ID (UUID), and either "Paste token" or "Sign in once" (email + password, password input; the help text says the password is used once to get a token and is not stored). Help text (brand "Sayla"): create a dedicated CONTROL user for Sayla with a read-only role; tokens do not expire, so remove the user in CONTROL to revoke.
- Per-provider field lookup (Zoho ZW2 already replaced the hard-coded `odoo ? api_key : private_key`).
- States via shared `Notice`/`EmptyState`: saved, probe result per key, token refused, not a member of the workspace, route missing. No raw codes on screen.
- Playwright: extend `packages/e2e/tests/office/integrations.spec.ts` (fake API) and add `packages/e2e/tests-stack/control-connection.spec.ts` (API in `INTEGRATIONS_PROVIDERS=fake`): create connection both ways, masked secret, per-key probe, validation (non-https URL, bad UUID); desktop + 375 px; no console errors, no failed requests.

---

## 10. Tests by name

**CW1 (client + connection)**
- `control_config_accepts_https_base_url_and_uuid_workspace`, `control_config_refuses_http_path_and_unknown_keys`
- `control_secret_token_sealed_as_api_key_and_masked`
- `control_exchange_seals_token_and_drops_password`, `control_exchange_refuses_workspace_not_in_workspace_ids`, `control_exchange_wrong_password_is_auth`, `control_password_never_logged_or_returned`
- `control_every_request_has_bearer_and_workspace_path`, `control_token_never_in_url_or_log`, `control_reads_are_get_only`
- `control_401_is_auth_without_retry`, `control_400_invalid_workspace_is_validation`, `control_403_is_permission`, `control_record_404_is_not_found`, `control_route_fallback_404_is_unknown`, `control_422_is_validation_with_first_field`, `control_5xx_is_transient`, `control_dutch_message_mapped_by_status`
- `control_dec_parses_strings_exact_never_f64`, `control_dec_empty_and_null_are_none`, `control_dec_refuses_exponent`, `control_uuid_refuses_non_uuid`
- `control_pages_follow_meta_last_page`, `control_pages_stop_on_empty_page_with_more`, `control_pages_respect_run_call_cap`, `control_limit_list_is_single_page`, `control_pacing_max_two_per_second`
- `control_keys_of_returns_control_keys_not_netsuite`, `control_probe_reports_each_key`, `control_probe_403_marks_key_degraded`
- `control_connection_routes_refuse_other_workspace`
- Live (`#[ignore]`, `live.rs`): `live_cl1_control_read`, `live_cl3_control_read_only_role`, `live_cl4_control_rate_limit`, `live_cl5_control_page_shape`, `live_cl7_control_number_types`; `printed_output_never_holds_secrets` extended to CONTROL

**CW2 (UI)**: Playwright cases in §9.

**CW3 (WF-04)**: WF-04's merged suite names with a `control_` prefix, plus `wf04_control_bins_summed_per_warehouse_in_sql`, `wf04_control_tolerance_covers_two_decimal_rounding`, `wf04_control_reserved_not_compared`, `wf04_control_other_workspace_refused`.

**CW4 (WF-05)**: `wf05_control_shipped_not_billed_rows_and_totals_in_sql`, `wf05_control_rounds_to_currency_decimals_in_sql`, `wf05_control_totals_per_currency_no_fx`, `wf05_control_cancelled_and_draft_skipped`, `wf05_control_partial_run_is_labelled`, `wf05_control_other_workspace_refused`; Playwright report screen (fake API), desktop + 375 px.

**CW5 (WF-02)**: `wf02_control_received_vs_ordered_in_sql`, `wf02_control_closed_short_line_not_awaiting`, `wf02_control_billing_status_read_from_match_results`, `wf02_control_po_gone_supersedes_cases`, `wf02_control_reads_only`, `wf02_control_other_workspace_refused`; live `live_cl6_control_parent_updated_at`, `live_cl10_control_billed_qty`.

---

## 11. Missing on the CONTROL side (COTIT owns it; separate repo, separate change)

| # | Gap (evidence) | Smallest honest fix in CONTROL | Unblocks |
|---|---|---|---|
| **K1** | No integration tokens: login only, all abilities, never expire (facts §1) | "Integration tokens" screen: workspace admin creates a Sanctum token for a dedicated user, with abilities (read-only by default) and an expiry; list + revoke | Removes the password exchange (D-C1); least privilege |
| **K2** | No "changed since" (facts §4) | `updated_since` filter + `order_by=updated_at` on orders, POs, stocks, invoices, incoming invoices | Incremental reads instead of full scans |
| **K3** | Numbers rounded through float to 2 dp (facts §5) | Output stored decimals as exact strings (`(string)` of the DB value) in integration responses | Exact quantities |
| **K4** | No exact find by `import_id`/`reference` (facts §9, §12) | `import_source` + `import_id` exact filters on PO and order lists; unique `(workspace_id, import_source, import_id)` | WF-01 target, WF-06 writes (find-before-create) |
| **K5** | PO header and lines are separate calls (facts §9) | Create PO with lines in one transaction (or confirm `bulk-create` does, C-L13) | No half-created POs |
| **K6** | Webhook secret hard-coded `'1212'` (facts §13) | Per-workspace random secret + timestamp in the signed payload | Push instead of poll |
| **K7** | No rate limit (facts §3) | Attach the existing `v1` limiter (or a per-token one) | Protects CONTROL from any integration, Verzo included |
| **K8** | Public `/v1/export/{workspace}/products/stock/{productNr}` builds SQL from a URL segment (facts §14) | Bind parameters; review whether the route should be public | Security (independent of Verzo) |

Reads (CW1–CW4) need none of these. K1 is strongly recommended before any customer pilot. K4 + K5 are required before any CONTROL write.

---

## 12. Open questions (recommended default first)

| # | Question | Default | Alternative |
|---|---|---|---|
| D-C1 | How Verzo gets a token before K1 | Connection form accepts a pasted token **or** a one-time email+password exchange via `POST /v1/login`; only the token is sealed | Token paste only (customer must call `/v1/login` themselves with curl) |
| D-C2 | Provider key | `control_360` | `control` |
| D-C3 | Change detection before K2 | Full read each run, hourly, ≤ 100 calls per run; `Partial` label when capped | Read only orders created in the last N days (`limit_days`) and miss later edits |
| D-C4 | Pacing (CONTROL has no limiter) | ≤ 2 requests/s per connection, ≤ 100 calls per run | No pacing (risk to COTIT's own production) |
| D-C5 | WF-02 billing side | Read CONTROL's own match status; Verzo checks ordered vs received only | Wait for C-L10 and recompute billed qty in SQL |
| D-C6 | CONTROL writes (WF-01 target, WF-06, WF-07, wf08) | None until K4 + K5 (or C-L8 + C-L13 prove a safe path) | Write now with `Idempotency-Key` only (cache 60 min, off by default: not durable) |
| D-C7 | Who builds K1–K8 | A separate CONTROL-repo task, owned by the CONTROL team; Verzo only documents | Verzo team edits CONTROL (outside this repo's rules) |
| D-C8 | Deck wording now | "CONTROL: read integration (stock, orders, purchasing) after CW1–CW4 + C-L1; writes planned" | Keep "integration-ready" (not supported by the code today) |
| D-C9 | Test instance for live gates | A CONTROL staging workspace with a dedicated integration user (COTIT provides) | Local CONTROL via its Docker stack (this repo's rules forbid running it from here) |

---

## 13. Build waves (one child at a time; each plans first, waits for approval, commits locally, never pushes)

| Wave | Scope | Depends on | Size / model |
|---|---|---|---|
| **C0** | Facts pack + this plan (docs only) | — | done in this run |
| **CW0** | Parent appends frozen CONTROL names to `contracts.md` §15 (Zoho = §12, ERPNext = §13, order dispatch = §14) (provider key, config keys, secret body shapes, capability keys, migration name, error details) | C0 approved | parent |
| **CW1** | Migration `20261201200000_control_provider`; `connections/dto.rs`; `providers/control/{mod,auth,errors,num,probe,fake}.rs`; `keys_of` + `probe::run` arms; CW1 tests + live stubs | CW0 | medium; Opus 5.5 medium |
| **Live-C1** | Parent runs C-L1, C-L3, C-L4, C-L5, C-L7 against the CONTROL test workspace (D-C9); facts updated | CW1 merged, test workspace + user exist | parent |
| **CW2** | Office connection UI + Playwright | CW1 | small; Opus 5.5 medium |
| **CW3** | WF-04 CONTROL stock read | WF-04 merged, CW1 | small-medium; Opus 5.5 medium |
| **CW4** | WF-05 `shipped_not_invoiced` for CONTROL | CW1 (+ Zoho ZW4 if it lands first) | medium; Opus 5.5 medium |
| **CW5** | WF-02 CONTROL (D-C5) | CW1, Live-C1; C-L6, C-L10 | medium; Opus 5.5 medium |
| **CW6+** | WF-01 source (read-only), then writes (WF-01 target, WF-06, WF-07 steps, wf08 dispatch) | K1, K4, K5 shipped in CONTROL; C-L8, C-L11–C-L13 | planned later, separate plan revision |

Heavy jobs (cargo, next build, Playwright) go through `~/.genesy/heavy.sh` with `CARGO_TARGET_DIR=/Users/cotit/Documents/genesy/.claude/cargo-target-erp`; children run only their own tests + fmt/clippy/sqlx + `voice:check`; the parent runs the full gate on the merged tip. Never touch `genesy-dev-pg` 54320's `genesy360`.
