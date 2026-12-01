# Zoho Inventory as the third ERP provider (plan rev 0, Z0)

Status: **APPROVED by the parent 2026-11-30 (D-Z1..D-Z10 defaults).** Phase Z0 is docs only. The user approved starting Zoho in parallel on 2026-11-30; NetSuite is now the lowest priority. A sibling child builds WF-04: no wave below touches WF-04 files until WF-04 has merged.

**Inputs**
- Facts: [facts/zoho-inventory.md](facts/zoho-inventory.md) (Z0 pack, gates **Z-L1..Z-L16**). Options and corrections: [ERP-OPTIONS.md](ERP-OPTIONS.md).
- Existing layer: [PLAN-WF02-07.md](PLAN-WF02-07.md) §1–§2 (X1..X7), [contracts.md](contracts.md) §4, §11, WF-02 code on `claude/verzo-wf02-07-plan` (`workflows/wf02_match/*`, contracts §11.18).

**Rules this plan obeys** (CLAUDE.md, PLAN-WF02-07 header)
- Money is exact. Zoho sends money and quantities as JSON numbers typed `double` (facts §14). Verzo parses each number token as exact decimal text (`serde_json` `arbitrary_precision` → `rust_decimal`), binds it as Postgres `numeric`, and does all sums, extensions, variances and cents conversion in SQL. Never `f64`. Ids are kept as exact digit text.
- Every table and query filters by `workspace_id`; every new route has a cross-workspace refusal test.
- Business rules live in `apps/api`. The Office app only collects connection settings and displays results.
- Strict TDD; doc-copied fakes; live claims only after the gate's `#[ignore]` test runs green.
- Pre-release: no feature flags. Facts only: anything not in the pack is a gate or a decision below.

---

## 1. What runs with Zoho, and how

| Workflow | With Zoho | How | Gate before a production claim |
|---|---|---|---|
| **WF-02** PO / receipt / bill matching | **Yes, single-ERP triad** (Zoho holds PO, receives and bills) | `GET /purchaseorders/{id}` returns line `quantity` + `quantity_received` and the PO's `purchasereceives[]` and `bills[]`; `GET /bills/{id}` gives lines with `purchaseorder_item_id`. Billed qty per PO line = SQL sum of non-void bill lines (Zoho has no billed qty per PO line). Control = `received` (Zoho has no `purchase_method`; the matcher already defaults to `received`) | Z-L4, Z-L5, Z-L6 (Z-L7 for scan cost) |
| **WF-05** reports | **Yes, a single-ERP template** `shipped_not_invoiced` | SO lines carry `quantity_shipped` and `quantity_invoiced` (facts §11); rows where shipped > invoiced, amounts in SQL. The two existing cross-ERP templates stay Odoo ↔ NetSuite | Z-L4, Z-L13 |
| **WF-04** stock reads | **Yes, after WF-04 merges** | `GET /items/{id}` `locations[]` → per-location `location_stock_on_hand` / `location_available_stock` into the X1 kind WF-04 uses for per-location stock | Z-L12 |
| **WF-03** recovery | **Yes, no new code** | Zoho errors map to the existing `ErrorClass`; incidents and health work per connection | — |
| **WF-01** source (requests to approve) | **No (not now)** | Zoho has no RFQ/requisition object in the pages read; a draft PO could stand in, but approval then belongs to Zoho's own `submit/approve` (Professional+) | D-Z6 |
| **WF-01** target (create PO) | **No (not now)** | `POST /purchaseorders` with `ignore_auto_number_generation=true` and `purchaseorder_number` = correlation id is possible, but no documented PO list filter finds it again (find-by-external-id) and duplicate-number behaviour is unknown | Z-L14, Z-L7, D-Z6 |
| **WF-06** replenishment, **WF-07** orchestration | **Later** | Zoho has `reorder_level` and a replenishment module; WF-06/07 are not built yet | — |
| Webhooks | **No** | Premium+ only and unsigned per the docs read; Verzo polls | Z-L15 |

---

## 2. Provider module layout `apps/api/src/integrations/providers/zoho/`

Same shape as `providers/netsuite/` (auth + client + errors + probe). Workflow reads stay in the workflow modules (`workflows/wf02_match/read.rs` gets `zoho_po`, as it has `odoo_po`).

| File | Holds |
|---|---|
| `mod.rs` | `Client { outbound, endpoints, organization_id, client_id, secret: KeySource }`; `get_json(path, query)` adds `organization_id` to every query and the `Authorization: Zoho-oauthtoken …` header; `pages(path, query, cap)` walks `page` / `per_page=200` until `page_context.has_more_page` is false, stops at the row ceiling or the per-run call cap and says so (`Partial`), and stops with `unreadable` if a page is empty while `has_more_page` is true |
| `dc.rs` | Fixed data-centre table: `com, eu, in, com.au, ca` → API host `https://www.zohoapis.<dc>` and accounts host (`accounts.zoho.<dc>`, Canada `accounts.zohocloud.ca`). `jp`, `com.cn`, `sa` are refused until Z-L16 gives their accounts hosts. Hosts never come from user input or from the token response |
| `auth.rs` | Refresh-token grant (`POST <accounts>/oauth/v2/token`, form body `grant_type=refresh_token&client_id&client_secret&refresh_token`; `redirect_uri` only if Z-L2 says it is needed). Process-wide cache per connection, dropped 60 s before `expires_in`; single-flight per connection (one refresh at a time). A 401 on an API call drops the cache, refreshes once and retries once. `api_domain` must equal the DC table host, else `Auth` "This Zoho account is in a different data centre". Tokens and secrets are never logged or persisted |
| `errors.rs` | Error map (§3) |
| `num.rs` | Exact parsing: `id(&Value) -> Option<String>` accepts a JSON string of digits or an integer number token (exact text, also > 2^53) and refuses fractions or exponents; `dec(&Value) -> Option<Decimal>` accepts a number token or a decimal string; `""` → `None` (unknown, never zero) |
| `probe.rs` | Capability checks (§5) |
| `fake.rs` (`#[cfg(test)]`) | Doc-copied fake server (§6) |

