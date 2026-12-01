# ERPNext (Frappe) facts pack (E0)

Retrieved 2026-11-30. Facts only. Every fact cites the official source code at a pinned tag (file + line) or an official page. Anything the sources do not state is **UNVERIFIED** and becomes a live gate **E-L1..E-L16** (end of file). No ERPNext site was used: everything below is what the code says, not observed behaviour.

## Version pin

| Item | Value | Source |
|---|---|---|
| ERPNext | **v16.61.0**, released 2026-11-25, `prerelease: false`; it is the repo's "latest" release | https://github.com/frappe/erpnext/releases/tag/v16.61.0 (GitHub API `releases/latest` → `v16.61.0`) |
| Frappe Framework | **v16.61.0**, released 2026-11-24 | https://github.com/frappe/frappe/releases/tag/v16.61.0 |
| Latest major | 16. No `v17*` tag exists on either repo (`git ls-remote --tags`, 2026-11-30). Branches `version-14`, `version-15`, `version-16` (+ `-hotfix`) exist | `git ls-remote` on both repos |
| Docker image | `frappe/erpnext:v16.61.0`, with `mariadb:11.8` and `redis:6.2-alpine` | `frappe_docker` `pwd.yml` lines 3, 88, 185 and `example.env:3` (`ERPNEXT_VERSION=v16.61.0`), commit `9d73378` (2026-11-27) |

**Citation form.** `F/<path>:<line>` = `https://github.com/frappe/frappe/blob/v16.61.0/<path>#L<line>`; `E/<path>:<line>` = `https://github.com/frappe/erpnext/blob/v16.61.0/<path>#L<line>`; `D/<path>` = `https://github.com/frappe/frappe_docker/blob/9d73378087d181d413e2543a52e687834249c6e6/<path>`. Both repos were shallow-cloned at the tag into a session scratch folder and read there; DocType field facts come from each DocType's `.json` file (the schema ERPNext installs), with the line of the `"fieldname"` entry.

Official docs pages listed in [ERP-OPTIONS.md](../ERP-OPTIONS.md) (REST, webhooks, rate limiting) were **not re-read in E0**; where they and the code could differ, the code at the tag wins and the gate confirms.

**Verdicts:** VERIFIED (read in the cited source), PARTIAL (part verified, rest listed as UNVERIFIED), UNVERIFIED (no source found → gate).

---

## 1. REST routes — **VERIFIED**

Two API versions are mounted side by side: `/api/*` and `/api/v1/*` use the v1 rules, `/api/v2/*` the v2 rules (F/frappe/api/__init__.py:91-100). An unknown route raises `frappe.DoesNotExistError` (404) (F/frappe/api/__init__.py:58-61). A route's return value is put in the response under `"data"` (F/frappe/api/__init__.py:67-69).

### 1a. v1 (`/api/resource`, `/api/method`)

| Call | Rule | What it does | Source |
|---|---|---|---|
| List | `GET /api/resource/<DocType>` | `frappe.client.get_list(doctype, **form_dict)`. `fields`, `expand` JSON-decoded; `limit_page_length` defaults to `limit` or `limit_page_length` or **20**; `as_dict`, `debug` parsed as bool | F/frappe/api/v1.py:12-32, 147 |
| Get one | `GET /api/resource/<DocType>/<name>` | `frappe.get_doc` + `check_permission("read")` + field-level read masking; `expand_links=1` expands links and child-table links | F/frappe/api/v1.py:75-89, 149 |
| Insert | `POST /api/resource/<DocType>` | body JSON (or `data` form field) → `frappe.new_doc(doctype, **data).insert()`; `doctype` key in body ignored | F/frappe/api/v1.py:44-47, 133-142, 148 |
| Update | `PUT /api/resource/<DocType>/<name>` | `get_doc(..., for_update=True)`, `check_permission("write")`, drops `flags`, `doc.update(data)`, `doc.save()` | F/frappe/api/v1.py:50-65, 150 |
| Delete | `DELETE /api/resource/<DocType>/<name>` | `frappe.delete_doc(..., ignore_missing=False)`; HTTP **202**, `"data": "ok"` | F/frappe/api/v1.py:68-72, 151 |
| Doc method | `POST /api/resource/<DocType>/<name>` with `run_method=<method>` (also `GET … ?run_method=`) | method must be whitelisted on the controller; `GET` needs read, `POST` needs write permission | F/frappe/api/v1.py:116-130, 152 |
| RPC | `/api/method/<dotted.path>` | any `@frappe.whitelist()` function | F/frappe/api/v1.py:35-41, 146 |

### 1b. v2 (`/api/v2/document`, `/api/v2/method`)

| Call | Rule | Notes | Source |
|---|---|---|---|
| List | `GET /api/v2/document/<DocType>` | params `fields`, `filters` (JSON), `order_by`, `start` (default 0), `limit` (default 20), `group_by`; fetches `limit + 1` rows and sets top-level `"has_next_page"` | F/frappe/api/v2.py:80-162, 317 |
| Count | `GET /api/v2/doctype/<DocType>/count` | `frappe.desk.reportview.get_count` | F/frappe/api/v2.py:165-170, 330 |
| Get / insert / update / delete | `GET`/`POST`/`PATCH or PUT`/`DELETE` on `/api/v2/document/<DocType>[/<name>]` | update = `doc.update(form_dict)` + `save()` | F/frappe/api/v2.py:196-216, 317-322 |
| Doc method | `GET`/`POST /api/v2/document/<DocType>/<name>/method/<method>` | "Use cases: Submitting/cancelling document"; permission per HTTP method; appends the doc to `"docs"` | F/frappe/api/v2.py:224-242, 323-327 |
| RPC | `/api/v2/method/<method>` and `/api/v2/method/<DocType>/<method>` | | F/frappe/api/v2.py:309-315 |

### 1c. `frappe.client` methods used by Verzo (`/api/method/frappe.client.<fn>`)

| Function | HTTP | Signature / behaviour | Source |
|---|---|---|---|
| `get_list` | any | `doctype, fields, filters, group_by, order_by, limit_start, limit_page_length=20, parent, debug, as_dict=True, or_filters, expand` | F/frappe/client.py:27-76 |
| `insert` | any | `doc` (JSON) → insert, returns the doc | F/frappe/client.py:221-229 |
| `insert_many` | POST, PUT | max **200** docs per request, returns names | F/frappe/client.py:231-243 |
| `save` | POST, PUT | `frappe.get_doc(doc).save()` | F/frappe/client.py:246-256 |
| `submit` | POST, PUT | `frappe.get_doc(doc).submit()` — needs the full doc | F/frappe/client.py:271-282 |
| `cancel` | POST, PUT | `doctype, name` → `cancel()` | F/frappe/client.py:285-294 |
| `frappe.auth.get_logged_user` | any | returns the session user | F/frappe/auth.py:458-460 |

`Document.submit()`, `cancel()` and `discard()` are whitelisted controller methods, so `run_method=submit` (v1) and `/method/submit` (v2) both work on any submittable DocType (F/frappe/model/document.py:1621-1640 (`submit` 1622, `cancel` 1627, `discard` 1632)).

---

## 2. Authentication — **VERIFIED** (code), live use **UNVERIFIED (E-L1)**

| Scheme | Header | Rule | Source |
|---|---|---|---|
| API token | `Authorization: token <api_key>:<api_secret>` | key looked up on `User` with `enabled = 1`; secret compared to the decrypted `api_secret`; mismatch → `AuthenticationError` (401) | F/frappe/auth.py:707-759 |
| Basic | `Authorization: Basic base64(<api_key>:<api_secret>)` | same check; bad base64 → `InvalidAuthorizationToken` | F/frappe/auth.py:718-728 |
| OAuth2 bearer | `Authorization: Bearer <access_token>` | token looked up in `OAuth Bearer Token`, scopes verified by oauthlib | F/frappe/auth.py:667-704 |
| Other doctypes | header `Frappe-Authorization-Source: <DocType>` lets a non-User doctype hold keys | F/frappe/auth.py:717, 733-740 |

