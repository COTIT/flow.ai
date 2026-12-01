# ERPNext (Frappe) as the fourth ERP provider (plan rev 0, E0)

Status: **DRAFT — waiting for parent approval.** Phase E0 is docs only. The user asked on 2026-11-30 to start ERPNext at once, in parallel, from public docs and source, without waiting for a sandbox. Siblings build WF-04 (`…130000`), Zoho ZW1 (merged, `…140000`), WF-06 (`…150000`), WF-07 (`…160000`), Zoho ZW3/ZW4 (`…170000/180000`). No wave below edits their files before they merge.

**Inputs**
- Facts: [facts/erpnext.md](facts/erpnext.md) (E0 pack, pinned **ERPNext / Frappe v16.61.0**, gates **E-L1..E-L16**). Options: [ERP-OPTIONS.md](ERP-OPTIONS.md) (ERPNext row).
- Existing layer: [PLAN-WF02-07.md](PLAN-WF02-07.md) §1–§2 (X1..X7), [contracts.md](contracts.md), [PLAN-ZOHO.md](PLAN-ZOHO.md) (closest template: single-ERP pairs D-Z1, neutral matcher D-Z3, explicit `keys_of` / `probe::run` arms).
- Code read: `integrations/{capability.rs, probe.rs, providers/mod.rs, connections/dto.rs}`, migration `20261130140000_zoho_provider`, `integration_poll_cursors` (cursor_id `bigint`), `ext_records` kinds.

**Rules this plan obeys** (CLAUDE.md, PLAN-WF02-07 header)
- Money is exact. ERPNext stores `decimal(21,9)` but **sends every Currency/Float as a JSON number that went through a Python `float`** (facts §7). Verzo parses each number token's text exactly (`serde_json` `arbitrary_precision` → `rust_decimal`), binds it as `numeric`, and rounds to the field's precision **in SQL** (currency precision read by the probe, facts §7). Never `f64`. All sums, extensions, variances, cents conversion in SQL.
- Ids are text: document `name` (`PUR-ORD-2026-00001`) and child-row `name` (hash) are stored exactly as sent.
- Every table/query filters by `workspace_id`; composite FKs; every new route gets a cross-workspace refusal test.
- Business rules only in `apps/api`; Office collects settings and displays.
- Strict TDD, doc-copied fake, live claims only after the gate's `#[ignore]` test is green. Pre-release: no feature flags.

---

## 1. What runs with ERPNext, and how

| Workflow | With ERPNext | How | Gates before a production claim |
|---|---|---|---|
| **WF-02** PO / receipt / bill matching | **Yes, single-ERP triad** | `GET /api/resource/Purchase Order/<name>` gives lines with `qty`, `received_qty`, `returned_qty`, `billed_amt`, `conversion_factor`. Receipts: list `Purchase Receipt` filtered by child `purchase_order` (E-L5) then GET each; bills: same for `Purchase Invoice`. Lines link by `purchase_order_item` (receipt) and `po_detail` / `pr_detail` (invoice). **Accepted** received qty = SQL sum of submitted receipt lines' `qty × conversion_factor ÷ PO line conversion_factor` (PO `received_qty` includes rejected qty, facts §11.2); billed qty = SQL sum of submitted invoice lines' `qty` the same way (the PO line has only `billed_amt`). Docstatus 2 never counted; drafts labelled (as D-Z7) | E-L2, E-L4, E-L5 |
| **WF-05** reports | **Yes, single-ERP** `shipped_not_invoiced` (Zoho ZW4 template key) | SO lines `delivered_qty` vs invoiced qty (SQL sum of submitted Sales Invoice lines by `so_detail`); amounts `open_qty × rate` rounded in SQL | E-L13 |
| **WF-04** stock | **Yes, after WF-04 merges** | `Bin` list (`item_code`, `warehouse`, `actual_qty`, `stock_uom`, `modified`) for mapped warehouses; on-hand = `actual_qty` (D-41 equivalent); movements from `Stock Ledger Entry` (`is_cancelled = 0`) | E-L11 |
| **WF-06** reorder | **Yes, read + propose; write gated** | Read `Item.reorder_levels` + Bin `projected_qty`; proposal qty computed **in SQL** with ERPNext's documented rule (facts §11.6). Skip the whole connection when Stock Settings `auto_indent = 1` (ERPNext already raises Material Requests daily, as D-62 skips Odoo auto orderpoints). Write after approval = **insert + submit one Material Request** (`material_request_type = Purchase`) carrying the correlation field | E-L6, E-L7, E-L12 |
| **WF-07** steps | **Read steps yes, invoice step gated** | `check stock` = Bin; `wait_fulfillment` = SO `per_delivered = 100` or all submitted Delivery Notes by `against_sales_order`; `invoice_after_fulfillment` = `make_sales_invoice(source_name=SO)` → insert (with correlation field) → submit | E-L13, E-L14, E-L6, E-L7 |
| **WF-01 source** (requests to approve) | **Yes** | Source record = **draft Purchase Order** (`docstatus = 0`), the RFQ analogue. `list_changed` = `modified >= cursor_ts` ordered `modified asc, name asc`. `read_controls`: ERPNext has no per-company double-validation flag; controls report "Verzo approval only" unless a PO Workflow is active (D-E6) | E-L4, E-L7 |
| **WF-01 target** (create PO) | **Yes, after E-L6 + E-L7** | `find_by_external_id` = list `Purchase Order` filtered `verzo_correlation_id = <vz-…>` (customer-created unique Custom Field, facts §6). `create` = `POST /api/resource/Purchase Order` (draft, field set) then submit via `POST …/<name>` `run_method=submit` (D-E7). A timeout after the POST → `awaiting_reconciliation`, reconcile finds by the field, never re-POSTs without the `allow_retry` grant (rule W1) | E-L6, E-L7 |
| **WF-03** recovery | **Yes, no new code** | ERPNext errors map to `ErrorClass` (§3); incidents per connection | — |
| Approval **inside** ERPNext | Read-only use | Without a Workflow, "approved" = `docstatus 1`. With an active PO Workflow, Verzo never forces a state (D-E6) | E-L7 |
| Webhooks | **No (poll first)** | HMAC-signed but no timestamp or delivery id (facts §9); later use only as a "re-read now" hint | E-L8 |