Dispatch changes (small, explicit):
- `capability::keys_of`: add an explicit `"zoho_inventory" => ZOHO_CAPABILITIES` arm. Today the `_` arm gives every non-Odoo provider NetSuite's keys; a Zoho row would silently get the wrong checks.
- `probe::run`: add a `"zoho_inventory"` branch that builds `zoho::Client` and calls its `test()`. Today its `else` sends every non-Odoo row to `SinkClient`, which would fail with "not connected".
- `SourceClient` / `SinkClient` are WF-01 roles and get **no** Zoho variant (Zoho is neither in WF-01).

---

## 3. Error map (`providers/zoho/errors.rs`)

All Zoho calls in Z waves are reads, so anything that may pass on retry is `Transient`.

| Zoho answer | `ErrorClass` | Detail shown (secret-free) |
|---|---|---|
| Request never answered (DNS, connect, timeout, address guard) | `Transient` | "Zoho could not be reached. It will be tried again." |
| 429 + `code` 44 (per-minute block) | `Transient` | "Zoho's per-minute limit was reached. It will be tried again." |
| 429 + `code` 45 (per-day) | `Transient` + read run `failed` | "Zoho's daily API limit for this organization is used up. Verzo tries again tomorrow." The scan then skips the connection until the budget check passes (§4) |
| 429 + `code` 1070 (concurrency) or 429 without code | `Transient` | "Zoho is busy. It will be tried again." |
| 401 after one refresh + retry | `Auth` | "Zoho refused the access token. Create a new Self Client code and save a new refresh token." |
| Token endpoint refuses the refresh token / client (body per Z-L2) | `Auth` | same as above |
| 403 (not in Zoho's list; shape per Z-L9) | `Permission` | "The Zoho token lacks a scope for this read." + scope name |
| 404, or a 4xx whose `code` means "does not exist" (e.g. 1002, per Z-L9) | `NotFound` | "Zoho has no such record." |
| 400 | `Validation` | Zoho `message` (≤ 200 chars) + `code` |
| 405 | `Unknown` | "Zoho refused the request method." |
| 500, 502, 503, 504 | `Transient` | "Zoho had a server error. It will be tried again." |
| 2xx with `code != 0` | `Unknown` (until Z-L9 maps codes) | Zoho `message` + `code` |
| 2xx not the documented shape | `Unknown` | "Zoho sent a reply that could not be read (<what>)." |

`ProviderError.code` = Zoho's numeric `code` as text; `http_status` = HTTP status. Backoff uses the existing job retry; code 44 and 1070 need no special wait until Z-L8 shows a `Retry-After`.

---

## 4. Connection config, secrets, call budget

**Config** (`integration_connections.config`, checked in `connections/dto.rs::check_config`; unknown keys → 422):
```json
{ "data_centre": "com" | "eu" | "in" | "com.au" | "ca",
  "organization_id": "<1..30 digits>",
  "client_id": "<Self Client id, 1..200 chars>",
  "daily_call_budget": 1..100000 (default 500) }
```
- `client_id` is not a secret (the NetSuite `client_id` is stored the same way).
- **Secret** (sealed, `integration_secrets`): one secret named `oauth_refresh` holding JSON `{"client_secret": "...", "refresh_token": "..."}`. One sealed blob keeps the existing "one secret per provider" shape (`secret_name(provider)`, masked as `********`). Both values are needed together on every refresh.
- **Call budget** (no new table): before each Zoho read run, SQL sums `ext_read_runs.pages` for the connection since 00:00 UTC; if the sum plus the run's cap exceeds `daily_call_budget`, the run is not started and the screen says "Zoho daily budget used; next read after 00:00 UTC". Each Zoho HTTP call counts as one page. Default 500 = half of Free's 1,000/day, leaving the rest for the customer's own use. Per-run cap: 100 calls (`Partial::PageLimit` when hit).
- **Refresh-token limit:** Zoho keeps 20 refresh tokens per user and deletes the oldest (facts §1a). Verzo never mints one; the connection screen says that creating many more tokens for the same user can revoke Verzo's.

---

## 5. Capability keys and probe

| Key | Constant | Probe call (1 call each, `per_page=1`) | Wave |
|---|---|---|---|
| `auth.token` | `AUTH_TOKEN` (exists) | refresh grant | ZW1 |
| `organization.read` | `ORGANIZATION_READ` (new) | `GET /organizations/{organization_id}`: org exists, has `currency_code` and `price_precision` | ZW1 |
| `purchase_match.read` | `PURCHASE_MATCH_READ` (exists, WF-02) | `GET /purchaseorders`, `GET /bills`, `GET /purchasereceives` all 2xx | ZW1 |
| `sales_order.list` | `SALES_ORDER_LIST` (new) | `GET /salesorders` | ZW4 |
| WF-04 stock key | WF-04's key from contracts §11.4 | `GET /items` | ZW5 |

`ZOHO_CAPABILITIES` grows per wave. A full probe costs ≤ 7 calls and runs only on save or "Test connection" (no schedule), so it never eats the daily budget. The probe stores `plan_name` from `GET /organizations` (list) in the probe detail when present (informational; it is absent from get-one, facts §5).

---

## 6. Doc-copied fake server (`providers/zoho/fake.rs`, test-only)

A 127.0.0.1 axum server like `wf01_purchase/fake_netsuite.rs`, serving `/oauth/v2/token` and `/inventory/v1/{organizations,purchaseorders,purchasereceives,bills,items,salesorders,invoices}` with bodies copied from the facts pack examples, an in-memory store, and a request log. Adversarial cases, each a named test:

| Case | Expected Verzo behaviour |
|---|---|
| ids as JSON numbers, as strings, and one > 2^53 (`2077500000000002000`) | stored as the exact digit text |
| id sent as `4.8E15` or `1.5` | `unreadable`, no row stored |
| money `40.6`, `350`, `0.30000000000000004` (artificial) | stored exactly as sent in `numeric`; SQL rounding uses `price_precision` |
| stock `""`, `"12.5"`, `12.5` | `NULL`, 12.5, 12.5 |
| status `Partially_Received` vs `partially_received` | compared case-insensitively, stored raw |
| `has_more_page: true` with an empty page | stops, `unreadable` (no endless loop) |
| no `page_context` | single page |
| 401 → refresh → 200 | one refresh, one retry, success |
| 401 twice | `Auth`, connection `unauthorized` |
| token reply with a different `api_domain` | `Auth` (DC mismatch) |
| 429 code 44, 45, 1070, bare 429 | `Transient`; 45 marks the run failed and blocks further runs that day |
| 200 with `code: 1002` | `Unknown` with message |
| 404 code 1002 on a PO | PO gone → WF-02 supersedes its cases |
| 500 then 200 | retried, success |
| every request | carries `organization_id` in the query and `Zoho-oauthtoken` in the header; token never in a URL; only `GET` except the token `POST` |

---

## 7. Migrations (one reversible migration per wave that needs one, timestamp after the merged tip)

| Wave | Migration | Change |
|---|---|---|
| ZW1 | `<ts>_zoho_provider` | `integration_connections.provider` CHECK += `'zoho_inventory'`; `integration_secrets.name` CHECK += `'oauth_refresh'`. Down: restores the old CHECKs, so it fails while Zoho rows exist (deletes nothing) |
| ZW3 | `20261130170000_zoho_wf02` | As built (contracts §12.8, D-Z1/D-Z3 mechanism changed): `integration_pairs_distinct` allows source = target for `wf02_match`/`wf05_report` (single-system pair, target = source, no nullable column); no `doc_ext_id` (Zoho bill lines carry their bill's status and currency); WF-02 `triad_owner` accepts `zoho_inventory` (Rust validation) |
| ZW4 | `20261130180000_zoho_wf05` | `report_definitions.template_key` / `report_runs.template_key` CHECK += `'shipped_not_invoiced'`; `ext_records.kind` CHECK += `'sales_order_line'` |

---

## 8. Workflow details

### 8.1 WF-02 Zoho triad (ZW3)
- **Scan** (`wf02_match_scan`, existing job, hourly): for a pair with `triad_owner = zoho_inventory`, list POs (`GET /purchaseorders`, 200 per page). List rows carry `last_modified_time` (facts §17, schema), so enqueue POs whose row value is newer than the cursor. Because no source says a receive or bill bumps the PO time (Z-L7), also enqueue POs whose status is not `closed`, `cancelled`, `billed` or `draft` and whose last match run is older than 24 h (D-Z5). `…/matches/{po_ref}/rerun` covers anything missed.
- **Read** (`wf02_match/read.rs::zoho_po`): `GET /purchaseorders/{id}` (1 call) + `GET /bills/{id}` per entry in `bills[]`. Receives are stored from the PO's `purchasereceives[]` (no extra call). Records: `purchase_order` (`currency_ref` = `currency_code`, `source_modified_at` = `last_modified_time`), `purchase_order_line` (`qty` = `quantity`, `amount` = `item_total`, `item_ref` = `item_id`, `uom_ref` = `unit`), `receipt` per receive, `bill` (`state` = `status`), `bill_line` (`parent_ext_id` = `purchaseorder_item_id`, `doc_ext_id` = bill id, `qty`, `amount` = `item_total`).
- **Matcher** (`wf02_match/repo.rs::fill_lines`, one SQL statement, D-Z3): `recv` = `CASE provider WHEN 'zoho_inventory' THEN (raw->>'quantity_received')::numeric ELSE (raw->>'qty_received')::numeric END`; `billed` = Odoo `qty_invoiced`, Zoho SQL sum of bill-line `qty` over bills whose status is not `void` (draft rule per Z-L6); bill join `b.ext_id = coalesce(l.doc_ext_id, l.raw->'move_id'->>0)`. Odoo results unchanged (existing WF-02 tests stay green).
- **Never writes** to Zoho; no payment, no approval verbs.

### 8.2 WF-05 `shipped_not_invoiced` (ZW4)
- One connection, no join rule. Read: `GET /salesorders` (paged) then `GET /salesorders/{id}` for orders not `void`/`draft` (list has no date filter: Z-L7), within the call budget; `sales_order` + `sales_order_line` records (`qty` = `quantity`, raw keeps `quantity_shipped`, `quantity_invoiced`, `rate`).
- Rows and totals in SQL: `open_qty = quantity_shipped − quantity_invoiced > 0`; `amount = open_qty × rate` rounded to the sales order's own `price_precision` (SO GET-one carries it, ZI/salesorders example), per currency; date range on SO `date` in the workspace time zone. Verzo tool: existing `reports_cross_runs_create` with the new template key (operation-policy unchanged except the enum).

### 8.3 WF-04 stock (ZW5, after the sibling's WF-04 merges)
- `GET /items` (paged, `last_modified_time` filter after the first full read) for changed ids, then `GET /itemdetails` for their `locations[]` (the list schema has none, facts §17). One per-location record per item and location. Exact WF-04 kind, key and compare rules come from WF-04's merged contracts §11.8; this plan adds nothing to them.

---

## 9. Office connection-setup UI (ZW2)

- `apps/office/app/(app)/settings/integrations/page.tsx`: provider select gains "Zoho Inventory". Its fields: data centre (select of the 5 supported), organization ID, client ID, client secret and refresh token (password inputs; saved together as the `oauth_refresh` secret; shown masked afterwards), daily call budget (number, default 500). Help text names where each value comes from (API Console Self Client; the org id where the Zoho UI shows it, exact place recorded by the browser prompt) and that secrets are never shown again.
- Existing hard-coded `provider === "odoo" ? "api_key" : "private_key"` checks become a small per-provider lookup.
- Pair setup for WF-02/WF-05 single-ERP: source = the Zoho connection, target "none" (D-Z1). The existing Odoo → NetSuite pair form is unchanged.
- Every state uses the shared `Notice`/`EmptyState` (connection saved, probe failed per key, budget used, unauthorized). No raw codes on screen; the Zoho `code` appears only inside "Details".
- Playwright: extend `packages/e2e/tests/office/integrations.spec.ts` (fake API) and add a stack test under `packages/e2e/tests-stack/` with the API in `INTEGRATIONS_PROVIDERS=fake` mode: create Zoho connection, masked secret, probe result per key, validation errors (bad org id, unsupported DC); desktop + 375 px; no console errors, no failed requests.

---

## 10. Tests by name

**ZW1 (client + connection)**
- `zoho_config_accepts_supported_dc_and_digit_org_id`, `zoho_config_refuses_jp_cn_sa_and_unknown_keys`
- `zoho_secret_sealed_as_one_oauth_refresh_blob_and_masked`
- `zoho_refresh_caches_token_until_60s_before_expiry`, `zoho_refresh_is_single_flight_per_connection`
- `zoho_401_refreshes_once_then_retries_once`, `zoho_second_401_is_auth`
- `zoho_api_domain_mismatch_is_auth`
- `zoho_every_request_has_org_id_query_and_oauth_header`, `zoho_token_never_in_url_or_log`
- `zoho_429_codes_44_45_1070_are_transient`, `zoho_code_45_blocks_runs_until_utc_midnight`
- `zoho_400_is_validation_with_code`, `zoho_404_is_not_found`, `zoho_5xx_is_transient`, `zoho_200_with_nonzero_code_is_unknown`
- `zoho_ids_kept_exact_above_2_pow_53`, `zoho_id_with_exponent_or_fraction_is_unreadable`
- `zoho_decimals_parse_exact_never_f64`, `zoho_empty_stock_string_is_null_not_zero`
- `zoho_pages_follow_has_more_page`, `zoho_pages_stop_on_empty_page_with_more_flag`, `zoho_pages_respect_run_call_cap`
- `zoho_budget_check_sums_pages_since_utc_midnight_in_sql`
- `zoho_keys_of_returns_zoho_keys_not_netsuite`, `zoho_probe_reports_each_key`, `zoho_probe_permission_marks_degraded`
- `zoho_connection_routes_refuse_other_workspace`
- Live (`#[ignore]`, `live.rs`): `live_zl2_zoho_self_client_refresh`, `live_zl3_zoho_id_types`, `live_zl8_zoho_rate_limits`, `live_zl9_zoho_error_shapes`, `live_zl10_zoho_per_page_max`, `live_zl16_zoho_paths_and_zones`; `printed_output_never_holds_secrets` extended to Zoho values

**ZW2 (UI)**: Playwright `integrations.spec.ts` Zoho cases + stack `zoho-connection.spec.ts` (§9).

**ZW3 (WF-02)**
- `wf02_zoho_full_match_is_matched`, `wf02_zoho_partial_receive_awaits_receipt`, `wf02_zoho_billed_over_received_opens_case`
- `wf02_zoho_billed_qty_is_sql_sum_of_bill_lines`, `wf02_zoho_void_bill_not_counted`
- `wf02_zoho_status_case_insensitive`, `wf02_zoho_currency_mismatch_opens_case`
- `wf02_zoho_po_gone_supersedes_cases`, `wf02_zoho_429_retries_then_succeeds`, `wf02_zoho_budget_used_skips_scan`
- `wf02_zoho_reads_only` (fake log: GET + token POST only), `wf02_zoho_single_connection_pair_allowed_only_for_read_workflows`
- `wf02_odoo_results_unchanged_after_neutral_matcher` (existing WF-02 suite green)
- `wf02_zoho_other_workspace_refused`
- Live: `live_zl4_zoho_number_encoding`, `live_zl5_zoho_triad_links`, `live_zl6_zoho_statuses`, `live_zl7_zoho_change_detection`

**ZW4 (WF-05)**
- `wf05_zoho_shipped_not_invoiced_rows_and_totals_in_sql`, `wf05_zoho_rounds_to_price_precision_in_sql`, `wf05_zoho_totals_per_currency_no_fx`
- `wf05_zoho_void_and_draft_orders_skipped`, `wf05_zoho_budget_partial_is_labelled`, `wf05_zoho_other_workspace_refused`
- Playwright: cross report screen with the new template (fake API), desktop + 375 px
- Live: `live_zl13_zoho_sales_quantities`

**ZW5 (WF-04)**: names follow WF-04's merged suite with a `zoho_` prefix; live `live_zl12_zoho_stock_locations`.

---

## 11. Out of scope

- Any write to Zoho (PO create, approve/submit/reject, receive, bill, adjustment, transfer); payments of any kind.
- Zoho as WF-01 source or target; Zoho approval verbs (D-Z6).
- Webhooks, custom functions, Deluge (Premium+, unsigned).
- Zoho Books objects outside Inventory (vendor credits, payments, journals); the Inventory–Books sync itself.
- Composite items, serial/batch tracking, bins/storage locations, item variants/item masters beyond reading `item_id`.
- Data centres `jp`, `com.cn`, `sa` until Z-L16; the registered-client (redirect) OAuth flow (Self Client only).
- Cross-ERP joins Zoho ↔ Odoo or Zoho ↔ NetSuite.
- Any "integrated with Zoho" claim before the gates for that workflow pass.

---

## 12. Open questions (recommended default first)

| # | Question | Default | Alternative |
|---|---|---|---|
| D-Z1 | Single-ERP customers have one connection; pairs require two | Make `target_connection_id` nullable for `wf02_match` and `wf05_report` only (ZW3 migration) | WF-02/05 keyed by connection instead of pair (larger change to frozen contracts) |
| D-Z2 | Secret storage | One sealed secret `oauth_refresh` = `{client_secret, refresh_token}` | Two secrets (needs `secret_name` to return a list; more UI and API change) |
| D-Z3 | Matcher inputs differ by provider | One SQL `CASE` on the connection's provider for `recv` / `billed` + new `ext_records.doc_ext_id` | Readers write neutral `qty_received` / `qty_billed` columns (changes the Odoo reader too) |
| D-Z4 | Call budget | `daily_call_budget` config, default 500/day, checked in SQL over `ext_read_runs.pages`; per-run cap 100 | A budget table with exact per-call counting incl. probes and token calls |
| D-Z5 | Change detection until Z-L7 | Re-read open-status POs at most once per 24 h; manual rerun | List every PO every hour (≈ 24+ calls/day per 200 POs, plus a GET per PO) |
| D-Z6 | Zoho in WF-01 | Not in Z waves; revisit after Z-L7, Z-L11, Z-L14 | Zoho as WF-01 target with `purchaseorder_number` = correlation id |
| D-Z7 | Draft / pending-approval bills | Count them like Odoo drafts (D-25) and label "draft", if Z-L6 shows such a status | Count only `open`/`paid`/`overdue` |
| D-Z8 | Data centres | Ship `com, eu, in, com.au, ca` (documented accounts hosts) | Add `jp, com.cn, sa` after Z-L16 |
| D-Z9 | Test org plan | Free org + 14-day trial (approvals/webhooks not used); no paid plan | Professional trial window for Z-L11 only |
| D-Z10 | `organization_id` entry | User types it (shown on the Zoho org profile; the browser prompt records it) | Probe calls `GET /organizations` and lets the user pick (needs a pre-save token exchange) |

---

## 13. Build waves (one child at a time; each plans first, waits for approval, commits locally, never pushes)

| Wave | Scope | Depends on | Size / model |
|---|---|---|---|
| **Z0** | This plan, facts pack, ERP-OPTIONS corrections, browser prompt (docs only) | — | done in this run |
| **ZW0** | Parent appends frozen Zoho names to `contracts.md` §12 (provider key, config keys, secret name, capability keys, migration names, error details, template key) | Z0 approved | parent |
| **ZW1** | Migration `zoho_provider`; `connections/dto.rs` rules; `providers/zoho/{mod,dc,auth,errors,num,probe,fake}.rs`; `keys_of` + `probe::run` arms; budget check helper; ZW1 tests + live stubs | ZW0 | medium; Opus 5.5 medium |
| **Live-Z1** | Parent first writes `~/.verzo/zoho-exchange.sh <dc>` (reads the grant code from stdin, POSTs the documented Self Client exchange to the DC's accounts host with `LIVE_ZOHO_CLIENT_ID`/`LIVE_ZOHO_CLIENT_SECRET` from `live.env`, writes only `LIVE_ZOHO_REFRESH_TOKEN=` back, prints nothing secret). User runs `ZOHO-BROWSER-PROMPT.md`; parent runs Z-L2, Z-L3, Z-L8, Z-L9, Z-L10, Z-L16 and copies results into the facts pack | ZW1 merged, org exists | parent |
| **ZW2** | Office connection UI + Playwright (fake and stack) | ZW1 | small; Opus 5.5 medium |
| **ZW3** | WF-02 Zoho triad: migration `zoho_wf02`, `zoho_po` read, neutral matcher, scan rule, single-connection pairs | ZW1 (Live-Z1 recommended first) | medium-large; Opus 5.5 high (shared matcher SQL) |
| **ZW4** | WF-05 `shipped_not_invoiced`: migration `zoho_wf05`, SO read, SQL template, report screen test | ZW3 (pairs change) | medium; Opus 5.5 medium |
| **ZW5** | WF-04 Zoho stock read | sibling WF-04 merged, ZW1 | small-medium; Opus 5.5 medium |
| **Live-Z2** | Z-L4, Z-L5, Z-L6, Z-L7, Z-L12, Z-L13 against the test org with sample data; facts update | ZW3–ZW5 | parent |

Heavy jobs (cargo, next build, Playwright) go through `~/.genesy/heavy.sh` with the shared `CARGO_TARGET_DIR`; children run only their own tests + fmt/clippy/sqlx; the parent runs the full gate on the merged tip.

---

## 14. Addendum (2026-11-30, user instruction): remaining workflows from the public docs

**Rule from the user (2026-11-30):** Zoho work does not wait for a Zoho account or sandbox. Every wave below is built from the public API pages against the doc-copied fake (`providers/zoho/fake.rs`), with every unstated behaviour a live gate (Z-L*). No "integrated with Zoho" claim until its gates pass. Migrations start at `20261201235000` (after WF-08; renamed at ship 2026-12-01) (the ERPNext child owns `20261130190000`–`20261130220000`). **Status: approved 2026-11-30 (defaults D-Z11..D-Z19; D-Z20 = target = source). ZW5, ZW6, ZW7 built (ZW6 as contracts §12.12, no migration); ZW8 read sub-wave built (contracts §12.13: trigger + wait as `params.system`, migration `20261202010000_zoho_wf07`); ZW9 read + options built (contracts §12.14, migration `20261202020000_zoho_wf08`); next: ZW8 writes (package, shipment, invoice) and the ZW9 picklist write, each after its live gate.**

Facts cited as `F§n` = `facts/zoho-inventory.md` section n; `ZI/<module>` = `https://www.zoho.com/inventory/api/v1/<module>/` (pages downloaded 2026-11-30 to `~/.verzo/research/zoho/`).

### 14.1 ZW5: WF-04 stock per location (after the WF-04 child merges)

| Need | Zoho call / field | Source | Verdict |
|---|---|---|---|
| Items changed since last read | `GET /items?last_modified_time=<yyyy-MM-ddTHH:mm:ssZ>` (on/after), `page`/`per_page` | F§9, ZI/items | VERIFIED (param); live format Z-L7 |
| Per-location stock | `GET /itemdetails?item_ids=…` or `GET /items/{id}`: `locations[]` with `location_id`, `location_stock_on_hand`, `location_available_stock`, `location_actual_available_stock` (all typed **string**, example `""`) | F§9, F§17 (YML: the list response has no `locations`) | PARTIAL: units and `""` meaning are Z-L12 |
| Location list (scope mapping) | `GET /locations` (scope `ZohoInventory.settings.READ`) | F§10 | VERIFIED |
| Item-level totals | `stock_on_hand`, `available_stock` (string in the table, number in the example) | F§9 | DOC CONFLICT; the parser takes both (Z-L4) |

- **How:** a Zoho reader writes the X1 kind WF-04 uses for per-location stock (name from WF-04's merged contracts §11.8), `location_ref` = `location_id`, `qty` = exact decimal of `location_stock_on_hand`; `""` → NULL and the comparison says "unknown", never 0.
- **Capability:** `stock_on_hand.read` joins `ZOHO_CAPABILITIES` (probe: `GET /items?per_page=1`).
- **Budget:** `GET /itemdetails` batches ids; the batch limit is **UNVERIFIED** (new gate Z-L17: limit, and whether it returns `locations[]` as its schema says).

### 14.2 ZW6: WF-06 replenishment proposals

| Need | Zoho call / field | Source | Verdict |
|---|---|---|---|
| Reorder point per item | item `reorder_level` (double); `filter_by=Status.Lowstock` on `GET /items` | F§9, ZI/items | VERIFIED (field, filter); what "Lowstock" compares (total or per location) is **UNVERIFIED** |
| Per-location rules | `GET /items/{item_id}/locations/replenishments` → `replenishment_configuration_id`, `location_id`, `status` (`active`/`paused`), `type` (`auto`/`manual`), `order_type` (`purchase_order`/`transfer_order`), `reorder_level`, `max_stock_level`, `order_multiple`, `min_order_quantity`, `max_order_quantity`, `preferred_vendor_id`, `preferred_location_id` | ZI/replenishment (Attribute list) | VERIFIED (fields) |
| Zoho's own suggestions | `GET /replenishments/tasks` (`filter_by` `Status.All/Pending/Replenished/Completed/Dismissed`, `location_ids`, `vendor_ids`; scope `items.READ`); `GET /replenishments/tasks/{task_id}`; `GET /replenishments/orders?replenishment_configuration_id=&order_type=` | ZI/replenishment | VERIFIED (operations); task body fields and plan gating are Z-L18 |
| Write: create the purchase | `POST /purchaseorders` (required `vendor_id`, `line_items[]`; `purchaseorder_number` with `ignore_auto_number_generation=true`), or Zoho's own `POST /replenishments/{id}/tasks/generate` | F§6a, ZI/replenishment | VERIFIED (contract); duplicate behaviour Z-L14 |

- **How (default D-Z12):** Verzo proposals from Zoho rules + per-location stock (ZW5), computed in SQL like WF-06 (`max_stock_level − on_hand`, rounded up to `order_multiple`, clamped to the min/max order quantity, all `numeric`). Approval in Flow; execution writes **one draft PO** in Zoho (`purchaseorder_number` = `vz-<32hex>` correlation, `ignore_auto_number_generation=true`, `reference_number` = proposal id), at most once through the existing attempt row; never `status/issued`, never approve.
- **Re-find before retry:** no documented PO list filter by number (F§6a) → a list scan within budget until Z-L14 shows a filter; an ambiguous result goes to reconciliation, as WF-01.
- **Gates:** Z-L14, Z-L18, Z-L19 (draft PO create: required fields under a real org's settings, tax defaults).
- **Migration:** none (built: WF-06's refs and CHECKs fit; contracts §12.12).

### 14.3 ZW7: WF-01 with Zoho

| Role | Zoho calls | Source | Verdict |
|---|---|---|---|
| **Target** (Flow-approved request → Zoho PO) | `POST /purchaseorders?ignore_auto_number_generation=true` with `purchaseorder_number` = correlation id, `vendor_id`, `line_items[{item_id, quantity, rate, location_id?}]`, `reference_number`; read back `GET /purchaseorders/{id}`; find-by-external-id = list scan (no filter documented) | F§6a, F§6b | PARTIAL: Z-L14, Z-L19 |
| **Source** (Zoho draft PO → Flow approval) | `GET /purchaseorders` rows (`status` draft / pending_approval, `last_modified_time`), `GET /purchaseorders/{id}` | F§6, F§17 | PARTIAL: Z-L6, Z-L7 |
| Native approval (Professional+) | `POST /purchaseorders/{id}/submit`, `…/approve`, `…/reject` (`reason` ≤ 500), `…/approve/final`; bulk `POST /purchaseorders/submit|approve?purchaseorder_ids=` (scope `purchaseorders.UPDATE`) | F§6a | VERIFIED (contract); behaviour and plan error Z-L11 |

- **Default D-Z13:** Zoho as **WF-01 target first** (Odoo RFQ → Flow approval → Zoho PO), a `SinkClient::Zoho` variant behind the existing `PurchaseOrderSink` (`find_by_external_id`, `create`, `read`). Flow stays the approver; Zoho's native approval is not driven.
- **Money:** `rate` sent as the snapshot's exact decimal; Zoho computes tax; read-back compares untaxed totals in SQL (WF-01 R3-§2b).
- **Gates:** Z-L11, Z-L14, Z-L19, Z-L20 (create reply: node name, 201 vs 200), write-scope probe (`purchaseorders.CREATE`).
- **Migration** `20261201010000_zoho_wf01` only if a provider CHECK appears (today `pairs::service::side` enforces providers in Rust).

### 14.4 ZW8: WF-07 steps (SO → package → shipment → invoice)

| Step (new library key) | Zoho call | Source | Writes | Verdict |
|---|---|---|---|---|
| `zoho_sales_order_created` (trigger) | `GET /salesorders` pages; rows carry `last_modified_time`, `status`, `quantity_shipped`, `quantity_invoiced` | F§11, F§17 | no | PARTIAL: Z-L7, Z-L13 |
| `zoho_wait_shipped` (wait_until) | `GET /salesorders/{id}` → `packages[]` (`status`, `shipment_status`, `shipment_date`), line `quantity_shipped` | F§11 | no | PARTIAL: Z-L13 (shipped vs delivered) |
| `zoho_create_package` (action) | `POST /packages?salesorder_id=` with `date`, `line_items[]` (line field names to confirm: Z-L21) | ZI/packages | yes | PARTIAL |
| `zoho_create_shipment` (action) | `POST /shipmentorders?package_ids=&salesorder_id=` with `date`, `delivery_method`, `shipment_number`, `tracking_number`; `POST /shipmentorders/{id}/status/delivered` | F§11 | yes | VERIFIED (required fields); no list endpoint, re-find via the SO's `packages[]` |
| `zoho_invoice_after_shipment` (action) | `POST /invoices` with `customer_id`, `line_items[{salesorder_item_id, …}]` (`salesorder_item_id` = SO `line_item_id`), `reference_number` = correlation | F§11, ZI/invoices | yes | PARTIAL: SO link Z-L23; re-find by `GET /invoices?reference_number=` (documented filter) |

- **Default D-Z15:** read steps (trigger, wait) + `manual_handoff` first; then package, shipment, invoice one sub-wave each, each at most once with a re-find before retry.
- **Gates:** Z-L13, Z-L21 (package line field, partial packing), Z-L22 (shipment reply, duplicate `shipment_number`), Z-L23 (invoice from SO lines links the SO and bumps `quantity_invoiced`).
- **Migration** `20261202010000_zoho_wf07` (built): the single-system pair CHECK gains `wf07_custom`. As built, the read steps are `params.system = "zoho_inventory"` on the existing keys, not new keys.

### 14.4a ZW9: WF-08 order dispatch ("can this order ship today?")

Sibling plan: `PLAN-WF08-DISPATCH.md` (branch `claude/dispatch-wf-b2f261`, Odoo first, waiting for approval). Zoho follows the same flow (check → options `ship_all`/`split`/`wait` → approval → execute → verify) with Zoho objects. `ZI/picklists` = `https://www.zoho.com/inventory/api/v1/picklists/`, read 2026-11-30 (Create section and response examples verbatim; Set Status and the page tail only as a summary, so those rows are PARTIAL).

| Step | Zoho call / field | Source | Writes | Verdict |
|---|---|---|---|---|
| Look up the order | `GET /salesorders?salesorder_number=…`? **not documented** → `GET /salesorders` pages (list rows carry `salesorder_number`, `status`, `shipment_date`), then `GET /salesorders/{id}`: lines `line_item_id`, `item_id`, `quantity`, `quantity_packed`, `quantity_shipped`, `unit`, line `location_id`; header `shipment_date`, `location_id`, `packages[]` | F§11, ZI/salesorders | no | PARTIAL: number lookup costs list pages (Z-L24) |
| Verify stock | `GET /items/{item_id}` (or `/itemdetails`) `locations[]` → `location_available_stock` / `location_actual_available_stock` for the SO line's `location_id`; open qty = `quantity − quantity_packed` (SQL) | F§9, ZI/items | no | PARTIAL: Z-L12, Z-L17; meaning of available vs actual available is Z-L25 |
| Expected date of the short part | open POs for the item: `GET /items/{id}/…` "List purchase orders for an item" (operation listed in the nav; fields not read) → PO `delivery_date` | ZI/items nav | no | **UNVERIFIED** (Z-L26); default: no date, answer "no expected date in Zoho" |
| Reserve | **No reservation / committed-stock call in the pages read** (items, salesorders, packages, picklists) | — | — | Not offered; `reserve` step is `not_needed` for Zoho |
| Pick list for the part that ships now | `POST /picklists` (scope `picklists.CREATE`): required `location_id`, `line_items[]` (flat mode: `salesorder_id`, `so_line_item_id`, `quantity_to_be_picked`); optional `picklist_number` + `ignore_auto_number_generation=true` (correlation `vz-<32hex>`), `notes`, `date`. Reply node `picklist` (`picklist_id`, `picklist_number`, `status` `inprogress`, line `quantity_to_be_picked`, `so_quantity_ordered`, `available_stock_for_picking`) | ZI/picklists (verbatim) | yes | PARTIAL: whether `quantity_to_be_picked` < open qty is allowed is not stated (the example picks 5 of 10) → Z-L27 |
| Re-find before retry | `GET /picklists?picklist_number=<vz-…>` (documented filter) | ZI/picklists (verbatim) | no | VERIFIED (filter exists); exact-match semantics Z-L27 |
| Backorder of the rest | Zoho keeps the unpicked quantity open on the SO line (`quantity − quantity_packed`); no separate backorder document in the pages read | ZI/salesorders | no | PARTIAL: Z-L27 checks the SO line after a partial picklist |
| "Order status updated" | SO has no writable dispatch status (`status/confirmed`, `status/void`, `status/fulfilled` only; `fulfilled` means shipped to the customer). Note = picklist `notes` at create, or `POST /picklists/{id}/comments` | ZI/salesorders, ZI/picklists | yes (with the picklist) | PARTIAL; SO comments endpoint not read |
| Verify | `GET /picklists/{id}` (`status`, line `quantity_to_be_picked`) + `GET /salesorders/{id}` (line `quantity_packed` unchanged until packing) compared in SQL | ZI/picklists (summary), ZI/salesorders | no | PARTIAL: Get example read only as summary |

- **Default D-Z17:** Zoho dispatch = read + options + **one write: create one picklist** (flat mode, one location) for the `ship_now` quantities, correlation in `picklist_number`, at most once with the re-find above. No reserve step (no documented API), no package/shipment (that is WF-07 §14.4), never `status/fulfilled`.
- **Default D-Z18:** an SO whose lines span more than one `location_id` is `blocked` `multi_location` ("prepare it in Zoho"), as WF-08 Q6 blocks multi-step routes.
- **Default D-Z19:** a workspace with the Picklists feature off (Z-L27 shows the error) gets `blocked` `picklists_off`; `wait` still works.
- **Gates:** Z-L12, Z-L17, Z-L24 (find SO by number: list cost or an undocumented `salesorder_number` filter), Z-L25 (available vs actual available stock), Z-L26 (PO expected date per item), Z-L27 (partial picklist allowed, re-find exact, SO line after picklist, feature-off error, Set Status values).
- **Pair shape:** single-system Zoho pair as ZW3 (contracts §12.8, target = source). WF-08 plans a nullable target for `wf08_dispatch` instead (its Q2); the parent picks one shape before both merge (§14.5 D-Z20).
- **Migration** `20261202020000_zoho_wf08` (after WF-08's `20261201230000_wf08_dispatch` and ERPNext's `20261202000000`), only for `ext_records.kind` += `picklist` and the new blocked reasons if WF-08's lists are CHECKs.

### 14.5 Open questions (recommended default first)

| # | Question | Default | Alternative |
|---|---|---|---|
| D-Z11 | WF-04 stock source | `GET /itemdetails` batched over changed item ids | `GET /items/{id}` one by one |
| D-Z12 | WF-06 with Zoho | Verzo proposals from Zoho rules + stock, Flow approval, one draft PO | Drive Zoho replenishment tasks (`tasks/generate`; plan gating unknown) |
| D-Z13 | WF-01 role | Zoho as target first, Flow approves | Zoho native `submit/approve` as the approval step (Professional+) |
| D-Z14 | Zoho as WF-01 source | After the target works and Z-L6/Z-L7 pass | Build now from draft-PO rows |
| D-Z15 | WF-07 write steps | Read steps + handoff first, then one write step per sub-wave | All three writes in one wave |
| D-Z16 | Duplicate check for Zoho writes | Correlation id in `purchaseorder_number` / `reference_number`, list scan within budget until a filter is proven | Write only after Z-L14 |
| D-Z17 | WF-08 dispatch write in Zoho | One picklist for the ship-now quantities (correlation in `picklist_number`); no reserve, no package | Create a package directly (`POST /packages`), skipping picklists |
| D-Z18 | SO lines in several locations | `blocked` `multi_location` | One picklist per location (several writes per approval) |
| D-Z19 | Picklists feature off | `blocked` `picklists_off`; `wait` still answers | Fall back to a package |
| D-Z20 | Single-system pair shape (ZW3 vs WF-08 Q2) | target = source (ZW3 shipped it; no sqlx type changes in WF-01/03/05) | nullable target for all single-system workflows (WF-08's plan); ZW3's CHECK becomes `target IS NULL OR …` |

### 14.6 Waves (after ZW4; one child at a time; each waits for parent approval)

| Wave | Scope | Depends on | Migration |
|---|---|---|---|
| ZW5 | WF-04 Zoho stock — **built** (contracts §12.10) | WF-04 merged | none |
| ZW6 | WF-06 Zoho proposals + draft PO write | ZW5, WF-06 merged | none (built) |
| ZW7 | WF-01 Zoho target (`SinkClient::Zoho`) — **built** (contracts §12.11) | ZW1 | none (providers checked in Rust) |
| ZW8 | WF-07 Zoho read steps, then write steps one per sub-wave | ZW4, WF-07 merged | `20261202010000_zoho_wf07` if needed |
| ZW9 | WF-08 Zoho dispatch: read + options, then the picklist write | ZW5, WF-08 merged, D-Z20 decided | `20261202020000_zoho_wf08` if needed |

New live gates Z-L17..Z-L27 go into `facts/zoho-inventory.md` when their wave starts.