- A two-part `Authorization` header that authenticates nobody ends the request with `AuthenticationError` (F/frappe/auth.py:654-657).
- The user's IP allow-list (`restrict_ip`) **is enforced for API-key and bearer requests** too (F/frappe/auth.py:659-664). A customer who restricts the API user's IPs must allow Verzo's egress IPs.
- The API user's roles decide every permission (`check_permission` in §1a); there are no token scopes for API keys.
- **OAuth2 server:** endpoints `frappe.integrations.oauth2.authorize` (GET/POST), `get_token` (POST), `revoke_token` (POST), `introspect_token` (POST), `openid_profile` (F/frappe/integrations/oauth2.py:93-94, 167-168, 188-189, 207-208, 251-252). Grant types accepted: **`authorization_code` and `refresh_token` only** (F/frappe/oauth.py:181-184). No client-credentials grant.

---

## 3. Listing: fields, filters, order, paging — **VERIFIED**, gaps E-L5, E-L15

| Aspect | Fact | Source |
|---|---|---|
| Engine | `frappe.get_list` → `frappe.model.qb_query.DatabaseQuery(doctype).execute(...)` | F/frappe/__init__.py:1362-1382 |
| Paging (v1) | `limit_start` + `limit_page_length` (default 20). Both are **deprecated "v17"** in favour of `offset`/`limit` but still mapped in v16 | F/frappe/model/qb_query.py:155-181 |
| **No ceiling; 0 = all** | `limit_page_length` is applied only when truthy (`if limit_page_length:`), so `0` returns every row. No maximum is enforced in the code read | F/frappe/model/qb_query.py:162-167 |
| Paging (v2) | `start` + `limit`, `has_next_page` flag | F/frappe/api/v2.py:123-162 |
| Filter operators | `=`, `!=`, `<`, `>`, `<=`, `=<`, `>=`, `=>`, `in`, `not in`, `like`, `ilike`, `not like`, `regex`, `between`, `is`, `timespan` (+ `descendants of`, `ancestors of` for tree DocTypes) | F/frappe/database/operator_map.py (`OPERATOR_MAP`); F/frappe/model/db_query.py:860-876 |
| Filter forms | dict `{"field": value}` / `{"field": ["op", value]}`; list `[[field, op, value]]` or `[[DocType, field, op, value]]`; `or_filters` same forms (handler docstring example `[["Task","name","like","%005"]]`) | F/frappe/api/__init__.py:35-39; F/frappe/client.py:27-40 |
| Child-table filters and fields | a filter naming a child DocType resolves against that child table (join); dot notation `child_table_field.field` and `` `tabChild`.field `` are accepted in `fields` | F/frappe/database/query.py:179-183, 675, 887-990; tests `test_child_table_join`, `test_child_field_syntax` |
| Child DocTypes listed directly | `get_list` takes `parent=<Parent DocType>` for child DocTypes | F/frappe/client.py:35, 52 — **live behaviour UNVERIFIED (E-L5)** |
| `insert_many` | ≤ 200 docs | F/frappe/client.py:239-240 |

---

## 4. Response and error shapes — **VERIFIED** (code), bodies **E-L3**

| Case | Shape | Source |
|---|---|---|
| Success (v1/v2) | `{"data": …}`; v2 list adds `"has_next_page"`; v2 doc method adds `"docs": [...]` | F/frappe/api/__init__.py:67-69; F/frappe/api/v2.py:161, 241 |
| Error body, v1 | JSON with `"exc_type": "<ExceptionClassName>"`; `"exception"` (last traceback line) **only** when tracebacks are allowed (dev server, or System Settings `allow_error_traceback` for system users); user messages in `"_server_messages"` = a JSON **string** holding a list of JSON strings | F/frappe/utils/response.py:39-53, 178-205 |
| Error body, v2 | `"errors": [{"type": "<ExceptionClassName>", …message fields…}]`; messages under `"messages"` | F/frappe/utils/response.py:54-60, 212-216 |
| JSON vs HTML | JSON when the path starts with `/api/` and `Accept` does not start with `text` (or the request is AJAX / accepts JSON). Otherwise 401/403/404/500 render **HTML** error pages | F/frappe/app.py:361-422 |
| 429 | `frappe.rate_limiter.respond()` → **plain text** body `Too Many Requests` when the site limiter rejected (only reached for non-JSON requests; an `/api/` JSON request takes the `report_error` branch first) | F/frappe/app.py:380-383, 416-417; F/frappe/rate_limiter.py:99-101 |
| Deadlock / lock timeout | 500 becomes **508** (non-JSON branch only) | F/frappe/app.py:388-393 |

**HTTP status per exception** (F/frappe/exceptions.py):

| Exception | Status | Line |
|---|---|---|
| `ValidationError` and subclasses (`MandatoryError`, `LinkValidationError`, `TimestampMismatchError`, `DocstatusTransitionError`, `UpdateAfterSubmitError`, `InvalidStatusError`, `UniqueValidationError`, `CancelledLinkError`, `DataError`, …) | **417** | 24-25, 112-200 |
| `AuthenticationError`, `SessionExpired` | 401 | 32-38 |
| `PermissionError` | 403 | 41-42 |
| `DoesNotExistError` | 404 | 45-46 |
| `NameError`, `DuplicateEntryError` (name clash on insert) | 409 | 57-58, 108 |
| `CSRFTokenError`, `InvalidAuthorizationHeader/Prefix/Token` | 400 | 82-83, 286-294 |
| `TooManyRequestsError`, `RateLimitExceededError` | 429 | 87-88, 140-141 |
| `ServiceUnavailableError`, `SessionStopped`, `InReadOnlyMode`, `QueueOverloaded` | 503 | 65-66, 91-92, 264-274 |
| `LinkExpired` | 410 | 314-315 |
| anything without `http_status_code` | 500 | F/frappe/app.py:363 |

- Duplicate `name` on insert → `DuplicateEntryError` (409) unless `ignore_if_duplicate`; a **unique-constraint** violation on another field → `show_unique_validation_message` (F/frappe/model/document.py:2832-2842), observed live as **417 `UniqueValidationError`** (E-L6).

---

## 5. Documents: docstatus, `modified`, optimistic locking — **VERIFIED**

| Fact | Source |
|---|---|
| `docstatus`: `0` Draft, `1` Submitted, `2` Cancelled | F/frappe/model/docstatus.py:30-32 |
| Allowed transitions: Save 0→0, Submit 0→1, Update-after-submit 1→1, Cancel 1→2. 1→0 and 0→2 raise `DocstatusTransitionError`; editing a cancelled doc raises `ValidationError("Cannot edit cancelled document")` | F/frappe/model/document.py:1388-1427 |
| Each transition checks the user's `submit` / `cancel` permission | F/frappe/model/document.py:1401-1418 |
| `submit()` = set `docstatus = 1` then `save()`; `cancel()` = `docstatus = 2` then `save()`. So `PUT` with `"docstatus": 1` also submits (same `save` path) | F/frappe/model/document.py:1602-1630 |
| **Optimistic lock:** on save, if the DB row's `modified` differs from the `modified` the client loaded, `TimestampMismatchError` (417) "has been modified after you have opened it" | F/frappe/model/document.py:1355-1386, 1036-1039 |
| `modified` is set to `now()` on every save | F/frappe/model/document.py:1036-1039 |
| **Datetime wire format:** responses are serialised by orjson with `OPT_PASSTHROUGH_DATETIME`, so datetimes go through `json_handler` → `str(obj)` = `YYYY-MM-DD HH:MM:SS[.ffffff]`, **no `T`, no offset** | F/frappe/utils/data.py:94; F/frappe/utils/response.py:146-156, 222-226 |
| Time zone of stored datetimes: the site's System Settings `time_zone` (`get_system_timezone`) | F/frappe/core/doctype/system_settings/system_settings.json:165; F/frappe/utils/data.py:389 — **that `modified` is naive in that zone: UNVERIFIED (E-L4)** |
| Amendment: a cancelled doc can be amended; the new doc carries `amended_from` and a suffixed name | F/frappe/model/naming.py:177-180; `amended_from` fields in E DocTypes below |