---

## 2. Provider module `apps/api/src/integrations/providers/erpnext/`

| File | Holds |
|---|---|
| `mod.rs` | `Client { outbound, base_url, api_key, secret: KeySource, site: SiteInfo }`. `get_doc(doctype, name)`, `list(doctype, filters, fields, order_by, page)`, `insert(doctype, body)`, `run_method(doctype, name, method)`, `call(method, args)`. Uses **v1** paths (D-E3). Every request: `Authorization: token <api_key>:<api_secret>`, `Accept: application/json` (so errors come back as JSON, facts §4); DocType and name are percent-encoded path segments; secret never in a URL or log |
| `pages.rs` | Offset paging: `limit_start` + `limit_page_length` = page size (default 100, cap from E-L15), stop when a page is shorter than the size; per-run row ceiling → `Partial`. Never sends `limit_page_length=0` (returns everything, facts §3) |
| `errors.rs` | Error map (§3), reading `exc_type` and the first `_server_messages` entry |
| `num.rs` | `dec(&Value) -> Option<Decimal>`: number token or decimal string, exact text; `null` → `None`. `name(&Value)`: non-empty string ≤ 140 chars, else `unreadable` |
| `time.rs` | `modified` text `YYYY-MM-DD HH:MM:SS[.ffffff]` kept as text; conversion to `timestamptz` happens in SQL with `AT TIME ZONE <site time_zone>` (facts §5; E-L4) |
| `probe.rs` | Capability checks (§5) |
| `source.rs` | `PurchaseRequestSource` for WF-01 (EW5) |
| `sink.rs` | `PurchaseOrderSink` for WF-01 (EW6) |
| `fake.rs` (`#[cfg(test)]`) | Doc-copied fake server (§6) |

Dispatch (small, appended):
- `providers/mod.rs`: `SourceClient::ErpNext`, `SinkClient::ErpNext` (EW5/EW6); `SinkClient::for_connection` gets an `"erpnext"` arm before its `!= "netsuite"` refusal.
- `capability::keys_of`: explicit `"erpnext" => ERPNEXT_CAPABILITIES` (the `_` arm would hand it NetSuite's keys).
- `probe::run`: `("erpnext", Mode::Fake(f))` and `("erpnext", Mode::Live)` arms, like Zoho.
- `connections/dto.rs`: `PROVIDERS` += `"erpnext"`; `secret_name("erpnext") = "api_secret"`; `check_config` arm.

---

## 3. Error map (`providers/erpnext/errors.rs`)

| ERPNext answer (facts §4) | `ErrorClass` | Detail (secret-free) |
|---|---|---|
| No answer (DNS, connect, timeout, address guard) | `Transient` (read) / `Ambiguous` (write after send) | "ERPNext could not be reached. It will be tried again." |
| 401, or `exc_type` `AuthenticationError` / `SessionExpired` | `Auth` | "ERPNext refused the API key and secret. Generate new keys for the API user." |
| 400 `InvalidAuthorization*` / `CSRFTokenError` | `Auth` | same |
| 403 `PermissionError` | `Permission` | "The ERPNext API user lacks a role for this." + DocType |
| 404 `DoesNotExistError` | `NotFound` | "ERPNext has no such record." |
| 409 `DuplicateEntryError` / `NameError` | `Conflict` | ERPNext message |
| 417 `TimestampMismatchError` | `Conflict` | "The ERPNext document changed meanwhile." |
| 417 other `ValidationError` subclasses (`MandatoryError`, `LinkValidationError`, `DocstatusTransitionError`, …) | `Validation` | first `_server_messages` text (≤ 200 chars, HTML stripped) + `exc_type` |
| 429 (any body, `Retry-After` honoured as the job's next wait) | `Transient` | "ERPNext asked Verzo to slow down. It will be tried again." |
| 500, 502, 503, 504, 508 | `Transient` (read) / `Ambiguous` (write) | "ERPNext had a server error. It will be tried again." |
| 2xx not the documented shape, or HTML where JSON was expected | `Unknown` | "ERPNext sent a reply that could not be read (<what>)." |

`ProviderError.code` = `exc_type`; `http_status` = status. The unique-field duplicate class is unknown (facts §4, E-L6): until then any 417/409 on a create whose message names the correlation field is treated as `Conflict` and reconciled by lookup.

---

## 4. Connection config and secret

**Config** (`check_config`; unknown keys → 422):
```json
{ "base_url": "https://erp.example.com",           // https only, no path/query/userinfo
  "api_key": "<API user's key, 1..64 chars>",        // identifier, not secret (like NetSuite client_id)
  "company": "<ERPNext Company name, 1..140>",       // every read/write filters by it
  "page_size": 1..500 (default 100) }
```
- **Secret** (sealed, `integration_secrets`): one secret named **`api_secret`** (D-E2). Shown masked.
- Site facts are not typed by the user: the probe reads System Settings `time_zone`, `currency_precision`, `float_precision` and the Company's `default_currency` and stores them in the probe detail (E-L1 decides which role may read them; if refused the probe key fails with a sentence naming the missing role).
- Self-hosted sites on private addresses are refused by `Outbound` as today; the local sandbox uses the existing trusted-hosts list, as the Odoo CE sandbox did.

---

## 5. Capability keys and probe

| Key | Constant | Probe call (`limit_page_length=1`, `fields=["name"]`) | Wave |
|---|---|---|---|
| `site.read` | `SITE_READ` (new) | `GET /api/method/frappe.auth.get_logged_user` + System Settings + Company | EW1 |
| `purchase_match.read` | `PURCHASE_MATCH_READ` (exists) | list Purchase Order, Purchase Receipt, Purchase Invoice | EW1 |
| `sales_order.list` | Zoho's key (ZW4) | list Sales Order, Sales Invoice | EW3 |
| WF-04 stock key | WF-04's key | list Bin, Warehouse | EW4 |
| `purchase_request.list` / `.read`, `source_controls.read` | exist | list draft Purchase Order | EW5 |
| `purchase_order.find_by_external_id` / `.create` / `.read` | exist | list Purchase Order with `fields=["verzo_correlation_id"]` (fails cleanly when the custom field is missing) | EW6 |
| WF-06 / WF-07 keys | siblings' keys | Item, Stock Settings / Delivery Note | EW7 / EW8 |

`ERPNEXT_CAPABILITIES` grows per wave (appended). A probe never writes.

---

## 6. Doc-copied fake server (`providers/erpnext/fake.rs`, test-only)

127.0.0.1 axum server like `wf01_purchase/fake_netsuite.rs`, routes `/api/resource/<DocType>[/<name>]` and `/api/method/<path>`, bodies copied from the DocType fields in facts §11, an in-memory store, a request log, and `modified` bumped on every write. Adversarial cases, each a named test:

| Case | Expected Verzo behaviour |
|---|---|
| amounts `1234.5`, `0`, `0.1`, `99999999999.123456789`, `0.30000000000000004` | exact text in `numeric`; SQL rounds to currency precision |
| quantity `null` | `NULL`, never 0 |
| names with spaces, `/`, `%`, unicode (`PO/2026 #1`) | percent-encoded once; round-trips |
| child row `name` missing | `unreadable`, no row stored |
| page shorter than size / exactly size then empty | stops; no endless loop |
| HTML 403 page (no `Accept`) | `Unknown` "could not be read" — proves the client always sends `Accept` |
| 401 JSON `AuthenticationError` | `Auth`, connection `unauthorized` |
| 417 `MandatoryError` with `_server_messages` as a JSON string of JSON strings | `Validation`, message decoded |
| 417 `TimestampMismatchError` | `Conflict` |
| 429 with `Retry-After: 7` | `Transient`, next attempt ≥ 7 s |
| 500 then 200 | retried, success |
| draft (0), submitted (1), cancelled (2) receipts/invoices | only 1 counted; 0 labelled; 2 ignored |
| receipt with `rejected_qty` > 0 | accepted qty excludes rejected |
| PO line `conversion_factor` ≠ receipt line's | SQL converts to PO UOM |
| `modified` `2026-11-30 10:00:00` vs `…00.000001` | both parsed; order kept |
| create times out after server stored it | `awaiting_reconciliation`; lookup by correlation field finds it; no second POST |
| every request | `token key:secret` header, `Accept: application/json`, company filter on lists |

---

## 7. Migrations (one reversible migration per wave that needs one)

| Wave | Migration | Change |
|---|---|---|
| EW1 | `20261202000000_erpnext_provider` | `integration_connections.provider` CHECK → `('odoo','netsuite','zoho_inventory','office','erpnext')`; `integration_secrets.name` CHECK += `'api_secret'`. Down restores the Sayla Office lists (fails while ERPNext rows exist; deletes nothing) |
| EW3 | `20261130200000_erpnext_wf02_wf05` | only if Zoho ZW3/ZW4 have not already widened what ERPNext needs: `ext_records.kind` += `sales_invoice_line` (if absent). Pairs, `doc_ext_id`, triad owner come from ZW3 |
| EW6 | none | correlation field lives in the customer's ERPNext |
| EW7 / EW8 | `20261130210000_erpnext_wf06` / `…220000_erpnext_wf07` | only widen CHECKs WF-06/07 define with a provider list (e.g. `exchange_expectations.target_kind` += `Material Request` / `Sales Invoice`), if they have one |

Timestamps are re-stamped by the parent if a sibling lands later with a higher one.

---

## 8. Workflow details

### 8.1 WF-02 ERPNext triad (EW3, after Zoho ZW3 merges)
- **Scan** (existing `wf02_match_scan`): list POs `docstatus = 1`, `company = <config>`, `modified >= cursor_ts`, `status not in (Closed, Completed)` + a 24 h re-read of open POs (D-Z5 pattern) until E-L4 confirms receipts/invoices bump PO `modified` (facts §5a says they do).
- **Read**: PO (1 call) + receipts (1 list + 1 GET each) + invoices (1 list + 1 GET each). Records: `purchase_order` (`currency_ref`, `source_modified_at`), `purchase_order_line` (`qty`, `amount`, `item_ref`, `uom_ref`, raw keeps `conversion_factor`, `received_qty`, `billed_amt`), `receipt_line` (`parent_ext_id` = `purchase_order_item`, `doc_ext_id` = receipt name, `state` = docstatus), `bill_line` (`parent_ext_id` = `po_detail`, `doc_ext_id` = invoice name).
- **Matcher**: ZW3's neutral SQL `CASE provider` gains an `erpnext` arm computing accepted received qty and billed qty from receipt/bill lines with the UOM conversion in SQL. Never writes.

### 8.2 WF-05 `shipped_not_invoiced` (EW3)
- Submitted SOs (`per_delivered > 0`, `per_billed < 100`) + their submitted Sales Invoice lines by `so_detail`; `open_qty = delivered_qty − Σ invoiced qty`, amount `open_qty × rate` rounded in SQL, per currency, dates in the workspace time zone.

### 8.3 WF-04 stock (EW4, after WF-04 merges)
- Bin rows for mapped warehouses; `stock_location` mapping = ERPNext warehouse `name`. Group warehouses have no Bin (E-L11). Compare rules are WF-04's.

### 8.4 WF-01 (EW5 source, EW6 target)
- Source: draft PO → neutral `PurchaseRequest` (`state` from `docstatus` + `status`; `currency_decimals` from the probe; amounts exact). `Cursor.id` (`i64`) does not fit text names: ERPNext uses `cursor_ts` only with `>=` and idempotent re-processing (D-E4); the full scan treats `after_id` as a row offset over `order_by name asc` (D-E5, documented shortcut).
- Target: insert draft with `verzo_correlation_id`, `supplier`, `company`, `currency`, `schedule_date`, items (`item_code`, `qty`, `uom`, `rate`, `warehouse`) from mappings; then submit (D-E7). `TargetPo` read back by name.

### 8.5 WF-06 / WF-07 (EW7 / EW8, after siblings merge)
- WF-06 write = one Material Request insert + submit after approval, with the at-most-once attempt row and an X4 expectation; duplicates prevented by: auto_indent skip, one open proposal per item+warehouse, open MRs for the item (`per_ordered < 100`) shown and block the proposal (D-63 pattern), correlation field lookup before any retry.
- WF-07 invoice step = mapper call + insert + submit with correlation field; reconcile by the field.

---

## 9. Office connection-setup UI (EW2)

- `apps/office/app/(app)/settings/integrations/page.tsx`: provider select += "ERPNext". Fields: site URL, API key, API secret (password input, masked after save), Company, page size. Help text: create an API user with roles Purchase User, Stock User, Accounts User, Sales User; generate keys on that user; add the Custom Field `verzo_correlation_id` (Data, Unique, Read Only, No Copy) on Purchase Order / Material Request / Sales Invoice only if WF-01 target / WF-06 / WF-07 writes are wanted.
- Per-provider field lookup (as ZW2). All states via shared `Notice` / `EmptyState`; `exc_type` only inside "Details".
- Playwright: `packages/e2e/tests/office/integrations.spec.ts` ERPNext cases (fake API) + stack test `erpnext-connection.spec.ts` with `INTEGRATIONS_PROVIDERS=fake`: create, masked secret, probe per key, validation errors (http URL, missing company); desktop + 375 px; no console errors, no failed requests.

---

## 10. Tests by name

**EW1**: `erpnext_config_accepts_https_site_and_company`, `erpnext_config_refuses_http_path_userinfo_and_unknown_keys`, `erpnext_secret_sealed_as_api_secret_and_masked`, `erpnext_every_request_has_token_header_and_json_accept`, `erpnext_secret_never_in_url_or_log`, `erpnext_names_percent_encoded_once`, `erpnext_decimals_parse_exact_never_f64`, `erpnext_null_quantity_is_null_not_zero`, `erpnext_missing_child_name_is_unreadable`, `erpnext_pages_stop_on_short_page`, `erpnext_pages_respect_run_row_ceiling`, `erpnext_never_sends_page_length_zero`, `erpnext_401_is_auth`, `erpnext_403_is_permission`, `erpnext_404_is_not_found`, `erpnext_417_timestamp_mismatch_is_conflict`, `erpnext_417_mandatory_is_validation_with_message`, `erpnext_server_messages_json_string_decoded`, `erpnext_429_is_transient_with_retry_after`, `erpnext_5xx_is_transient`, `erpnext_html_reply_is_unknown`, `erpnext_modified_converted_in_sql_with_site_zone`, `erpnext_keys_of_returns_erpnext_keys_not_netsuite`, `erpnext_probe_reports_each_key`, `erpnext_probe_permission_marks_degraded`, `erpnext_connection_routes_refuse_other_workspace`. Live (`#[ignore]`): `live_el1_…`, `live_el2_…`, `live_el3_…`, `live_el9_…`, `live_el15_…`; `printed_output_never_holds_secrets` extended to ERPNext values.

**EW2**: Playwright cases above.

**EW3**: `wf02_erpnext_full_match_is_matched`, `wf02_erpnext_partial_receipt_awaits_receipt`, `wf02_erpnext_rejected_qty_not_counted_as_received`, `wf02_erpnext_uom_conversion_in_sql`, `wf02_erpnext_billed_qty_is_sql_sum_of_submitted_invoice_lines`, `wf02_erpnext_cancelled_docs_ignored_drafts_labelled`, `wf02_erpnext_currency_mismatch_opens_case`, `wf02_erpnext_po_gone_supersedes_cases`, `wf02_erpnext_reads_only`, `wf02_erpnext_other_workspace_refused`, `wf05_erpnext_shipped_not_invoiced_rows_and_totals_in_sql`, `wf05_erpnext_rounds_to_currency_precision_in_sql`, `wf05_erpnext_other_workspace_refused`; Odoo/Zoho WF-02 suites unchanged. Live: `live_el4_…`, `live_el5_…`, `live_el13_…`.

**EW4**: WF-04 suite names with `erpnext_` prefix; live `live_el11_…`.

**EW5**: `wf01_erpnext_source_lists_draft_pos_since_cursor`, `wf01_erpnext_source_reprocessing_same_modified_is_idempotent`, `wf01_erpnext_source_full_scan_offset_terminates`, `wf01_erpnext_source_controls_say_verzo_approval_only`, `wf01_erpnext_source_other_company_ignored`.

**EW6**: `wf01_erpnext_sink_finds_by_correlation_field`, `wf01_erpnext_sink_create_inserts_then_submits`, `wf01_erpnext_sink_timeout_after_insert_reconciles_without_second_post`, `wf01_erpnext_sink_submit_failure_leaves_draft_and_opens_incident`, `wf01_erpnext_sink_missing_custom_field_fails_probe`. Live `live_el6_…`, `live_el7_…`.

**EW7 / EW8**: sibling suites with `erpnext_` prefix + `wf06_erpnext_auto_indent_site_skipped`, `wf06_erpnext_reorder_qty_rule_in_sql`, `wf07_erpnext_invoice_step_uses_mapper_then_submit`. Live `live_el12_…`, `live_el14_…`.

---

## 11. Build waves (one child at a time; plan first, wait for approval, commit locally, never push)

| Wave | Scope | Depends on | Size / model |
|---|---|---|---|
| **E0** | facts pack + this plan (docs only) | — | this run |
| **EW0** | parent appends frozen ERPNext names to `contracts.md` (provider key `erpnext`, config keys, secret `api_secret`, `SITE_READ`, migration names, error details) | E0 approved | parent |
| **EW1** | migration `erpnext_provider`; `connections/dto.rs` arm; `providers/erpnext/{mod,pages,errors,num,time,probe,fake}.rs`; `keys_of` + `probe::run` arms; EW1 tests + live stubs | EW0 | medium; Opus 5.5 medium |
| **Live-E1** | parent starts the sandbox (§12), creates the API user + sample data, runs E-L1, E-L2, E-L3, E-L9, E-L15; copies results into the facts pack | EW1 merged | parent |
| **EW2** | Office connection UI + Playwright | EW1 (and Zoho ZW2 if it touches the same page) | small; Opus 5.5 medium |
| **EW3** | WF-02 triad + WF-05 template | Zoho ZW3 + ZW4 merged, EW1 | medium-large; Opus 5.5 high |
| **EW4** | WF-04 stock read | WF-04 merged, EW1 | small-medium; Opus 5.5 medium |
| **EW5** | WF-01 source | EW1, Live-E1 | medium; Opus 5.5 medium |
| **EW6** | WF-01 target (writes) | EW5, E-L6 + E-L7 passed | medium; Opus 5.5 high |
| **EW7** | WF-06 reorder | WF-06 merged, EW1 | medium; Opus 5.5 medium |
| **EW8** | WF-07 ERPNext steps | WF-07 merged, EW4, E-L14 | medium; Opus 5.5 high |
| **Live-E2** | E-L4..E-L7, E-L11..E-L14 with sample data | each wave's code | parent |

Heavy jobs via `~/.genesy/heavy.sh`, shared `CARGO_TARGET_DIR`; children run only their own tests + fmt/clippy/sqlx; the parent runs the full gate.

---

## 12. Local sandbox runbook (document only; nothing started in E0)

Pinned: `frappe_docker` commit `9d73378` whose `pwd.yml` pins `frappe/erpnext:v16.61.0`, `mariadb:11.8`, `redis:6.2-alpine` (facts §12). Evaluation only; no custom apps (custom *fields* via UI are fine).

1. Heavy-job slot: run through `~/.genesy/heavy.sh` (one heavy job across all sessions); check ≥ 20 GB free disk.
2. `git clone https://github.com/frappe/frappe_docker ~/.verzo/sandbox/frappe_docker && git -C ~/.verzo/sandbox/frappe_docker checkout 9d73378087d181d413e2543a52e687834249c6e6`
3. `docker compose -p verzo-erpnext -f ~/.verzo/sandbox/frappe_docker/pwd.yml up -d` — wait until the `create-site` container exits 0 (`docker compose -p verzo-erpnext logs -f create-site`). Site at `http://localhost:8080`, user `Administrator`, password `admin` (sandbox only; never reused).
4. Setup wizard: one Company, currency of choice, fiscal year; then in the UI: API user `verzo-bot@example.test` with roles Purchase User, Stock User, Accounts User, Sales User → "Generate Keys"; write `LIVE_ERPNEXT_URL`, `LIVE_ERPNEXT_API_KEY`, `LIVE_ERPNEXT_API_SECRET`, `LIVE_ERPNEXT_COMPANY` to `~/.verzo/live.env` (never committed, never printed).
5. Custom Field `verzo_correlation_id` (Data, Unique, Read Only, No Copy) on Purchase Order, Material Request, Sales Invoice (for E-L6).
6. Sample data per gate: supplier, 2 items (one with a purchase UOM ≠ stock UOM), PO → partial receipt with a rejected qty → invoice; SO → partial delivery → invoice; Item Reorder on one item; one Workflow on Purchase Order (E-L7 only, delete afterwards).
7. Verzo reaches `localhost:8080` only via the existing trusted-hosts list in the test env (as the Odoo CE sandbox).
8. Run gates: `~/.genesy/heavy.sh cargo test -p verzo-360-api --lib live_el -- --ignored --nocapture` (exact test filter per gate).
9. Tear down: `docker compose -p verzo-erpnext -f ~/.verzo/sandbox/frappe_docker/pwd.yml down -v`, then prune dangling images/volumes (Docker kept lean). Never touch `genesy-dev-pg` (54320).

---

## 13. Open questions (recommended default first)

| # | Question | Default | Alternative |
|---|---|---|---|
| D-E1 | Supported versions | v16 only (pinned v16.61.0) | add v15 after E-L16 |
| D-E2 | Secret shape | `api_key` in config, sealed secret `api_secret` (new CHECK name) | one sealed JSON `{api_key, api_secret}` under existing name `api_key` (no CHECK change, but Odoo's name with a different shape) |
| D-E3 | API version | v1 `/api/resource` (documented, oldest, accepted by v16) | v2 `/api/v2/document` (has `has_next_page`; v1 paging params deprecated for v17) |
| D-E4 | Poll cursor with text ids | `cursor_ts` only, `modified >= ts`, idempotent re-processing; `cursor_id` stays 0 | migration adding `cursor_name text` |
| D-E5 | WF-01 full scan `after_id: i64` | ERPNext treats it as a row offset (`order_by name asc`); misses caught next sweep | change the trait to a text position (touches WF-01 Odoo code) |
| D-E6 | ERPNext's own PO Workflow | Source: only drafts whose workflow state is the first state; target: if a PO Workflow is active, Verzo creates the draft and **does not submit**, the run ends `handed_off` "approve in ERPNext" | Verzo calls `apply_workflow` (needs a role per transition; self-approval rules) |
| D-E7 | Submit call | `POST /api/resource/Purchase Order/<name>` with `run_method=submit` (uses the loaded doc, no full-doc round trip) | `frappe.client.submit` with the full doc (stale-`modified` risk) |
| D-E8 | Correlation field | customer creates `verzo_correlation_id` by hand (documented in the UI help); probe checks it | Verzo inserts the Custom Field itself (needs System Manager on the API user) |
| D-E9 | Change detection before E-L4 | 24 h re-read of open POs plus `modified` cursor | `modified` only |
| D-E10 | Webhooks | not used; poll | signed webhook as "re-read now" hint after E-L8 |

---

## 14. Out of scope

- OAuth2 (authorization-code) connections; API-key only (E-L10 later).
- Webhooks, Server Scripts, custom apps on the customer site.
- Payments, Journal Entries, Payment Entries, returns/debit notes writes, Stock Entry writes, stock reconciliation.
- Multi-company in one connection (one `company` per connection; a second company = second connection).
- Subcontracting, manufacturing (Work Order, BOM), batch/serial numbers, Item variants beyond reading `item_code`.
- Cross-ERP joins ERPNext ↔ Zoho.
- Frappe Cloud-specific limits until E-L9.
- Any "integrated with ERPNext" claim before that workflow's gates pass.