### 5a. Change detection on purchase documents — **PARTIAL**

- Submitting a Purchase Receipt runs `update_prevdoc_status()` → `update_qty(update_modified=True)` (E/erpnext/controllers/status_updater.py:211-213, 593-622). Child rows are updated with `modified = now()` (E/…/status_updater.py:676-683, 776-783) and the parent PO gets `db_set(update_data, update_modified=True)` (E/…/status_updater.py:746-774). So **a receipt or invoice against a PO bumps the PO's `modified`** per the code. Live confirmation: **E-L4**.
- Purchase Invoice runs the same on submit (E/erpnext/accounts/doctype/purchase_invoice/purchase_invoice.py:947-948) and on cancel (…:2058-2059).

---

## 6. Naming and idempotency — **VERIFIED**, gate E-L6

| Fact | Source |
|---|---|
| Purchase Order, Material Request use `autoname: "naming_series:"` (series `PUR-ORD-.YYYY.-`, `MAT-MR-.YYYY.-`) | E/erpnext/buying/doctype/purchase_order/purchase_order.json:177; E/erpnext/stock/doctype/material_request/material_request.json:60 |
| On insert, a **client-sent `name` is discarded** unless the DocType's `autoname` is `prompt` or `UUID` (or during data import) | F/frappe/model/naming.py:155-159 |
| Child rows use `autoname: "hash"` (random string ids) | `material_request_item.json`, `purchase_order_item.json`, etc. (dump header) |
| No `Idempotency-Key` handling exists in the v1/v2 handlers read | F/frappe/api/v1.py, F/frappe/api/v2.py (whole files) |
| Custom Field has `unique`, `no_copy`, `read_only`, `allow_on_submit`, `search_index` options | F/frappe/custom/doctype/custom_field/custom_field.json:42, 259 |

Consequence (fact-derived): the only server-enforced dedupe for a Verzo-created document is a **customer-created unique Custom Field** (e.g. `verzo_correlation_id`) plus find-before-create. Behaviour of a duplicate value on insert: **E-L6**.

---

## 7. Numbers and precision — **VERIFIED** (code), encoding **E-L2**

| Fact | Source |
|---|---|
| `Currency` and `Float` columns are MariaDB `decimal(21,9)` | F/frappe/database/mariadb/database.py:179, 182 |
| MariaDB `NEWDECIMAL` values are converted to Python **`float`** when read | F/frappe/database/mariadb/database.py:167-169; …/mysqlclient.py:199 |
| Any remaining `Decimal` is serialised as `float(obj)` | F/frappe/utils/response.py:240-241 |
| Responses are written by orjson (floats as shortest round-trip text) | F/frappe/utils/response.py:155; F/frappe/utils/data.py:2773-2787 |
| `conversion_factor`, `conversion_rate` declare `precision: 9` | `purchase_order.json:411`, `purchase_order_item.json:259`, etc. |
| Field precision: explicit `precision` if set; else `Currency` → System Settings `currency_precision`, or the precision of the currency's / system number format; else `float_precision` default or **3** | F/frappe/model/meta.py:939-966 |
| System Settings fields `float_precision`, `currency_precision` | F/frappe/core/doctype/system_settings/system_settings.json:211, 218 |
| Currency DocType has `fraction_units`, `smallest_currency_fraction_value`, `number_format` | F/frappe/geo/doctype/currency/currency.json:15-19, 47 |

Consequence (fact-derived): money and quantities reach Verzo as **JSON numbers that passed through a binary double**. Values with more than ~15 significant digits can carry float artefacts. Verzo must parse the number token text exactly and round to the field's precision **in SQL**, never trust trailing digits. Real wire samples: **E-L2**.

---

## 8. Rate limiting — **VERIFIED** (code), hosted limits **UNVERIFIED (E-L9)**

| Fact | Source |
|---|---|
| Site-wide limiter is **off unless** site config `rate_limit = {"limit": <seconds>, "window": <seconds>}` is set | F/frappe/rate_limiter.py:15-19 |
| It meters **request time, not request count**: `limit` is seconds of server time per window (stored as µs); each request adds its duration; over budget → `TooManyRequestsError` (429) | F/frappe/rate_limiter.py:48-79, 93-97 |
| Headers `X-RateLimit-Reset`, `X-RateLimit-Limit` (µs), `X-RateLimit-Remaining`; `Retry-After` = seconds to window end when rejected | F/frappe/rate_limiter.py:81-91 |
| Per-endpoint `@rate_limit(limit, seconds, methods, ip_based, user_based)` decorator exists for individual methods | F/frappe/rate_limiter.py:104-147 |
| Frappe Cloud per-plan quotas | **UNVERIFIED (E-L9)** |

---

## 9. Webhooks — **VERIFIED** (code), delivery **E-L8**

| Fact | Source |
|---|---|
| Events: `after_insert`, `on_update`, `on_submit`, `on_cancel`, `on_trash`, `on_update_after_submit`, `on_change`, `workflow_transition` | F/frappe/integrations/doctype/webhook/webhook.json (`webhook_docevent` options) |
| Method `POST` (default), `PUT`, `DELETE`; structure `Form URL-Encoded` or `JSON`; `timeout` default **5** s; optional `condition` (safe_eval); dynamic URL template | webhook.json; F/…/webhook/webhook.py:151-176; F/…/webhook/__init__.py:60-69 |
| Queued per transaction and **sent after DB commit** as a background job (deduplicated per doc+webhook, last version wins) | F/…/webhook/__init__.py:73-118 |
| Signature: if `enable_security`, header **`X-Frappe-Webhook-Signature`** = `base64(HMAC-SHA256(webhook_secret, body))`, where `body = frappe.as_json(data)` — the **same string** sent as the request body | F/…/webhook/webhook.py:20, 168-173, 222-233 |
| `frappe.as_json` = `json.dumps(indent=1, sort_keys=True, separators=(",", ": "))` | F/frappe/__init__.py:1425-1437 |
| Payload = chosen fields (`webhook_data`) or a Jinja `webhook_json` template; dates as strings | F/…/webhook/webhook.py:245-256 |
| **Retries:** up to **3 attempts** in the same job, sleeping 1 s then 4 s after non-timeout errors (read timeouts retry without sleep); every attempt logged in `Webhook Request Log` | F/…/webhook/webhook.py:167-192, 195-219 |
| **No timestamp, no delivery id, no replay protection** in the headers built | F/…/webhook/webhook.py:222-242 |

---

## 10. Approval: Workflow and Authorization Rule — **VERIFIED** (code), use **E-L7**

| Fact | Source |
|---|---|
| A Frappe **Workflow** on a DocType holds states (with `doc_status` 0/1/2) and transitions (action, allowed role, `allow_self_approval`) | F/frappe/model/workflow.py:120-238 |
| `frappe.model.workflow.apply_workflow(doc, action)` is whitelisted; finds the transition for `action`, refuses self-approval unless the transition allows it (`user == "Administrator" or allow_self_approval or user != owner`), sets the state field, then saves / **submits** / cancels according to the next state's `doc_status` | F/frappe/model/workflow.py:119-150, 210-232, 307-308 |
| With a workflow active, every save runs `validate_workflow`: a state change must match a transition from the previous state; a direct submit/cancel runs `set_workflow_state_on_action` | F/frappe/model/document.py:1129-1139; F/frappe/model/workflow.py:252-304 |
| ERPNext **Authorization Control** checks approving authority by amount on Purchase Invoice submit (`validate_approving_authority(doctype, company, base_grand_total)`) | E/erpnext/accounts/doctype/purchase_invoice/purchase_invoice.py:950-952 |
| Which DocTypes call Authorization Control, and its rules' effect on API submits | **UNVERIFIED (E-L7)** |

Without a Workflow, "approved" in ERPNext means **submitted** (`docstatus = 1`) by a user with `submit` permission (§5).

---

## 11. DocTypes (ERPNext v16.61.0)

Format: `field: Type options` (JSON line). `ro` = read-only, `nocopy` = not copied on duplicate, `aos` = allow on submit.

### 11.1 Material Request — `E/erpnext/stock/doctype/material_request/material_request.json` (submittable)
- `naming_series` L60; `material_request_type: Select Purchase|Material Transfer|Material Issue|Manufacture|Subcontracting|Customer Provided` reqd L81; `schedule_date: Date` aos L103; `company` reqd L110; `amended_from` L125; `items: Table Material Request Item` reqd L152; `transaction_date` reqd L162; `status: Select Draft|Submitted|Stopped|Cancelled|Pending|Partially Ordered|Partially Received|Ordered|Issued|Transferred|Received` ro L182; `per_ordered: Percent` ro L198; `per_received: Percent` ro L209; `set_warehouse` L287.
- Item (`material_request_item.json`, child, hash names): `item_code` L77, `qty: Float` reqd L134, `uom` L146, `conversion_factor (9)` L158, `stock_uom` L166, `warehouse` L176, `schedule_date` L194, `rate`/`amount: Currency` (company currency) L205/L212, `stock_qty` L220, `projected_qty` L325, `actual_qty` L337, `ordered_qty` L347, `received_qty` L383.
- Mapper `erpnext.stock.doctype.material_request.material_request.make_purchase_order` (whitelisted) E/…/material_request.py:784-785; `update_status(name, status)` whitelisted L777-778.

### 11.2 Purchase Order — `E/erpnext/buying/doctype/purchase_order/purchase_order.json` (submittable, `track_changes: 1`)
- `naming_series` L177; `supplier` reqd L190; `company` reqd L211; `transaction_date` reqd L231; `schedule_date` aos L242; `amended_from` L263; `currency` reqd L400; `conversion_rate: Float (9)` reqd L411; `set_warehouse` L455; `is_subcontracted` L463; `items` reqd L491; `total` L563; `net_total` L570; `taxes_and_charges` L596; `total_taxes_and_charges` L710; `base_grand_total` (company currency) L762; `grand_total` L808; `rounded_total` L828; `disable_rounded_total` L836; `status: Select Draft|On Hold|To Pay|To Receive and Bill|To Bill|To Receive|Completed|Cancelled|Closed|Delivered` ro L904; **`per_received: Percent`** ro L959; **`per_billed: Percent`** ro L969.
- Item (`purchase_order_item.json`): `item_code` L124, `schedule_date` L158, `qty` reqd L216, `stock_uom` L229, `uom` L247, `conversion_factor (9)` L259, `rate` L323, `amount` L334, `base_amount` L361, `net_amount` L399, `warehouse` L463, `material_request` L480, `material_request_item` L495, `sales_order` L508, `stock_qty` L619, **`received_qty`** L630, `returned_qty` L642, **`billed_amt: Currency`** L655, `actual_qty` L779. **There is no billed quantity on the PO line**, only `billed_amt`.
- `received_qty` = Σ(receipt line `received_qty` × receipt `conversion_factor`) ÷ PO line `conversion_factor`, i.e. in the **PO line's UOM** (E/erpnext/stock/doctype/purchase_receipt/purchase_receipt.py:172-190; E/erpnext/controllers/status_updater.py:676-677). Receipt `received_qty` = accepted `qty` + `rejected_qty` (E/erpnext/controllers/buying_controller.py:1239), so **PO `received_qty` includes rejected quantity**. Purchase Invoices with `update_stock = 1` count as a second source (purchase_receipt.py:183-189).
- `per_received` is over `qty`; `per_billed` is over `amount` via `billed_amt` from Purchase Invoice `amount` (non-return PIs, or returns with `update_billed_amount_in_purchase_order`) (E/erpnext/accounts/doctype/purchase_invoice/purchase_invoice.py:245-259).
- Whitelisted: `make_purchase_receipt` L885-886, `make_purchase_invoice` L950-951, `close_or_unclose_purchase_orders(names, status)` POST L848-849 (E/erpnext/buying/doctype/purchase_order/purchase_order.py).

### 11.3 Purchase Receipt — `E/erpnext/stock/doctype/purchase_receipt/purchase_receipt.json` (submittable)
- Header: `supplier`, `posting_date`, `posting_time`, `is_return`, `return_against`, `currency`, `set_warehouse`, `grand_total`, `status: Draft|Partly Billed|To Bill|Completed|Return|Return Issued|Cancelled|Closed`, `per_billed`, `per_returned`.
- Item (`purchase_receipt_item.json`): `item_code` L153, **`received_qty`** (= qty + rejected) L222, `qty` (accepted) L236, `rejected_qty` L248, `uom` L264, `stock_uom` L276, `conversion_factor (9)` L290, `rate` L362, `amount` L374, `warehouse` L505, `rejected_warehouse` L517, **`purchase_order`** L554, `stock_qty` L577, **`purchase_order_item`** (PO line `name`) L617, `billed_amt` L663, `material_request(_item)` L774/L781, `returned_qty` L887, `received_stock_qty` L896.

### 11.4 Purchase Invoice — `E/erpnext/accounts/doctype/purchase_invoice/purchase_invoice.json` (submittable)
- Header: `supplier`, `posting_date`, `due_date`, `bill_no` (supplier's invoice no.), `is_return`, `return_against`, `currency`, `update_stock`, `grand_total`, `outstanding_amount`, `status: Draft|Return|Debit Note Issued|Submitted|Paid|Partly Paid|Unpaid|Overdue|Cancelled|Internal Transfer`, `per_received`.
- Item (`purchase_invoice_item.json`): `item_code` L132, `received_qty` L192, `qty` reqd L202, `rejected_qty` L211, `uom` L230, `conversion_factor (9)` L239, `stock_qty` L249, `rate` L301, `amount` L312, `net_amount` L377, `warehouse` L441, **`purchase_order`** L641, **`po_detail`** (PO line `name`) L694, **`purchase_receipt`** L706, **`pr_detail`** (receipt line `name`) L728.

### 11.5 Stock — Bin, Stock Ledger Entry, Warehouse
- **Bin** (`E/erpnext/stock/doctype/bin/bin.json`, not submittable): `warehouse` L37, `item_code` L51, `reserved_qty` L65, **`actual_qty`** L75, `ordered_qty` L86, `indented_qty` L96, `planned_qty` L104, `projected_qty` L112, `reserved_qty_for_production` L120, `stock_uom` L132, `company` L143, `valuation_rate` L150, `stock_value` L158, `reserved_stock` L193. **Unique `(item_code, warehouse)`** (E/…/bin/bin.py:210-211). `projected_qty = actual + ordered + indented + planned − reserved − reserved_for_production − reserved_for_sub_contract − reserved_for_production_plan` (E/…/bin/bin.py:91-102). Quantities are in the item's `stock_uom`.
- **Stock Ledger Entry** (`stock_ledger_entry.json`, autoname `MAT-SLE-.YYYY.-.#####`): `item_code` L50, `warehouse` L81, `posting_date` L95, `posting_time` L107, `voucher_type` L117, `voucher_no` L130, `voucher_detail_no` L144, `actual_qty` L155, `stock_uom` L184, `qty_after_transaction` L195, `valuation_rate` L206, `stock_value` L217, `stock_value_difference` L226, `company` L249, `is_cancelled` L273, `posting_datetime` L354.
- **Warehouse** (`warehouse.json`, tree): `is_group` L66, `company` reqd L73, `disabled` L88, `parent_warehouse` L203, `warehouse_type` L236.

### 11.6 Reorder — Item Reorder (child of Item)
- Item field **`reorder_levels: Table Item Reorder`** (E/erpnext/stock/doctype/item/item.json:444).
- `item_reorder.json`: `warehouse_group` L20, `warehouse` reqd L29, `warehouse_reorder_level: Float` L39, `warehouse_reorder_qty: Float` L47, `material_request_type: Select Purchase|Transfer|Material Issue|Manufacture` reqd L55.
- ERPNext's own auto-reorder `erpnext.stock.reorder_item.reorder_item` runs in the **`daily_maintenance`** scheduler (E/erpnext/hooks.py:538, 562) only when Stock Settings **`auto_indent`** = 1 (E/erpnext/stock/reorder_item.py:29-36; stock_settings.json:180). It compares Bin `projected_qty` (summed over child warehouses for a `warehouse_group`) with the reorder level: if `projected_qty <= reorder_level` it orders `reorder_qty`, raised to `reorder_level − projected_qty` when that is not enough (reorder_item.py:69-80), then **inserts and submits** Material Requests (reorder_item.py:298-300).

### 11.7 Sales — Sales Order, Delivery Note, Sales Invoice
- **Sales Order** (`E/erpnext/selling/doctype/sales_order/sales_order.json`): `customer`, `delivery_date`, `currency`, `set_warehouse`, `grand_total`, `status: Draft|On Hold|To Pay|To Deliver and Bill|To Bill|To Deliver|Completed|Cancelled|Closed`, `delivery_status: Not Delivered|Fully Delivered|Partly Delivered|Closed|Not Applicable`, `per_delivered`, `per_billed`, `billing_status: Not Billed|Fully Billed|Partly Billed|Closed`. Item (`sales_order_item.json`): `item_code` L128, `delivery_date` L187, `qty` L215, `uom` L243, `conversion_factor (9)` L251, `stock_qty` L261, `rate` L367, `amount` L380, `warehouse` L538, `billed_amt` L594, `actual_qty` L659, `ordered_qty` L669, **`delivered_qty`** L677, `returned_qty` L698, `purchase_order(_item)` L857/L870. Whitelisted: `make_delivery_note` (sales_order.py:1425-1426), `make_sales_invoice` (…:1609-1610), `make_purchase_order` (…:1948-1949), `update_status(status, name)` POST (…:2204-2205).
- **Delivery Note** (`delivery_note.json`): `customer`, `posting_date`, `posting_time`, `is_return`, `return_against`, `currency`, `grand_total`, `per_billed`, `per_returned`, `status: Draft|To Bill|Partially Billed|Completed|Return|Return Issued|Cancelled|Closed`. Item: `item_code` L128, `qty` L198, `uom` L227, `conversion_factor` L236, `stock_qty` L246, `rate` L348, `amount` L360, `warehouse` L489, **`against_sales_order`** L623, **`so_detail`** L643, `billed_amt` L679, `dn_detail` L733, `returned_qty` L752. Whitelisted `make_sales_invoice` (delivery_note.py:1016-1017).
- **Sales Invoice** (`sales_invoice.json`): `customer`, `posting_date`, `due_date`, `is_return`, `return_against`, `currency`, `update_stock`, `grand_total`, `outstanding_amount`, `status: Draft|Return|Credit Note Issued|Submitted|Paid|Partly Paid|Unpaid|Unpaid and Discounted|Partly Paid and Discounted|Overdue and Discounted|Overdue|Cancelled|Internal Transfer`. Item: `item_code` L142, `qty` L203, `uom` L225, `conversion_factor` L233, `stock_qty` L242, `rate` L341, `amount` L352, `net_amount` L417, `warehouse` L599, **`sales_order`** L714, **`so_detail`** L726, **`delivery_note`** L742, **`dn_detail`** L754, `delivered_qty` L766.

---

## 12. Local sandbox facts (for the runbook) — **VERIFIED**

| Fact | Source |
|---|---|
| `pwd.yml` is a "Single Compose File for quick disposable demo"; "intended for short-lived evaluation only. You will not be able to install custom apps" | D/README.md:39, 53, 82-88 |
| Start: `docker compose -f pwd.yml up -d` | D/README.md:100 |
| Site created by the `create-site` service: `bench new-site --mariadb-user-host-login-scope='%' --admin-password=admin --db-root-username=root --db-root-password=admin --install-app erpnext --set-default frontend` | D/pwd.yml:50, 84 |
| `frontend` publishes `8080:8080`; MariaDB root password `admin` | D/pwd.yml:111, 137-138, 15, 106 |

---

## R5 (wave 2): G3, G5–G11

Retrieved 2026-12-01, same pin (v16.61.0), raw files from `raw.githubusercontent.com/frappe/{frappe,erpnext}/v16.61.0`. Docs/source only; no site used. Gaps and gates from [WAVE2-PLAN.md](../WAVE2-PLAN.md) §5. Field lines are the `"fieldname"` line in the DocType `.json`; `reqd`/`ro`/`default`/`fetch_from` read from the same entry.

### G3. GL Entry + Trial Balance report call — **VERIFIED** (code), live call **W2-L3**

**GL Entry** — `E/erpnext/accounts/doctype/gl_entry/gl_entry.json` (not submittable, `autoname: ACC-GLE-.YYYY.-.#####`, `in_create: 1` L381; no field has `reqd: 1`):

| Field | Type / options | Line |
|---|---|---|
| `posting_date` | Date | L59 |
| `transaction_date` | Date | L69 |
| `account` | Link Account | L77 |
| `party_type` / `party` | Link DocType / Dynamic Link `party_type` | L89 / L96 |
| `cost_center` | Link Cost Center | L104 |
| `debit` / `credit` | Currency `Company:company:default_currency` (company currency) | L115 / L123 |
| `account_currency` | Link Currency | L131 |
| `debit_in_account_currency` / `credit_in_account_currency` | Currency `account_currency` | L137 / L143 |
| `against` | Text | L149 |
| `against_voucher_type` / `against_voucher` | Link DocType / Dynamic Link | L157 / L165 |
| `voucher_type` / `voucher_no` | Link DocType / Dynamic Link `voucher_type` | L175 / L184 |
| `voucher_detail_no` | Data, ro | L195 |
| `remarks` | Text | L208 |
| `is_opening` / `is_advance` | Select `No`/`Yes` | L217 / L226 |
| `fiscal_year` | Link Fiscal Year | L234 |
| `company` | Link Company | L243 |
| `finance_book` | Link Finance Book | L253 |
| `is_cancelled` | Check, default 0 | L273 |
| `transaction_currency` | Link Currency | L278 |
| `debit_in_transaction_currency` / `credit_in_transaction_currency` | Currency `transaction_currency` | L290 / L296 |

- Permissions: `read` + `report` for roles Accounts User, Accounts Manager, Auditor (gl_entry.json:389-410).

**`frappe.desk.query_report.run`** (F/frappe/desk/query_report.py):

| Fact | Source |
|---|---|
| `@frappe.whitelist()` + `@frappe.read_only()`; no `methods=` restriction | :258-260 |
| Args: `report_name: str`, `filters: str \| dict \| None` (JSON string accepted), `user` (ignored, "backward compatibility"), `ignore_prepared_report=False`, `custom_columns`, `is_tree=False`, `parent_field`, `are_default_filters=True`, `js_filters` | :260-270 |
| Checks: `validate_filters_permissions` (def :1225); Report `is_permitted()` else `PermissionError`; `has_permission(ref_doctype, "report")`; disabled report throws | :297-303, 30-64 |
| Script Report → `report.execute_script_report(filters)`; result tuple `columns, result, message, chart, report_summary, skip_total_row` | :104-116, 137 |
| Rows normalised to list of dicts; return keys **`result`, `columns`, `message`, `chart`, `report_summary`, `skip_total_row`, `status`, `execution_time`** (+ `snapshot_report`, `snapshot_at` for snapshot reports); `_run` adds `add_total_row` (+ `custom_filters`) | :139-143, 173-195, 336-341 |
| Prepared reports (`report.prepared_report` and not `ignore_prepared_report`) return `{"prepared_report": True, "doc": …}` + stored data instead | :310-328, 411-452 |

**Trial Balance** (`E/erpnext/accounts/report/trial_balance/`):

| Fact | Source |
|---|---|
| `report_type: Script Report`, `ref_doctype: GL Entry`, `prepared_report: 0`, `add_total_row: 0`, `snapshot_report: 0`; roles Accounts User, Accounts Manager, Auditor | trial_balance.json:2, 25-28, 31-37, 40 |
| Filters (JS): `company` reqd L7/L12, `fiscal_year` reqd L15/L20, `from_date` L36, `to_date` L42, `cost_center` L48, `project` L59, `finance_book` L70, `presentation_currency` L76, `with_period_closing_entry_for_opening` (default 1) L82, `with_period_closing_entry_for_current_period` (default 1) L88, `show_zero_values` L94, `show_unclosed_fy_pl_balances` L99, `include_default_book_entries` (default 1) L104, `show_net_values` (default 1) L110, `show_group_accounts` (default 1) L116 | trial_balance.js |
| Server: `fiscal_year` missing → throw "Fiscal Year {0} is required"; unknown → "does not exist"; `from_date`/`to_date` default to the FY bounds; dates outside the FY are **clamped with a msgprint**, not refused | trial_balance.py:68-107 |
| Server: `company` checked by `validate_company_permission` (returns early when empty; refuses with `PermissionError` if not permitted) | trial_balance.py:43-65 |
| Columns: `account` (Link Account), `acc_name`, `acc_number`, `currency`, `opening_debit`, `opening_credit`, `debit`, `credit`, `closing_debit`, `closing_credit` (Currency, `options: currency`) | trial_balance.py:520-593 |
| Each row also carries `parent_account`, `indent`, `from_date`, `to_date`, `is_group_account`, `account_name` (`"<number> - <name>"`), `has_value`; values in **company currency**; data ends with `{}` then a total row whose `account` is `"'Total'"` | trial_balance.py:33-40, 474-517, 436-464 |
| DuckDB/snapshot path filters `is_cancelled = 0` | trial_balance.py:321, 729, 803 |

- `/api/method` response envelope around the dict, numbers' wire form, the default (non-DuckDB) path's cancelled-entry filter, and whether a bot with Accounts User can run it: **UNVERIFIED (W2-L3)**.

### G5. Tax id and email on Customer / Supplier — **VERIFIED**

| DocType | `tax_id` | `email_id` | `mobile_no` | Primary contact | Source |
|---|---|---|---|---|---|
| Customer | Data L249 | **Read Only**, `fetch_from: customer_primary_contact.email_id` L381 | Read Only, fetched L371 | `customer_primary_contact` Link Contact L363 | E/erpnext/selling/doctype/customer/customer.json |
| Supplier | Data L158 | **Read Only**, `fetch_from: supplier_primary_contact.email_id` L444 | Read Only, fetched L435 | `supplier_primary_contact` Link Contact L427 | E/erpnext/buying/doctype/supplier/supplier.json |

- So email is **not writable on Customer/Supplier**; it comes from the linked `Contact`. Writing email = create/link a Contact: field names on `Contact` not read in R5 → **UNVERIFIED (W2-L10)**.
- Required on create: Customer `customer_name` L149, `customer_type` (default Company) L176; Supplier `supplier_name` L126, `supplier_type` (default Company) L230. `customer_group` (L224), `territory` (L237), `supplier_group` (L217) are **not** `reqd` in the json.

### G6. Purchase Invoice supplier bill no. and duplicate check — **VERIFIED** (code), use **W2-L7**

| Fact | Source |
|---|---|
| `bill_no` Data L397, `bill_date` Date L414 (neither reqd); reqd: `naming_series` L217, `supplier` L229, `posting_date` (default Today) L315, `items` L634, `credit_to` L1239 | E/erpnext/accounts/doctype/purchase_invoice/purchase_invoice.json |
| `validate_supplier_invoice()`: when `bill_no` set **and** Accounts Settings `check_supplier_invoice_uniqueness` = 1, finds another PI with same `bill_no` + `supplier`, `docstatus < 2`, `posting_date` in the same fiscal year → throws "Supplier Invoice No exists in Purchase Invoice {0}" | E/…/purchase_invoice.py:2108-2135, called at :294 |
| `check_supplier_invoice_uniqueness` Check, **default 0** ("Check Supplier invoice number uniqueness") | E/erpnext/accounts/doctype/accounts_settings/accounts_settings.json:142 |
| `remarks` defaults to "Against Supplier Invoice {bill_no}" | E/…/purchase_invoice.py:497-498 |

- Off by default, scoped per supplier + fiscal year, and it is `frappe.throw` (class of the error not stated) → behaviour on a draft insert and error status **UNVERIFIED (W2-L7)**. At-most-once still relies on the §6 unique Custom Field.

### G7. Item create — **VERIFIED**, find-existing **W2-L10**

| Fact | Source |
|---|---|
| `autoname: field:item_code` → `name` = `item_code` (unless default `item_naming_by` = "Naming Series") | item.json; E/erpnext/stock/doctype/item/item.py:171-180 |
| reqd: **`item_code`** Data, **unique** L160; **`item_group`** Link Item Group L196; **`stock_uom`** Link UOM L209 | E/erpnext/stock/doctype/item/item.json |
| `item_name` L186 not reqd; empty → set to `item_code` | item.json; item.py:231-233 |
| `is_stock_item` default 1 L245; `naming_series` (`STO-ITEM-.YYYY.-`) not reqd L152 | item.json |

### G8. Sales Order create — **VERIFIED**, create + lookup **W2-L11**

| Fact | Source |
|---|---|
| reqd: `naming_series` L205, `customer` L220, `order_type` (default Sales) L246, `company` L282, `transaction_date` (default Today) L298, `currency` L496, `conversion_rate` L511, `selling_price_list` L531, `price_list_currency` (ro) L544, `plc_conversion_rate` L556, `items` L611 | E/erpnext/selling/doctype/sales_order/sales_order.json |
| `delivery_date` L314 **not** reqd in json, but `validate_delivery_date` throws "Please enter Delivery Date" for `order_type == "Sales"` without `skip_delivery_note` when no header or line date; header = max line date; lines without a date get the header's; date before `transaction_date` refused | sales_order.json; E/…/sales_order.py:446-466 |
| `po_no` Data L325 (customer's PO), `po_date` Date L338; not unique, not reqd | sales_order.json |

- Which reqd currency/price-list fields ERPNext fills itself on an API insert, and `po_no` as lookup filter: **UNVERIFIED (W2-L11)**. `po_no` has no uniqueness → dedupe needs the §6 Custom Field.

### G9. Payment Entry unallocated / difference — **VERIFIED**

| Fact | Source |
|---|---|
| `unallocated_amount` Currency L376 (not ro); `difference_amount` Currency company currency, ro L384; `total_allocated_amount` ro L356; `base_total_allocated_amount` ro L363; `paid_amount` reqd L282; `received_amount` reqd L311; `payment_type: Receive\|Pay\|Internal Transfer` reqd L124 | E/erpnext/accounts/doctype/payment_entry/payment_entry.json |
| `set_unallocated_amount`: `max(base_unallocated, 0) / exchange_rate`, precision of **party account currency**; base = (Receive) `base_paid_amount + deductions − base_total_allocated_amount` or (Pay) `base_received_amount − deductions − base_total_allocated_amount`, minus included taxes; 0 without party or for Internal Transfer | E/…/payment_entry.py:1302-1321 |
| `set_difference_amount`: company-currency gap between paid/received and allocated+unallocated, less deductions, plus rounding | E/…/payment_entry.py:1385-1407 |
| Both recomputed together (`set_unallocated_amount()` :1182, `set_difference_amount()` :1184) | payment_entry.py |

### G10. Currency Exchange — **VERIFIED**

| Fact | Source |
|---|---|
| reqd `date` L23, `from_currency` L55, `to_currency` L87, `exchange_rate` Float L119; `for_buying` default 1 L182, `for_selling` default 1 L214; no `unique` field | E/erpnext/setup/doctype/currency_exchange/currency_exchange.json |
| **Orientation: 1 `from_currency` = `exchange_rate` `to_currency`** (form label "(1 %(from_currency)s = [?] %(to_currency)s)") | E/…/currency_exchange/currency_exchange.js:29 |
| `name` = `<yyyy-MM-dd>-<from>-<to>[-Selling-Buying\|-Selling\|-Buying]`; `exchange_rate > 0`; from ≠ to; at least one of buying/selling | E/…/currency_exchange.py:29-56 |
| Not company-scoped (no `company` field). Lookup `erpnext.setup.utils.get_exchange_rate(from_currency, to_currency, transaction_date, args)` whitelisted: latest record with `date <= transaction_date` (and newer than `stale_days` unless `allow_stale`), side-specific wins; else **1 / reverse record**; else external provider unless Currency Exchange Settings `disabled` | E/erpnext/setup/utils.py:66-97, 100-136 |

### G11. Returns — **VERIFIED** (code), use **W2-L13**

| DocType | `is_return` | `return_against` | Billed-amount flag | Whitelisted mapper |
|---|---|---|---|---|
| Sales Invoice | Check L344 | Link Sales Invoice L449 | `update_billed_amount_in_sales_order` L463; `update_outstanding_for_self` (default 1) L2136 | `erpnext.accounts.doctype.sales_invoice.sales_invoice.make_sales_return(source_name, target_doc)` :2953-2954 |
| Purchase Invoice | Check L278 | Link Purchase Invoice, ro L425 | `update_billed_amount_in_purchase_order` L437; `update_outstanding_for_self` (default 1) L1592 | `erpnext.accounts.doctype.purchase_invoice.purchase_invoice.make_debit_note(source_name, target_doc)` :2330-2331 |
| Delivery Note | Check, ro L283 | Link Delivery Note, ro L299 | — | `erpnext.stock.doctype.delivery_note.delivery_note.make_sales_return(source_name, target_doc)` :1367-1368 |
| Purchase Receipt | Check, ro L279 | Link Purchase Receipt, ro L288 | — | `erpnext.stock.doctype.purchase_receipt.purchase_receipt.make_purchase_return(source_name, target_doc)` :1813-1814; also `make_purchase_return_against_rejected_warehouse(source_name)` :1806-1807 |

- Each mapper calls `erpnext.controllers.sales_and_purchase_return.make_return_doc(doctype, source_name, target_doc, return_against_rejected_qty=False)` (E/erpnext/controllers/sales_and_purchase_return.py:738), which is **not whitelisted** (no decorator at :737). It sets `is_return = 1`, `return_against = source.name` (:758, :761) via `get_mapped_doc` (:1045) and returns the unsaved doc (:1084).
- There is no `make_credit_note` / separate credit-note DocType: a credit note is a Sales Invoice return, a debit note a Purchase Invoice return.
- Return quantities' sign, insert + submit of the mapped doc, and stock/outstanding effects: **UNVERIFIED (W2-L13)**.

---

## Live run Live-E1 (2026-11-30, local sandbox)

Sandbox: `frappe_docker` `pwd.yml` at `9d73378`, image `frappe/erpnext:v16.61.0`, MariaDB 11.8, published on `127.0.0.1:18080`, seeded only through the REST API (setup wizard `frappe.desk.page.setup_wizard.setup_wizard.setup_complete`, country Germany, currency EUR, time zone Europe/Berlin, company "Verzo Test GmbH"). API user `verzo-bot@example.test` with roles Purchase User, Purchase Manager, Stock User, Accounts User, Sales User, keys from `frappe.core.doctype.user.user.generate_keys`. Tests: `apps/api/src/integrations/live.rs` `live_el*`, run with `LIVE_ERPNEXT_*` from a local env file; outputs redacted. Torn down after the run (PLAN-ERPNEXT §12).

| Gate | Result | Observed |
|---|---|---|
| **E-L1** | **passed** | `token key:secret` works on `/api/resource` and `/api/method`. Probe `site.read` + `purchase_match.read` green. The API user can list Material Request, Purchase Order/Receipt/Invoice, Sales Order, Delivery Note, Sales Invoice, Bin, Stock Ledger Entry, Warehouse, Item, Currency and read `Stock Settings`. It gets **403 on `System Settings`, `Workflow` and `Custom Field`** (System Manager only). The active workflow is still visible through `GET /api/method/frappe.desk.form.load.getdoctype?doctype=Purchase Order` → `docs[0].__workflow_docs` (Workflow doc with `transitions[].condition`, plus its Workflow State docs) |
| **E-L2** (passed 2026-11-30) | **passed** | Currency/Float values are JSON numbers with a float form: `"qty": 10.0`, `"conversion_rate": 1.0`, `"amount": 1234.6`. A rate sent as `123.456789` is stored and returned as `123.46` (rounded to the EUR precision 2 on save); `amount` 1234.6 (= 10 × 123.46). `modified` text `2026-11-30 11:39:31.179417` (space, microseconds, no zone). Child row `name` is a 10-char hash (`dupfp7nhb9`). Document `name` `PUR-ORD-2026-00001` |
| **E-L3** (passed 2026-11-30) | **passed** | 401 bad secret: JSON `{"exc_type":"AuthenticationError"}` only. 404 unknown doc: `exc_type` `DoesNotExistError` + `_server_messages` ("Purchase Order NOPE-1 not found"). 403 restricted DocType: `exc_type` `PermissionError` + `exception` + `exc` traceback, **no `_server_messages`**. 417 insert with a bad link: `LinkValidationError`, `_server_messages` "Could not find Company: x", plus `exception` and `exc`. This site sends tracebacks (`exc`) to the API user; Verzo never shows them |
| **E-L6** (passed 2026-11-30) | **passed** | Custom Field `verzo_correlation_id` (Data, Unique, Read Only, No Copy, created by Administrator): insert with the field → 200, draft `docstatus 0`; list filter `[["verzo_correlation_id","=",<id>]]` finds exactly that PO; a second insert with the same value → **417 `UniqueValidationError`**, `_server_messages` "Verzo Correlation ID must be unique" (not 409) |
| **E-L7** (passed 2026-11-30) | **passed** (no Workflow) | `POST /api/resource/Purchase Order/<name>` form `run_method=submit` → 200 with the submitted doc in `data`; `docstatus` 1, `status` "To Receive and Bill". `run_method=cancel` → 200, `docstatus` 2. `PUT` carrying a stale `modified` → **417 `TimestampMismatchError`** ("… has been modified after you have opened it …") |
| **E-L7** (Workflow active) | **observed** | Workflow "PO Approval" (Draft →Approve→ Approved, allowed Purchase Manager, `allow_self_approval` 0) active. The API user (owner, with Purchase Manager) still submits directly with `run_method=submit` → 200, `docstatus` 1, `workflow_state` set to "Approved" by Frappe. So **a Workflow does not stop a user who holds `submit` permission from submitting directly**; it only constrains the workflow path. `apply_workflow` on that already-submitted doc → 417 "Not a valid Workflow Action". Without a workflow, `apply_workflow` → 403 (no read on Workflow) |
| **E-L9** (passed 2026-11-30) | **passed** | With site config `rate_limit = {"window": 60, "limit": …}` every response carries `x-ratelimit-reset`, `x-ratelimit-limit` (µs), `x-ratelimit-remaining`; over budget an `/api/` JSON request gets **429 JSON `{"exc_type":"TooManyRequestsError"}`** with `retry-after: <seconds to window end>`. The budget stays spent until the window ends even after the config is removed |
| **E-L15** (passed 2026-11-30) | **passed** | Item list (601 rows): `limit_page_length` 100 → 100 rows, 500 → 500, 2000 → 601, **0 → all 601 for the non-admin API user**; each ≤ 13 ms after warm-up (first call ~1–5 s) |

| **EW6 sink** (`live_el6b_erpnext_sink_create`) | **passed** | `PurchaseOrderSink::create` through the real client: insert + `run_method=submit` → `Created` (`PUR-ORD-2026-00009`); `find_by_external_id` returns it (submitted) with lines `qty 2.0`, `rate 7.25` and `uom` "Box" filled by ERPNext from the item's purchase UOM although none was sent; a second create with the same correlation id → `Conflict` (417 `UniqueValidationError`, "Verzo Correlation ID must be unique"); the PO was cancelled afterwards |

Not run in Live-E1 (need EW3/EW4/EW7/EW8 data): E-L4, E-L5, E-L8, E-L10, E-L11, E-L12, E-L13, E-L14, E-L16.

---

## UNVERIFIED (ERPNext) — live gates

A gate passes only when its `#[ignore]` test in `apps/api/src/integrations/live.rs` runs green against the local v16.61.0 sandbox (runbook in [PLAN-ERPNEXT.md](../PLAN-ERPNEXT.md) §12) and the observed blocks are copied into this pack.

| Gate | What it proves | Test | Blocks |
|---|---|---|---|
| **E-L1** (passed 2026-11-30) | `token key:secret` on `/api/resource` for a non-admin API user with roles Purchase User, Stock User, Accounts User, Sales User; `get_logged_user`; which roles can read `System Settings` / `Stock Settings` / `Currency` | `live_el1_erpnext_token_and_roles` | EW1 probe |
| **E-L2** | Wire encoding of `Currency`/`Float` values (number tokens, artefacts beyond 15 digits, `0` vs `0.0`), `conversion_factor`, percents | `live_el2_erpnext_number_encoding` | EW1 parser, all amounts |
| **E-L3** | Bodies and status for 401 (bad token), 403, 404, 417 (mandatory, link, timestamp mismatch), 409, plus `exc_type` / `_server_messages` present without tracebacks | `live_el3_erpnext_error_shapes` | EW1 error map |
| **E-L4** | `modified` text format and zone vs System Settings `time_zone`; PO `modified` bumped by PR and PI submit; `modified >= ts` + `order_by=modified asc, name asc` paging stable | `live_el4_erpnext_change_detection` | EW3+ scans |
| **E-L5** | Parent list filtered by child field (`[["Purchase Receipt Item","purchase_order","=",po]]`); child fields via dot notation; child DocType list with `parent=` | `live_el5_erpnext_child_filters` | EW3 reads |
| **E-L6** | Custom Field `verzo_correlation_id` (unique, no_copy, read_only) on Purchase Order: insert, list filter by it, duplicate-value error class and status | `live_el6_erpnext_correlation_field` | EW6 (WF-01 target) |
| **E-L7** | Submit via `run_method=submit` and v2 `/method/submit`; `TimestampMismatchError` with stale `modified`; direct submit with an active Workflow; `apply_workflow` by the API user; Authorization Rule effect on PO submit | `live_el7_erpnext_submit_and_workflow` | EW5/EW6 |
| **E-L8** | Webhook body bytes = signed bytes; header value form; JSON structure `Content-Type`; on_submit delivery; retry count | `live_el8_erpnext_webhook_signature` | webhooks (out of scope now) |
| **E-L9** | `rate_limit` config produces 429 + headers on an `/api/` JSON request; body shape; Frappe Cloud plan limits | `live_el9_erpnext_rate_limit` | EW1 backoff |
| **E-L10** | OAuth2 authorization-code + refresh against the sandbox; scopes | none yet | OAuth (out of scope now) |
| **E-L11** | Bin read: `actual_qty` per warehouse matches Stock Balance; group warehouses have no Bin; disabled warehouses | `live_el11_erpnext_bin_stock` | EW4 (WF-04) |
| **E-L12** | Item `reorder_levels` readable via `GET /api/resource/Item/<code>` for a Stock User; Stock Settings `auto_indent` readable | `live_el12_erpnext_reorder_read` | EW7 (WF-06) |
| **E-L13** | SO line `delivered_qty`, `billed_amt`, header `per_delivered`, `delivery_status` after DN and SI submit; returns | `live_el13_erpnext_sales_quantities` | EW3 WF-05, EW8 WF-07 |
| **E-L14** | `make_sales_invoice(source_name=SO)` returns an unsaved doc; insert + submit of that doc; same for `make_purchase_order` from an MR | `live_el14_erpnext_mappers` | EW8 action step |
| **E-L15** | Largest page that answers within the 30 s client timeout for 10k POs; `limit_page_length=0` refused or honoured by a non-admin | `live_el15_erpnext_page_size` | page sizing |
| **E-L16** | Same calls on v15 (`version-15` image) — only if a customer runs v15 | `live_el16_erpnext_v15_compat` | v15 support claim |
| **W2-L3** (R5 G3) | `GET/POST /api/method/frappe.desk.query_report.run` with `report_name=Trial Balance`, `filters={company, fiscal_year, from_date, to_date}` as the API user: envelope key, row/number wire form, total row `"'Total'"`, Accounts User enough; GL Entry list (`posting_date, account, party_type, party, debit, credit, *_in_account_currency, voucher_type, voucher_no, is_cancelled`) sums equal TB `debit`/`credit`; cancelled entries excluded on the default path | wave 2 live test | WF-09, WF-12 ERPN side |
| **W2-L7** (R5 G6) | Draft Purchase Invoice insert with `bill_no`/`bill_date` + `verzo_correlation_id`; duplicate `bill_no` with `check_supplier_invoice_uniqueness` 0 vs 1 (error class/status) | wave 2 live test | WF-13 ERPN target |
| **W2-L10** (R5 G5, G7) | Item insert with only `item_code`, `item_group`, `stock_uom`; find by `item_code`; Customer/Supplier `tax_id` write; email via linked `Contact` (field names on Contact) | wave 2 live test | WF-15 |
| **W2-L11** (R5 G8) | Sales Order draft insert with `customer`, `company`, `transaction_date`, `delivery_date`, `items` (which reqd currency/price-list fields are auto-filled); list filter by `po_no` | wave 2 live test | WF-16 |
| **W2-L13** (R5 G11) | `make_sales_return` / `make_debit_note` / DN `make_sales_return` / PR `make_purchase_return` return unsaved docs with `is_return=1`, `return_against`; quantity sign; insert + submit; outstanding effect | wave 2 live test | WF-22 |
