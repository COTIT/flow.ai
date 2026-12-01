# Odoo 19 facts pack (R1: O1–O6)

Retrieved 2026-11-17. This pack holds facts only. Each fact cites an official source. Anything a source does not state is marked **UNVERIFIED**.

**Sources**
- **Source code:** `odoo/odoo` branch `19.0`, pinned at commit [`61d8ae93ae5d`](https://github.com/odoo/odoo/tree/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f). Every line link below points at that commit, so line numbers stay stable.
  - Short form used below: `GH/<path>#Lx` = `https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/<path>#Lx`.
- **Docs:** "External JSON-2 API", Odoo 19.0, <https://www.odoo.com/documentation/19.0/developer/reference/external_api.html> (called **[DOC]** below).
- **Version:** `odoo/release.py` at this commit says `version_info = (19, 0, 0, FINAL, 0, '')` ([GH/odoo/release.py#L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/release.py#L15)).

**What each verdict means**
- **VERIFIED:** read directly in the cited source.
- **PARTIAL:** some of it is verified and the rest is listed as UNVERIFIED.
- **UNVERIFIED:** no official statement was found.

Nothing in this pack was run against a live Odoo instance. That is live gate L1.

---

## 0. JSON-2 transport (shared by every operation below)

| Aspect | Fact | Source |
|---|---|---|
| URL | `POST /json/2/<model>/<method>`. Any other path or verb under `/json/2` returns 404 with "Did you mean POST /json/2/<model>/<method>?" | [GH/addons/rpc/controllers/json2.py#L38-L56](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L38-L56) |
| Module | The controller lives in the `rpc` addon. Its manifest has `'auto_install': True` and depends only on `base` | [GH/addons/rpc/__manifest__.py#L10-L12](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/__manifest__.py#L10-L12) |
| Availability | [DOC]: "only available on Custom Odoo pricing plans … not available on One App Free or Standard plans" | [DOC] |
| Headers | [DOC]: `Host` required; `Authorization: bearer <key>` required; `Content-Type: application/json` required (charset recommended); `X-Odoo-Database` optional; `User-Agent` recommended | [DOC] |
| Bearer parsing | The regex is `^bearer\s+(.+)$`, case-insensitive. The key is checked with `res.users.apikeys._check_credentials(scope='rpc', …)`. An invalid key raises `Unauthorized("Invalid apikey")`, which is a 401 | [GH/odoo/addons/base/models/ir_http.py#L219-L240](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_http.py#L219-L240) |
| Database header | If a session cookie and `X-Odoo-Database` both name different databases, the request fails with `Forbidden` ("Cannot use both the session_id cookie and the x-odoo-database header.") | [GH/odoo/http.py#L1904-L1914](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L1904-L1914) |
| Body | [DOC]: "Post a JSON object". Keys are `ids` (array), `context` (object), and the method's parameters by name | [DOC]; signature at [json2.py#L57-L64](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L57-L64) |
| Argument binding | `inspect.signature(func).bind(records, **kwargs)`. A `TypeError` (missing or unknown argument) becomes **422** `UnprocessableEntity` | [json2.py#L80-L84](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L80-L84) |
| `ids` on model methods | Calling an `@api.model` method with non-empty `ids` returns **422** "cannot call <model>.<method> with ids" | [json2.py#L75-L77](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L75-L77) |
| Unknown model or method | **404** `NotFound` | [json2.py#L65-L74](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L65-L74) |
| Private methods | Methods whose name starts with `_`, or that are decorated `@api.private`, raise `AccessError` ("Private methods … cannot be called remotely"), which is a **403** | [GH/odoo/service/model.py#L45-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/service/model.py#L45-L70) |
| Returned recordsets | A recordset result is converted to its `ids` list | [json2.py#L86-L88](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L86-L88) |
| Unparseable body | A JSON parse failure returns **400** "could not parse the body as json: …" | [GH/odoo/http.py#L2727-L2732](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L2727-L2732) |
| Error body | `{name, message, arguments, context, debug}`. `debug` holds the full traceback | [GH/odoo/http.py#L468-L478](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L468-L478); [DOC] |
| Error status mapping | `UserError` uses its `http_status`. `HTTPException` uses its own code. **Anything else (for example `ValueError`) returns 500** | [GH/odoo/http.py#L2746-L2768](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L2746-L2768) |
| `http_status` values | `UserError`=422, `AccessDenied`=403, `AccessError`=403, `MissingError`=404, `LockError`=409. `ValidationError` subclasses `UserError`, so it is 422 | [GH/odoo/exceptions.py#L9-L119](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/exceptions.py#L9-L119) |
| Transactions | [DOC]: "All calls to the JSON-2 endpoint run in their own SQL transaction … committed in case of success and … discarded in case of error … not possible to chain multiple calls" | [DOC] (Transaction section) |
| Access rights | [DOC]: "All operations are validated against the access rights, record rules and field accesses of the user." It recommends dedicated bot users | [DOC] (Access Rights section) |
| API keys | [DOC]: a key created in the UI needs a description and a duration; keys cannot last more than three months. Programmatic `res.users.apikeys.generate()` checks expiry "against the maximum API key duration allowed by the roles assigned to the user" | [DOC] (API Keys section) |
| Rate limits, idempotency | [DOC] does not mention either | [DOC]: **UNVERIFIED** (the doc is silent) |

### 0a. Positional arguments (parent add 2)

The controller does not reject a positional (array) body with a specific line or message. Here is what the code does:

- `Json2Dispatcher.dispatch` sets `self.request.params = self.jsonrequest | args`. If the body is a JSON **array**, `list | dict` raises `TypeError`. The code catches it and sets `params = dict(args)`, so **the body is silently dropped** ([GH/odoo/http.py#L2733-L2736](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L2733-L2736)).
- The method is then called with **no parameters**:
  - **Required parameter missing:** `search(domain, …)` requires `domain`, so `signature.bind` fails and the call returns **422** ([json2.py#L80-L84](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/json2.py#L80-L84)).
  - **All parameters optional:** every parameter of `search_read` is optional (`domain=None`), so the call runs with an **empty domain and all fields**, and returns every readable record ([GH/odoo/orm/models.py#L5767-L5795](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5767-L5795)).
- This behaviour is derived from reading the code. It has not been observed live.

---

## O1. `search_read` / `search` / `read` arguments; `write_date` and `id` filter/order — **VERIFIED (code)**; live L1 **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**

### Signatures (19.0)

| Method | Signature | Decorators | Source |
|---|---|---|---|
| `search` | `search(domain, offset=0, limit=None, order=None)`. `domain` is **required** | `@api.model`, `@api.readonly` | [GH/odoo/orm/models.py#L1374-L1391](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L1374-L1391) |
| `search_count` | `search_count(domain, limit=None)` | `@api.model`, `@api.readonly` | [models.py#L1358-L1360](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L1358-L1360) |
| `search_fetch` | `search_fetch(domain, field_names=None, offset=0, limit=None, order=None)` | `@api.model`, **`@api.private`**, so it **cannot be called over JSON-2** (403) | [models.py#L1393-L1403](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L1393-L1403) |
| `search_read` | `search_read(domain=None, fields=None, offset=0, limit=None, order=None, **read_kwargs)` | `@api.model`, `@api.readonly` | [models.py#L5765-L5806](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5765-L5806) |
| `read` | `read(fields=None, load='_classic_read')`. A record method, so it takes `ids` in the body | `@api.readonly` | [models.py#L3474-L3496](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L3474-L3496) |

- `search_read` runs `search_fetch(domain or [], fields, offset=, limit=, order=)` and then `_read_format`, all **in one call** ([models.py#L5793-L5806](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5793-L5806)).
- [DOC] gives the same guarantee: `search_read` does search and read in one transaction and cannot hit the missing-record race that `search` followed by `read` can.
- `fields` empty or omitted means all fields from `fields_get` ([models.py#L5793-L5794](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5793-L5794)).
- `order` omitted means the model's `_order` is used ([models.py#L1421](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L1421)). `purchase.order._order = 'priority desc, id desc'` ([GH/addons/purchase/models/purchase_order.py#L26](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L26)).

### `write_date` and `id` exist on `purchase.order`

- `id` is in `MAGIC_COLUMNS = ['id'] + LOG_ACCESS_COLUMNS`, and `LOG_ACCESS_COLUMNS = ['create_uid','create_date','write_uid','write_date']` ([models.py#L296-L297](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L296-L297)).
- When `_log_access` is on (it defaults to `_auto`, which is true for `models.Model`), the metaclass adds `write_date = Datetime('Last Updated on', readonly=True)` as a **stored** field ([models.py#L283-L292](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L283-L292)).
- `purchase.order` is a `models.Model` and does not override `_log_access` ([purchase_order.py#L21-L26](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L21-L26)).
- Both are stored columns, so the domain operators `>`, `=` and `<` and `ORDER BY` apply. Domain grammar: `odoo/orm/domains.py`.

### `order` validation (parent add 2)

- **Syntax check:** `_check_qorder` matches the whole string against `regex_order` ([models.py#L93-L104](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L93-L104)). The regex allows `field[.property][:func] [asc|desc] [nulls first|nulls last]`, comma-separated.
  - On failure it raises `UserError('Invalid "order" specified (%s). A valid "order" specification is a comma-separated list of valid field names (optionally followed by asc/desc for the direction)')`. Over JSON-2 that is **HTTP 422** ([models.py#L5234-L5241](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5234-L5241)).
- **Unknown field:** a field name that is syntactically valid but does not exist raises `ValueError(f"Invalid field {fname!r} on model {self._name!r}")` ([models.py#L5291-L5294](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L5291-L5294)).
  - `ValueError` is not a `UserError`, so `Json2Dispatcher.handle_error` returns **HTTP 500** with `name: "builtins.ValueError"` in the error body ([http.py#L2764-L2766](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/http.py#L2764-L2766)).
- **Malformed domain:** raises `ValueError("Domain() malformed domain …")` or `"invalid item in domain"`, which is also **500** ([GH/odoo/orm/domains.py#L257-L276](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/domains.py#L257-L276)).

### `write_date` precision (affects the §6a cursor)

- **Stored value:** written as `self.env.cr.now()` ([models.py#L4402](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L4402), [#L4542](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L4542)).
  - `cr.now()` is `SELECT (now() AT TIME ZONE 'UTC')`, which is **the transaction start time** ([GH/odoo/sql_db.py#L271-L278](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/sql_db.py#L271-L278)).
  - The column type is `timestamp` ([GH/odoo/orm/fields_temporal.py#L194](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L194)).
  - Whether sub-second digits survive storage: **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**, they do (microseconds in the ORM); JSON-2 still returns whole seconds. Was **UNVERIFIED**: `now()` carries microseconds and the write path does not strip them, but this was not confirmed live.
- **JSON output:** the JSON encoder calls `fields.Datetime.to_string`, which is `"%Y-%m-%d %H:%M:%S"`, **whole seconds, UTC** ([GH/odoo/tools/json.py#L62-L65](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/tools/json.py#L62-L65); [fields_temporal.py#L256-L265](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L256-L265); format in [GH/odoo/tools/misc.py#L535-L537](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/tools/misc.py#L535-L537)).
- **Consequences for the plan's cursor** (`('write_date','>',ts) | (write_date = ts AND id > last_id)` with `ts` read back from JSON). These follow from the facts above and are not observed:
  - If stored values have sub-second digits, `write_date = ts` will not match rows inside that second, but `write_date > ts` will. Rows in the same second are therefore **re-delivered**, not lost.
  - `write_date` is the **transaction start**. A transaction that starts before the poll and commits after it gets an older `write_date` than the cursor and can be **skipped**. This is why the R3-§6a safety net exists.

### Operation: poll RFQs

| Item | Value |
|---|---|
| URL | `POST {base}/json/2/purchase.order/search_read` |
| Versions | Odoo 19.0 (JSON-2 is "New in version 19.0" per [DOC]) |
| Request | `{"domain":[…],"fields":[…],"order":"write_date asc, id asc","limit":100,"context":{…}}` |
| Response | 200 with an array of objects. Each object has `id` plus the requested fields. Many2one fields come back as `[id, display_name]` under the default `load='_classic_read'` (was **UNVERIFIED** for 19.0; **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: `[id, "display_name"]`) |
| Auth | Bearer API key of the user. The user's ACLs, record rules and field access apply ([DOC]) |
| Errors | 401 invalid key; 403 access; 404 unknown model; 422 bad argument or bad `order` syntax; 500 unknown order field or malformed domain |
| Retry | Reads are idempotent. [DOC] gives no retry guidance |
| Limits | None documented |

---

## O2. `res.currency` `decimal_places` and `rounding` — **VERIFIED**

| Field | Definition | Source |
|---|---|---|
| `rounding` | `fields.Float('Rounding Factor', digits=(12, 6), default=0.01)`. The DB constraint `CHECK (rounding>0)` | [GH/odoo/addons/base/models/res_currency.py#L37-L38](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L37-L38), [#L53-L55](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L53-L55) |
| `decimal_places` | `fields.Integer(compute='_compute_decimal_places', store=True)` | [res_currency.py#L39-L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L39-L40) |
| Compute | If `0 < rounding < 1`, then `ceil(log10(1/rounding))`; otherwise `0` | [res_currency.py#L162-L168](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L162-L168) |
| `round()` | `tools.float_round(amount, precision_rounding=self.rounding)` | [res_currency.py#L216-L223](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L216-L223) |
| Tie rule | `float_round` defaults to `rounding_method='HALF-UP'`: "ties going away from zero". It applies a magnitude-scaled epsilon before `round()` | [GH/odoo/tools/float_utils.py#L72-L93](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/tools/float_utils.py#L72-L93), [#L104-L136](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/tools/float_utils.py#L104-L136) |
| Read access | `res.currency` is readable by `base.group_user`, `group_portal` and `group_public` (read=1); `group_system` has full access | [GH/odoo/addons/base/security/ir.model.access.csv#L59-L65](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L59-L65) |

- **Note:** `rounding` need not be a power of ten, for example `0.05`. In that case `decimal_places` (2) does not capture the rounding step. Converting to minor units with `decimal_places` alone loses the step. This follows from the compute and is not a documented warning.

---

## O3. Version and health probe — **VERIFIED (code)**

| Endpoint | Auth | Response | Source |
|---|---|---|---|
| `/web/version` or `/json/version` | `auth='none'`: no API key needed and none is checked. No `methods=` restriction | `{"version_info": [19,0,0,"final",0,""], "version": "19.0"}` (shape from `release.version_info` / `release.version`) | [GH/addons/rpc/controllers/__init__.py#L23-L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/rpc/controllers/__init__.py#L23-L29); [release.py#L15-L17](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/release.py#L15-L17) |
| `/web/health` | `auth='none'` | `{"status":"pass"}` with 200. With `?db_server_status=1` it adds `db_server_status`, and returns 500 plus `"fail"` if Postgres is unreachable | [GH/addons/web/controllers/home.py#L173-L188](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/controllers/home.py#L173-L188) |
| `/web/webclient/version_info` | `type='jsonrpc'`, `auth='none'` | not traced | [GH/addons/web/controllers/webclient.py#L87-L88](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/controllers/webclient.py#L87-L88) |

- **None of these checks the API key.** The cheapest **authenticated** probe is any JSON-2 call, for example `res.users/search_read` filtered to the key's own user, or the plan's `purchase.order/search_read limit 1`.
- A dedicated "whoami" JSON-2 method is **UNVERIFIED**: none was searched for or found.
- `version_info[3]` is the release-level constant `FINAL`. Its JSON string form (`"final"`) is **UNVERIFIED**: `RELEASE_LEVELS` values were not printed.
- The `/doc` page per database is mentioned in [DOC]. Its auth and content were not checked.

---

## O4. `picking_type_id` on `purchase.order` (`purchase_stock`) — **VERIFIED**

| Fact | Source |
|---|---|
| `purchase_stock` extends `purchase.order` with `picking_type_id = fields.Many2one('stock.picking.type', 'Deliver To', required=True, default=_default_picking_type, domain="['|', ('warehouse_id', '=', False), ('warehouse_id.company_id', '=', company_id)]")` | [GH/addons/purchase_stock/models/purchase_order.py#L13-L25](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L13-L25) |
| Default: `_get_picking_type(company_id)` returns the first `stock.picking.type` with `code='incoming'` in that company's warehouse, falling back to one with no warehouse, then to archived ones | [purchase_stock/models/purchase_order.py#L16-L18](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L16-L18), [#L346-L352](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L346-L352) |
| Destination location used by receipts: `picking_type_id.default_location_dest_id` (dropship and warehouse cases differ) | [purchase_stock/models/purchase_order.py#L329-L341](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L329-L341) |

- The field exists **only when `purchase_stock` is installed**. Without it, `fields: ["picking_type_id"]` fails. The adapter should check field existence with `fields_get`.
  - The exact error raised for an unknown field in `fields` is **UNVERIFIED**. `read` documents `:raise ValueError: if a requested field does not exist` ([models.py#L3485](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L3485)), which over JSON-2 would be 500.
- Reading `stock.picking.type` needs stock access rights. Which group the API user needs is **UNVERIFIED**: the `stock` ACLs were not read.

---

## O5. `res.company.po_double_validation` / `po_double_validation_amount` — **VERIFIED (code)**; **OBSERVED (live, 2026-11-30, self-hosted CE 19)**: present in Community, `two_step` + amount 0 read by L1, a `Purchase / User` confirm lands in `to approve`

| Fact | Source |
|---|---|
| `po_double_validation = fields.Selection([('one_step',…),('two_step',…)], default='one_step')`, with **no `groups=`** attribute | [GH/addons/purchase/models/res_company.py#L16-L20](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/res_company.py#L16-L20) |
| `po_double_validation_amount = fields.Monetary('Double validation amount', default=5000)`, with **no `groups=`**. It is a Monetary on `res.company`. Its currency field was not traced; the expected default is `currency_id` (**UNVERIFIED**) | [res_company.py#L22-L23](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/res_company.py#L22-L23) |
| ACL: `res.company` is readable by `base.group_user`, `group_portal` and `group_public`; `group_erp_manager` has full access | [GH/odoo/addons/base/security/ir.model.access.csv#L42-L45](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L42-L45) |
| Record rules: employee, portal and public users see only `[('id','in', company_ids)]`; `group_erp_manager` sees all | [GH/odoo/addons/base/security/base_security.xml#L104-L132](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/base_security.xml#L104-L132) |
| How it is used: `_approval_allowed()` returns true when the policy is `one_step`, or when it is `two_step` and `amount_total < po_double_validation_amount` (converted from **`self.env.company.currency_id`** into the order currency at `date_order`), or when the user has `purchase.group_purchase_manager` | [GH/addons/purchase/models/purchase_order.py#L1257-L1266](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L1257-L1266) |
| Settings mirror: `res.config.settings.po_order_approval` / `po_double_validation(_amount)` are `related='company_id.…'` | [GH/addons/purchase/models/res_config_settings.py#L11-L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/res_config_settings.py#L11-L15) |

- **Rights needed:** an internal user (`base.group_user`) whose `company_ids` include the PO's company can `read` both fields through JSON-2. No purchase-specific group is needed to read them.
- **Code-level note:** the threshold conversion uses `self.env.company.currency_id`, the *current* company's currency, as the source currency. The amount field itself belongs to `self.company_id`. Whether that difference matters for a single-company API user is **UNVERIFIED**.

---

## O6. How `price_subtotal` and `amount_untaxed` are computed — **VERIFIED (code)** for untaxed and price-excluded cases; **PARTIAL** for price-included taxes

### Inputs and their precision

| Input | Definition | Precision effect | Source |
|---|---|---|---|
| `price_unit` | `fields.Float('Unit Price', required=True, min_display_digits='Product Price', …)` | `min_display_digits` with no `digits` sets `digits=False`. The column is then `numeric` with **no fixed scale**, and **no rounding is applied** on cache or write. "Product Price" affects **display only** | [GH/addons/purchase/models/purchase_order_line.py#L46-L48](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L46-L48); [GH/odoo/orm/fields_numeric.py#L69-L75](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L69-L75), [#L121-L133](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L121-L133), [#L156-L170](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L156-L170) |
| "Product Price" precision record | `decimal.precision` "Product Price", default `digits=2`. Since `price_unit` no longer uses it for storage, it plays **no part in the subtotal maths** in 19.0 | [GH/addons/product/data/product_data.xml#L19-L22](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/data/product_data.xml#L19-L22) |
| `discount` | `fields.Float('Discount (%)', min_display_digits='Discount')`. Same rule: not rounded | [purchase_order_line.py#L29-L33](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L29-L33) |
| `product_qty` | `fields.Float('Quantity', digits='Product Unit', required=True)`. **Rounded** to the "Product Unit" precision when cached and written. That precision's default value is **UNVERIFIED** (data file not read) | [purchase_order_line.py#L23](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L23); [fields_numeric.py#L166-L170](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L166-L170) |
| `price_subtotal`, `price_total` | `fields.Monetary(compute='_compute_amount', store=True)` | Monetary column: `float_repr(currency.round(value), currency.decimal_places)` | [purchase_order_line.py#L54-L56](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L54-L56); [fields_numeric.py#L264](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L264) |
| `tax_calculation_rounding_method` | On **`res.company`** (account addon): `Selection([('round_globally','Round per Tax'),('round_per_line','Round per Line')], default='round_globally')` | **Default is `round_globally`** | [GH/addons/account/models/company.py#L129-L132](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/company.py#L129-L132) |

### Line: `price_subtotal`

Code at [purchase_order_line.py#L123-L133](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L123-L133):

```python
base_line = line._prepare_base_line_for_taxes_computation()
AccountTax._add_tax_details_in_base_line(base_line, company)
AccountTax._round_base_lines_tax_details([base_line], company)
line.price_subtotal = base_line['tax_details']['total_excluded_currency']
```

1. **Base line.** `price_unit`, `quantity=product_qty`, `discount`, `tax_ids`, `currency_id = order.currency_id or company.currency_id`, `rate = order.currency_rate`.
   - Sources: [purchase_order_line.py#L135-L151](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L135-L151); loader at [GH/addons/account/models/account_tax.py#L1651-L1671](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1651-L1671).
2. **Tax details.** `rounding_method = company.tax_calculation_rounding_method` and `price_unit_after_discount = price_unit * (1 - discount/100)`. Then `tax_ids._get_tax_details(price_unit_after_discount, quantity, precision_rounding=currency.rounding, rounding_method)` ([account_tax.py#L1787-L1798](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1787-L1798)). Inside it:
   - `raw_base = quantity * price_unit`, and **only for `round_per_line`** it is rounded: `float_round(raw_base, precision_rounding=currency.rounding)` ([account_tax.py#L1259-L1261](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1259-L1261)).
   - Each tax amount is rounded per tax **only for `round_per_line`** ([account_tax.py#L1204-L1207](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1204-L1207)).
   - **No taxes (`tax_ids` empty):** `total_excluded = total_included = raw_base` ([account_tax.py#L1336-L1341](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1336-L1341)).
   - With taxes: `total_excluded = taxes_data[0]['base']`. For price-included taxes the base is `raw_base − Σ batch tax` ([account_tax.py#L1309-L1312](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1309-L1312), [#L1336-L1339](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1336-L1339)).
   - The result is stored as `raw_total_excluded_currency` ([account_tax.py#L1811-L1817](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L1811-L1817)).
3. **Rounding.** `_round_base_lines_tax_details` sets `total_excluded_currency = base_line['currency_id'].round(raw_total_excluded_currency)` ([account_tax.py#L2268-L2279](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2268-L2279)).
   - It also computes `delta_total_excluded_currency` (global-rounding adjustments, [#L2306-L2319](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2306-L2319)), but **`price_subtotal` reads `total_excluded_currency` only and ignores the delta**.

**Rule for an untaxed line (`tax_ids` empty), both rounding methods:**

```
price_subtotal = currency.round( price_unit × (1 − discount/100) × product_qty )
```

- Currency rounding uses `float_round(..., precision_rounding=currency.rounding)` with HALF-UP (see O2).
- The multiplication is done in Python `float`. Under `round_per_line` the value is rounded once in `_get_tax_details` and again by `currency.round`, which gives the same result.
- **The precision is the order currency's `rounding`, not "Product Price".** "Product Price" never enters the calculation.

**Price-excluded taxes:** the line's `total_excluded` is the base, `raw_base` (rounded first under `round_per_line`). `price_subtotal` is the same expression as the untaxed case.

**Price-included taxes:** the base is `raw_base − tax`, and tax amounts depend on the tax configuration (`_eval_tax_amount_price_included`). **PARTIAL:** the per-tax formulas were not traced.

### Order: `amount_untaxed`

Code at [GH/addons/purchase/models/purchase_order.py#L28-L44](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L28-L44):

```python
order_lines = order.order_line.filtered(lambda x: not x.display_type)
base_lines = [line._prepare_base_line_for_taxes_computation() for line in order_lines]
AccountTax._add_tax_details_in_base_lines(base_lines, order.company_id)
AccountTax._round_base_lines_tax_details(base_lines, order.company_id)
tax_totals = AccountTax._get_tax_totals_summary(base_lines=base_lines, currency=order.currency_id or order.company_id.currency_id, company=order.company_id)
order.amount_untaxed = tax_totals['base_amount_currency']
```

- **Section and note lines** (`display_type`) are excluded.
- **Summary.** `base_amount_currency += values['total_excluded_currency']` over the aggregated groups ([account_tax.py#L2825-L2836](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2825-L2836)). The aggregation **includes the delta**: `excluded_rounded_amount = tax_details['total_excluded'] + tax_details['delta_total_excluded']` per suffix ([account_tax.py#L2611-L2622](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2611-L2622)).
- **Where the delta comes from.** `_round_tax_details_base_lines` groups lines by `(currency, is_refund, computation_key)` ([#L2052-L2057](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2052-L2057)). In "excluded" mode it sets `delta = currency.round(Σ raw_total_excluded) − Σ total_excluded` and spreads the delta over the lines ([#L2082-L2128](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2082-L2128)).
  - Docstring example: two lines of 12.12 × 12.12 give a group total of 293.79, against a line sum of 146.89 + 146.89 = 293.78 ([#L2036-L2040](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2036-L2040)).
- **Results, untaxed or price-excluded lines, one currency** (derived from the code above):
  - **`round_per_line`:** each `raw_total_excluded` is already rounded, so the delta is 0 and **`amount_untaxed = Σ price_subtotal`**.
  - **`round_globally` (the default):** **`amount_untaxed = currency.round( Σ_lines price_unit × (1−disc/100) × qty )`**, which **can differ from `Σ price_subtotal`** by a few minor units. NetSuite-side totals (V2 in PLAN R3-§2b) must be compared against this rule, not against the sum of the lines.
- **Price-included taxes** ("included" or "mixed" mode, [#L2047-L2075](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_tax.py#L2047-L2075)): **PARTIAL**, not traced to a closed formula.
- **No sandbox run.** These rules come from reading code only. Golden values for T30 should be confirmed on live instance L1.

### Line: `is_downpayment` (C6-O1) — **VERIFIED (code)**

Constraint at [GH/addons/purchase/models/purchase_order_line.py#L105-L107](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L105-L107): an accountable line needs a product unless it is a down-payment line ("CHECK(display_type IS NOT NULL OR is_downpayment OR (product_id IS NOT NULL …").

- `product_id` and `product_uom_id` have no `required=True` (lines 43-44 of the same file).
- WF-01 reads `is_downpayment` in `LINE_FIELDS`. A down-payment line is kept (its `price_subtotal` counts), flagged `downpayment`, with `product_id`/`uom_id` = `""` when Odoo sends `false`.
- WF-01 does not support it: intake blocks the RFQ with `downpayment_line`; the executor blocks with the same code if a line turns into one after approval.
- **UNVERIFIED:** whether a down-payment line can exist on a `draft` or `sent` RFQ. `_create_downpayments` (`purchase_order.py#L744`) was not traced.

---

## L1 live run — **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**

`cargo test -p verzo-360-api --lib live_l1 -- --ignored --nocapture` → `test integrations::live::live_l1_odoo_read ... ok`. Run against `http://127.0.0.1:8069` with `LIVE_OUTBOUND_TRUSTED=127.0.0.1` ([SANDBOX.md §1b](../SANDBOX.md)), read bot `verzo-read-bot` (groups in [odoo-19-ops.md, LIVE probes](odoo-19-ops.md)), company 1, RFQ 1. This is a self-hosted Community DB, not a Custom-plan Odoo Online instance; the JSON-2 controller (`rpc`, auto-installed) and bearer auth behaved as [DOC] describes.

```text
=== OBSERVED L1: capability checks ===
[
  {
    "detail": null,
    "error_class": null,
    "key": "purchase_request.list",
    "ok": true
  },
  {
    "detail": null,
    "error_class": null,
    "key": "purchase_request.read",
    "ok": true
  },
  {
    "detail": null,
    "error_class": null,
    "key": "source_controls.read",
    "ok": true
  }
]
=== END L1 ===
```

```text
=== OBSERVED L1: res.company controls ===
[
  {
    "company_id": "1",
    "threshold_zero": true,
    "two_step": true
  }
]
=== END L1 ===
```

```text
=== OBSERVED L1: list_changed from epoch, limit 5 (write_date precision, O1) ===
{
  "items": [
    {
      "changed_at": "2026-11-29T19:32:40+00:00",
      "id": "1"
    }
  ],
  "next": null
}
=== END L1 ===
```

```text
=== OBSERVED L1: list_eligible_ids, limit 5 ===
[
  "1"
]
=== END L1 ===
```

```text
=== OBSERVED L1: read RFQ 1 (many2one shape, decimals, O6 totals) ===
{
  "found": [
    {
      "amount_tax": "50.57",
      "amount_total": "387.7",
      "amount_untaxed": "337.13",
      "buyer_id": "1",
      "company_id": "1",
      "currency_decimals": 2,
      "currency_id": "1",
      "currency_ref": "USD",
      "date_order": "2026-11-29 19:32:40",
      "id": "1",
      "labels": {
        "buyer:1": "OdooBot",
        "company:1": "My Company",
        "currency:1": "USD",
        "product:1": "Verzo Maize 50kg",
        "product:2": "Verzo Beans 25kg",
        "uom:1": "Units",
        "vendor:8": "Verzo Vendor One"
      },
      "lines": [
        {
          "date_planned": "2026-11-29 19:32:40",
          "id": "1",
          "price_unit": "25.5",
          "product_id": "1",
          "quantity": "10.0",
          "subtotal": "255.0",
          "tax_ids": [
            "2"
          ],
          "uom_id": "1"
        },
        {
          "date_planned": "2026-11-29 19:32:40",
          "id": "2",
          "price_unit": "18.25",
          "product_id": "2",
          "quantity": "4.5",
          "subtotal": "82.13",
          "tax_ids": [
            "2"
          ],
          "uom_id": "1"
        }
      ],
      "state": "draft",
      "vendor_id": "8"
    }
  ],
  "gone": []
}
=== END L1 ===
```

Other observations from the same DB:
- `/web/webclient/version_info`: `"server_version": "19.0-20261123"`, `"server_version_info": [19, 0, 0, "final", 0, ""]` (answers item 5).
- `write_date` in the ORM (`odoo shell`) holds microseconds (`2026-11-29 19:32:42.157477`); JSON-2 returns whole seconds (answers item 3).
- `decimal.precision` "Product Unit" = 2 digits on a fresh DB, read as admin; the read bot gets 403 on `decimal.precision` (answers item 10 for a fresh DB).
- The read bot (`stock.group_stock_user` + `purchase.group_purchase_user` + `account.group_account_readonly`) reads `stock.picking.type`. Which single group grants it was not isolated (item 8 partly answered).
- PO double validation: present in Community and enforced (a `Purchase / User` confirm → `to approve`). Blocks in [odoo-19-ops.md](odoo-19-ops.md).

---

## R5 (wave 2): G1, G4–G11

Retrieved 2026-12-01 from the same pinned commit `61d8ae93ae5d` (short form `GH/<path>#Lx` as above). Source only; nothing here was run live. Gaps go to the "UNVERIFIED (Odoo)" list below (#13 onward), each with the live gate from `WAVE2-PLAN.md` §5 that settles it. Fields already recorded in [odoo-19-ops.md](odoo-19-ops.md) (R2-O3, R2-O10, R3-F1, R3-F2) are referenced, not repeated.

**Not in CE source:** `account_reports` (the Trial Balance / General Ledger report engine) and `account_accountant` are absent from `odoo/odoo` at this commit (`addons/account_reports/__manifest__.py` and `addons/account_accountant/__manifest__.py` return 404). Any Trial Balance figure must come from `account.move.line` reads, not from an Odoo report call.

### G1. GL lines and chart of accounts (`account.move.line`, `account.account`) — **VERIFIED (code)**; combined effect of ACL + record rules UNVERIFIED (W2-L1)

`account.move.line` (file [GH/addons/account/models/account_move_line.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py)):

| Field | Definition | Stored | Source |
|---|---|---|---|
| `account_id` | `Many2one('account.account')`, `compute='_compute_account_id'`, `inverse`, `readonly=False`, `precompute=True`, `ondelete="restrict"`, `check_company=True`, domain `account_type != 'off_balance'` | yes | [#L95-L106](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L95-L106) |
| `account_code`, `account_name` | `related='account_id.code'` / `'account_id.name'` | no | [#L107-L108](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L107-L108) |
| `partner_id` | `Many2one('res.partner')`, `compute='_compute_partner_id'`, `inverse`, `readonly=False`, `precompute=True`, `ondelete='restrict'` | yes | [#L154-L159](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L154-L159) |
| `balance` | `Monetary`, `compute='_compute_balance'`, `readonly=False`, `precompute=True`, `currency_field='company_currency_id'` | yes | [#L127-L132](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L127-L132) |
| `debit`, `credit` | `Monetary`, `compute='_compute_debit_credit'`, `inverse`, `currency_field='company_currency_id'` | yes | [#L117-L126](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L117-L126) |
| `debit`/`credit` rule | Non-storno: `debit = balance if balance > 0 else 0`, `credit = -balance if balance < 0 else 0`. Storno lines (`is_storno`) swap the sides | — | [#L748-L755](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L748-L755) |
| `amount_currency` | `Monetary`, `compute='_compute_amount_currency'`, `inverse`, `readonly=False`, `precompute=True`; no `currency_field`, so it is in the line's `currency_id`. Help: "The amount expressed in an optional other currency if it is a multi-currency entry." | yes | [#L143-L146](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L143-L146) |
| `currency_id` | `Many2one('res.currency')`, `required=True`, `compute='_compute_currency_id'`, `readonly=False`, `precompute=True` (rule in R3-F1) | yes | [#L147-L152](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L147-L152) |
| `date` | `Date`, `related='move_id.date'`, `store=True`, `aggregator='min'` | yes | [#L70-L74](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L70-L74) |
| `parent_state` | `related='move_id.state'`, `store=True` (`draft`/`posted`/`cancel`) | yes | [#L69](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L69) |
| `company_id` | `Many2one`, `related='move_id.company_id'`, `store=True`, `readonly=True`, `precompute=True`, indexed | yes | [#L56-L59](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L56-L59) |
| `company_currency_id` | `related='move_id.company_currency_id'`, `store=True` (the currency of `balance`/`debit`/`credit`/`amount_residual`) | yes | [#L60-L63](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L60-L63) |
| `amount_residual` | `Monetary`, `compute='_compute_amount_residual'`, `store=True`, `currency_field='company_currency_id'`. Help: residual "expressed in the company currency" | yes | [#L247-L252](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L247-L252) |
| `amount_residual_currency` | Same compute, in the line's currency | yes | [#L253-L258](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L253-L258) |
| `reconciled` | `Boolean`, `compute='_compute_amount_residual'`, `store=True` | yes | [#L259](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L259) |
| residual rule | Only lines whose account has `reconcile` or type `asset_cash`/`liability_credit_card` get a residual; others get `amount_residual = 0` and `reconciled = False`. Residual = `balance − Σ partial(debit side) + Σ partial(credit side)`, rounded with the company currency; `reconciled` = both residuals are zero | — | [#L823](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L823), [#L862-L883](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L862-L883) |

`account.account` (file [GH/addons/account/models/account_account.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py)):

| Field | Definition | Stored | Source |
|---|---|---|---|
| `name` | `Char`, `required=True`, `translate=True` | yes | [#L33](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py#L33) |
| `code` | `Char(size=64)`, `compute='_compute_code'`, `search='_search_code'`, `inverse='_inverse_code'`. **Not stored.** The real column is `code_store = fields.Char(company_dependent=True)` | no | [#L39-L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py#L39-L40) |
| `code` rule | `_compute_code` (`@api.depends_context('company')`) reads `code_store` **as the root company of `env.company`**; `_search_code` searches `code_store` the same way. So the code a reader gets depends on the company in context; branches of one root share a code | — | [#L344-L364](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py#L344-L364) |
| `account_type` | `Selection`, `required=True`, stored compute, indexed. 19 keys: `asset_receivable`, `asset_cash`, `asset_current`, `asset_non_current`, `asset_prepayments`, `asset_fixed`, `liability_payable`, `liability_credit_card`, `liability_current`, `liability_non_current`, `equity`, `equity_unaffected`, `income`, `income_other`, `expense`, `expense_other`, `expense_depreciation`, `expense_direct_cost`, `off_balance` | yes | [#L44-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py#L44-L70) |
| `company_ids` | `Many2many('res.company')`, `required=True`, `depends_context=('uid',)`, default `env.company` | yes (m2m table) | [#L97-L99](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_account.py#L97-L99) |

Read rights and record rules (account module):

| Model | ACL (`perm_read=1`) | Record rules | Source |
|---|---|---|---|
| `account.move.line` | `account.group_account_readonly` 1,0,0,0 | Global rule "Entry lines" `[('company_id', 'in', company_ids)]`; group rule "Readonly Move Line" `[(1,'=',1)]` for `group_account_readonly`, read only | [csv#L39](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L39); [account_security.xml#L134-L138](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L134-L138), [#L273-L280](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L273-L280) |
| `account.move` | `account.group_account_readonly` (R2-O10) | Global `[('company_id', 'in', company_ids)]`; group rule "Readonly Move" `[(1,'=',1)]` | [csv#L37](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L37); [xml#L128-L132](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L128-L132) |
| `account.account` | `account.group_account_readonly` 1,0,0,0; also **`base.group_user` 1,0,0,0** | Global "Account multi-company" `[('company_ids', 'parent_of', company_ids)]` | [csv#L69-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L69-L70); [xml#L152-L156](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L152-L156) |
| `account.partial.reconcile`, `account.full.reconcile` | `account.group_account_readonly` read | — | [csv#L97](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L97), [#L100](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L100) |

- The readonly group's own comment: "Some modules (i.e. sale) restrict the access for some users. We want the readonly group to still have the read access on all moves" ([xml#L262-L263](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L262-L263)).
- **For SQL TB:** `balance`, `debit`, `credit`, `amount_residual` are company currency; `amount_currency` is line currency. Filter `parent_state = 'posted'`. `account.account.code` must be read with the intended company in `context` (rule above).

### G4. Vendor bill create (`account.move`, `move_type='in_invoice'`) — **PARTIAL**: fields and duplicate logic VERIFIED (code); create call shape and lookup behaviour UNVERIFIED (W2-L5)

File [GH/addons/account/models/account_move.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py).

| Fact | Source |
|---|---|
| `move_type`: `required=True`, `readonly=True` (UI), `default="entry"`. Must be sent as `in_invoice` in the create values | [#L143-L160](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L143-L160) |
| `create` refuses `state='posted'`: "You cannot create a move already in the posted state. Please create a draft move and post it after." `state` defaults to `draft` | [#L3915-L3917](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L3915-L3917), [#L130-L142](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L130-L142) |
| `journal_id`: `required=True` but a stored compute: if unset, `_search_default_journal` picks a `purchase` journal of the company (same-currency journal first) | [#L162-L169](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L162-L169), [#L898-L935](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L898-L935) |
| `date`: `required=True`, stored compute; `company_id`: stored compute | [#L123-L129](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L123-L129), [#L176-L181](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L176-L181) |
| `partner_id` and `invoice_date` are **not required at create**. `_post` refuses a bill without them: "The field 'Vendor' is required, please complete it to validate the Vendor Bill." / "The Bill/Refund date is required to validate this document." | [#L5607](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5607), [#L5669-L5676](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5669-L5676), [#L5680-L5691](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5680-L5691) |
| `invoice_line_ids`: `One2many('account.move.line', 'move_id')`, `copy=False`, domain `display_type in ('product', 'line_section', 'line_subsection', 'line_note')`; comment: "invoice_line_ids is just a subset of line_ids" | [#L366-L372](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L366-L372) |
| Line commands: `odoo.fields.Command` = `CREATE 0`, `UPDATE 1`, `DELETE 2`, `UNLINK 3`, `LINK 4`, `CLEAR 5`, `SET 6` (so a new line is `[0, 0, {…}]`). Line fields in R3-F1 | [GH/odoo/orm/commands.py#L11-L41](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/commands.py#L11-L41) |
| `ref`: `Char('Reference')`, `copy=False`, `tracking=True`, `index='trigram'`. **No uniqueness constraint.** | [#L117-L122](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L117-L122) |
| Only unique index on the model: `(name, journal_id) WHERE state = 'posted' AND name != '/'`. Plain index `_duplicate_bills_idx = (ref) WHERE move_type IN ('in_invoice', 'in_refund')` | [#L791-L799](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L791-L799) |
| Duplicate check is a **warning, not a block**: `duplicated_ref_ids` (non-stored compute) via `_fetch_duplicate_reference(matching_states=('draft','posted'))`. Same company, same `move_type`, same `currency_id`, same `commercial_partner_id` (or new move has none and match is draft), and either (1) same `ref` with no date or same invoice year, or (2) same partner + same non-zero `amount_total` + same `invoice_date` | [#L759-L762](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L759-L762), [#L2099-L2200](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L2099-L2200) |
| Its only automatic effect found: auto-post of bills is skipped with "Auto-post was disabled on this invoice because a potential duplicate was detected." `action_delete_duplicates` unlinks them on request | [#L5987-L5988](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5987-L5988), [#L6467-L6469](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L6467-L6469) |
| `invoice_origin`: `Char('Origin')`, `readonly=True` (UI), `copy=False`, help "The document(s) that generated the invoice." No index | [#L695-L701](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L695-L701) |
| `payment_reference`: `Char`, stored compute with inverse, `copy=False` | [#L468-L475](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L468-L475) |
| External ids: `ir.model.data` is `base.group_user` 0,0,0,0; full rights only for `base.group_erp_manager` | [GH/odoo/addons/base/security/ir.model.access.csv#L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L15), [#L19](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L19) |
| Write rights: `account.move` and `account.move.line` 1,1,1,1 for `account.group_account_invoice` | [account csv#L38](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L38), [#L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L40) |

**Lookup handle (derived from the rows above, not tested):** the code offers no unique key on bills. A candidate handle is `search_read` on `[('move_type','=','in_invoice'), ('partner_id','=',P), ('ref','=',R), ('company_id','=',C)]`, which uses the `ref` index. External ids need `group_erp_manager`, too broad for a least-privilege bot. `invoice_origin` is a free Char with no index. Whether two concurrent creates with the same `ref` both succeed is not blocked by any constraint found; W2-L5 must prove the at-most-once rule.

### G5. Partner tax id, email, ranks (`res.partner`) — **VERIFIED (code)**

| Field | Definition | Source |
|---|---|---|
| `vat` | `Char('Tax ID')`, indexed; help: "You can use '/' to indicate that the customer has no Tax ID." In `_synced_commercial_fields` (kept equal across a company and its contacts) | [GH/odoo/addons/base/models/res_partner.py#L237](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L237), [#L696-L700](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L696-L700) |
| `vat` validation | Only with module `base_vat`: it redefines `vat` with `inverse="_inverse_vat"`, which runs `_check_vat()` and can raise `ValidationError` | [GH/addons/base_vat/models/res_partner.py#L108](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_vat/models/res_partner.py#L108), [#L185-L186](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_vat/models/res_partner.py#L185-L186) |
| Same-VAT | `same_vat_partner_id` is a non-stored compute (a UI warning), **not a uniqueness constraint**; the model's only SQL constraint is "Contacts require a name" | [#L239](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L239), [#L451](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L451), [#L326-L329](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L326-L329) |
| `company_registry` | `Char('Company ID')`, stored compute, `readonly=False`; help: "It must be unique across all partners of a same country" (help text only; no constraint found in this file). A commercial field | [#L241-L242](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L241-L242), [#L686-L693](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L686-L693) |
| `email` | plain `Char()`; no format constraint in this file | [#L272](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L272) |
| `ref` | `Char('Reference')`, indexed (a free partner reference) | [#L218](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_partner.py#L218) |
| `customer_rank`, `supplier_rank` | `Integer`, `default=0`, `copy=False` (module `account`) | [GH/addons/account/models/partner.py#L608-L609](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/partner.py#L608-L609) |
| Rank rule | `_increase_rank(field, n)` accepts only these two fields; `account.move._post` raises the partner's and its commercial partner's rank per posted document | [partner.py#L809-L812](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/partner.py#L809-L812); [account_move.py#L5842-L5845](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5842-L5845) |

### G6. Vendor invoice number on a bill = `account.move.ref` — **VERIFIED (code)**

| Fact | Source |
|---|---|
| The bill form labels `ref` "Bill Reference", shown only for `in_invoice`, `in_receipt`, `in_refund` | [GH/addons/account/views/account_move_views.xml#L1046-L1048](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/views/account_move_views.xml#L1046-L1048) |
| The duplicate-bill check compares `ref` (G4) | [account_move.py#L2155-L2164](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L2155-L2164) |
| `account.move.line.ref` mirrors it: `related='move_id.ref'`, `store=True` | [account_move_line.py#L80-L84](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L80-L84) |
| A credit note made by the reversal wizard gets a **new** `ref`: "Reversal of: <bill name>[, reason]" (G11) | [GH/addons/account/wizard/account_move_reversal.py#L97-L99](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py#L97-L99) |

### G7. Item create (`product.template`) — **VERIFIED (code)**; create rights for the write bot UNVERIFIED (W2-L10)

| Fact | Source |
|---|---|
| `name`: `Char`, `required=True`, `translate=True` — the only required field without a default | [GH/addons/product/models/product_template.py#L48](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L48) |
| `type`: `Selection` `consu` ("Goods"), `service`, `combo`; `required=True`, `default='consu'`. There is no `product` value in 19 | [#L58-L69](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L58-L69) |
| `is_storable` (module `stock`): `Boolean('Track Inventory')`, stored compute, `readonly=False`, `default=False`; forced `False` when `type != 'consu'`. A stock-tracked item = `type='consu'` + `is_storable=True` | [GH/addons/stock/models/product.py#L846-L848](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L846-L848), [#L919-L920](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L919-L920) |
| `uom_id`: `required=True` with a default (`_get_default_uom_id`); `categ_id`: not required; `company_id`: optional (empty = shared) | [#L122-L125](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L122-L125), [#L85-L90](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L85-L90), [#L128-L129](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L128-L129) |
| `default_code` on the template: stored compute from the variant, inverse writes the variant. On `product.product`: `Char('Internal Reference')`, indexed. **No uniqueness constraint** (the variant model's only unique index is on `(product_tmpl_id, combination_indices)`) | [#L157-L159](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L157-L159), [#L447-L451](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L447-L451); [GH/addons/product/models/product_product.py#L45](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_product.py#L45), [#L131](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_product.py#L131) |
| `barcode` on the template: non-stored compute/inverse/search over the variant. On `product.product`: `Char`, `copy=False`, indexed | [product_template.py#L156](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_template.py#L156); [product_product.py#L55-L57](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_product.py#L55-L57) |
| Barcode uniqueness: Python `@api.constrains('barcode')` `_check_barcode_uniqueness`, **per company** (products with `company_id` in `(False, company)`), also against packaging barcodes; raises `ValidationError("Barcode(s) already assigned: …")` | [product_product.py#L264-L303](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_product.py#L264-L303) |
| Rights: `product.template` / `product.product` create only for `product.group_product_manager` in the product module; `base.group_user` reads | [GH/addons/product/security/ir.model.access.csv#L3](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/security/ir.model.access.csv#L3), [#L8](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/security/ir.model.access.csv#L8), [#L19](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/security/ir.model.access.csv#L19), [#L23](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/security/ir.model.access.csv#L23) |

- **Find-existing handle (derived):** `default_code` is indexed but not unique; `barcode` is unique per company by a Python check. Neither is enforced at the database level.

### G8. Draft sales order create (`sale.order`) — **VERIFIED (code)**; create call shape and salesman record rules UNVERIFIED (W2-L11)

| Fact | Source |
|---|---|
| `state` values (`SALE_ORDER_STATE`): `draft` "Quotation", `sent`, `sale` "Sales Order", `cancel`; field `readonly=True`, `default='draft'`. A plain create gives a draft | [GH/addons/sale/models/sale_order.py#L26-L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L26-L31), [#L71-L77](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L71-L77) |
| `partner_id`: `required=True`, `check_company=True` (the only required field without default or compute; `name`/`date_order` defaults in R3-F2) | [#L65-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L65-L70) |
| `company_id`: `required=True`, default `env.company` | [#L61-L64](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L61-L64) |
| `partner_invoice_id`, `partner_shipping_id`: `required=True` but stored precomputes (filled from the customer) | [#L154-L167](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L154-L167) |
| `pricelist_id`: stored precompute, "Unrequired company" | [#L188-L195](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L188-L195) |
| `client_order_ref`: `Char('Customer Reference')`, `copy=False`. No index, no uniqueness | [#L85](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L85) |
| `origin`: `Char('Source Document')`, help "Reference of the document that generated this sales order request". No index | [#L98-L100](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L98-L100) |
| `order_line`: `One2many('sale.order.line', 'order_id')`, `copy=True`; lines via `Command` tuples (G4) | [#L227-L231](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L227-L231) |
| Line: `product_id` not required in Python, but SQL check `_accountable_required_fields`: `display_type IS NOT NULL OR is_downpayment OR (product_id IS NOT NULL AND product_uom_id IS NOT NULL)` | [GH/addons/sale/models/sale_order_line.py#L20-L27](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L20-L27), [#L83-L88](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L83-L88) |
| Line: `name`, `product_uom_qty` (default 1.0), `price_unit` are `required=True` stored precomputes (filled from the product) | [#L121-L131](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L121-L131), [#L177-L181](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L177-L181) |
| Rights: `sale.order` create for `sales_team.group_sale_salesman` (1,1,1,0); lines 1,1,1,1. `account.group_account_invoice` has write but not create | [GH/addons/sale/security/ir.model.access.csv#L30-L32](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L30-L32), [#L39](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L39) |

- **Correlation field (derived):** `client_order_ref` is the customer's reference; `origin` is the source document. Neither is unique or indexed, so lookup is a plain `search` on `[('client_order_ref','=',X), ('partner_id','=',P)]`.

### G9. Unapplied amount on a payment (`account.payment`) — **PARTIAL**: fields VERIFIED (code); no single "unapplied" field exists; the derived read is UNVERIFIED (W2-L1)

File [GH/addons/account/models/account_payment.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py).

| Fact | Source |
|---|---|
| `move_id`: `Many2one('account.move', 'Journal Entry')`, `copy=False` | [#L17-L22](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L17-L22) |
| `state`: `draft`, `in_process`, `paid`, `canceled`, `rejected`; stored compute | [#L36-L48](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L36-L48) |
| `is_reconciled`, `is_matched`: stored `Boolean` computes of `_compute_reconciliation_status` | [#L50-L53](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L50-L53) |
| `is_reconciled` rule: zero amount → `True`; else it is `True` when the summed residual of the counterpart + write-off lines on reconcilable accounts is zero (`amount_residual` if payment currency = company currency, else `amount_residual_currency`). No outstanding account or no move → `False` | [#L474-L500](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L474-L500) |
| Counterpart lines = account type `asset_receivable` or `liability_payable` (or the company transfer account) | [#L212-L213](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L212-L213), [#L215-L233](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L215-L233) |
| `amount`: `Monetary`, payment currency; `amount_company_currency_signed`: stored | [#L98](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L98), [#L194-L195](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L194-L195) |
| `reconciled_invoice_ids`, `reconciled_bill_ids`: non-stored computes with search | [#L148-L151](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L148-L151), [#L159](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_payment.py#L159) |
| Lines back to the payment: `account.move.line.payment_id` = `related='move_id.origin_payment_id'`, stored | [account_move_line.py#L170-L176](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L170-L176) |
| Read rights: `account.payment` 1,0,0,0 for `account.group_account_readonly`; global rule `[('company_id','in',company_ids)]` | [account csv#L113](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L113); [account_security.xml#L218-L221](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L218-L221) |

- **Derived read (not tested):** unapplied = Σ `amount_residual` (or `amount_residual_currency`) of the payment's lines with `payment_id = X` and `account_id.account_type in ('asset_receivable','liability_payable')`. This mirrors the `is_reconciled` rule above.

### G10. Currency rates (`res.currency.rate`) — **VERIFIED (code)**

File [GH/odoo/addons/base/models/res_currency.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py).

| Fact | Source |
|---|---|
| `name`: `Date`, `required=True`, default today. **`name` is the rate date** | [#L353-L354](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L353-L354) |
| `rate`: `Float('Technical Rate')`, `digits=0`; help "The rate of the currency to the currency of rate 1" | [#L355-L360](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L355-L360) |
| `company_rate`: non-stored compute = `rate / (latest rate of the company's own currency)`; help "The currency of rate 1 to the rate of the currency." | [#L361-L367](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L361-L367), [#L428-L434](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L428-L434) |
| `inverse_company_rate`: non-stored compute = `1 / company_rate` | [#L368-L374](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L368-L374), [#L443-L447](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L443-L447) |
| **Orientation:** `res.currency.rate` (current) = `rate(currency) / rate(to_currency)` (default `to_currency` = company currency), shown as `'1 <to_currency> = <rate> <currency>'`. So `rate` = units of this currency per 1 unit of the base (company) currency | [#L148-L160](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L148-L160) |
| `currency_id` required; `company_id` default `env.company.root_id`; unique `(name, currency_id, company_id)` "Only one currency rate per day allowed!"; `CHECK (rate>0)` | [#L375-L386](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L375-L386) |
| Company scoping: `_check_company_id` refuses a rate on a branch ("Currency rates should only be created for main companies"); lookups use `company_id in (False, root company)`, last rate with `name <= date`, else the oldest rate, else `1.0` | [#L473-L477](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L473-L477), [#L120-L140](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L120-L140) |
| Read rights: `base.group_user` (and public, portal) 1,0,0,0; rule `['|', ('company_id','parent_of',company_ids), ('company_id','=',False)]` | [GH/odoo/addons/base/security/ir.model.access.csv#L62-L64](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L62-L64); [GH/odoo/addons/base/security/base_security.xml#L62-L66](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/base_security.xml#L62-L66) |

### G11. Returns and credit notes — **VERIFIED (code)**; JSON-2 call sequence and return values UNVERIFIED (W2-L13)

Stock return wizard `stock.return.picking` (TransientModel, file [GH/addons/stock/wizard/stock_picking_return.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py)):

| Fact | Source |
|---|---|
| Fields: `picking_id` (`stock.picking`), `product_return_moves` (One2many `stock.return.picking.line`, stored precompute from `picking_id`), `company_id` related | [#L103-L106](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L103-L106) |
| `default_get` sets `picking_id` from context `active_id` when `active_model == 'stock.picking'`; more than one id raises "You may only return one picking at a time." | [#L93-L101](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L93-L101) |
| Only `done` pickings: "You may only return Done pickings." (`_can_return` = `state == 'done'`) | [#L116](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L116); [GH/addons/stock/models/stock_picking.py#L2162-L2164](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L2162-L2164) |
| Line fields: `product_id` (required), `quantity` (`digits='Product Unit'`, required), `move_id`. The prefilled lines start at `quantity: 0` | [#L12-L17](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L12-L17), [#L134-L139](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L134-L139) |
| `action_create_returns()` (public) → `_create_return()`: copies the picking with the return type, `return_id` = original, `origin` "Return of <name>", runs `action_confirm` + `action_assign`; all-zero lines raise "Please specify at least one non-zero quantity." Returns an `ir.actions.act_window` with `res_id` = new picking | [#L163-L189](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L163-L189), [#L144-L161](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L144-L161), [#L212-L222](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L212-L222) |
| `action_create_returns_all()` sets each line to the delivered quantity minus already-returned quantity, then calls `action_create_returns` | [#L224-L239](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/wizard/stock_picking_return.py#L224-L239) |
| Link fields: `stock.picking.return_id` ("Return of") and `return_ids` | [stock_picking.py#L565-L567](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L565-L567) |
| Rights: wizard 1,1,1,0 and lines 1,1,1,1 for `stock.group_stock_user` | [GH/addons/stock/security/ir.model.access.csv#L50-L51](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L50-L51) |

Credit note wizard `account.move.reversal` (TransientModel, file [GH/addons/account/wizard/account_move_reversal.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py)):

| Fact | Source |
|---|---|
| Fields: `move_ids` (domain `state = 'posted'`), `new_move_ids`, `date` (default today), `reason`, `journal_id` (required, stored compute; help "If empty, uses the journal of the journal entry to be reversed."), `company_id` (required) | [#L15-L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py#L15-L29) |
| `default_get` reads `context['active_ids']` when `active_model == 'account.move'`; refuses mixed companies and unposted moves ("To reverse a journal entry, it has to be posted first.") | [#L67-L82](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py#L67-L82) |
| Reversal values: `ref` "Reversal of: <name>[, <reason>]", `invoice_date` = wizard date, `invoice_origin` copied, `auto_post` `at_date` if the date is in the future else `no` | [#L92-L109](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py#L92-L109) |
| `reverse_moves(is_modify=False)`; public wrappers `refund_moves()` (credit note only) and `modify_moves()` (credit note + new draft copy). Sets `new_move_ids`; returns an act_window with `res_id` when one move | [#L111-L181](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/wizard/account_move_reversal.py#L111-L181) |
| Type mapping `TYPE_REVERSE_MAP`: `out_invoice→out_refund`, `in_invoice→in_refund` (and back); `_reverse_moves` sets `move_type` from it and `reversed_entry_id` = original | [account_move.py#L59-L67](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L59-L67), [#L5527](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5527), [#L5546-L5550](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L5546-L5550) |
| `reversed_entry_id` ("Reversal of", indexed) and `reversal_move_ids` on `account.move` | [account_move.py#L629-L637](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L629-L637) |
| Rights: wizard 1,1,1,0 for `account.group_account_invoice` | [account csv#L121](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L121) |

- A credit note can also be created directly with `move_type='out_refund'` / `'in_refund'` (both are `move_type` values, R2-O3); then `reversed_entry_id` is not set (it is `readonly=True` in the UI). Whether create accepts `reversed_entry_id` over JSON-2 is UNVERIFIED (W2-L13).

---

## UNVERIFIED (Odoo)

1. Rate limits and idempotency for JSON-2: [DOC] is silent.
2. Live behaviour of everything above. No Custom-plan Odoo 19 instance is available (gate L1). **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". L1 green on self-hosted CE; a Custom-plan instance is still untested.
3. Whether `write_date` keeps sub-second digits in storage. The JSON output is whole seconds (verified). **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". Storage keeps microseconds.
4. The many2one output shape (`[id, name]`) under `load='_classic_read'` in 19.0 `_read_format`. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". `[id, "display_name"]`.
5. The JSON string form of `version_info[3]` (`FINAL`) from `/web/version`. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". `"final"` (from `/web/webclient/version_info`).
6. Any key-authenticated "whoami" or version method on JSON-2.
7. The exact error for an unknown name in `fields`. It is documented as `ValueError`, which would be HTTP 500 per the dispatcher.
8. The `stock.picking.type` read group the API user needs. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". The read bot's group set (`stock.group_stock_user` + `purchase.group_purchase_user` + `account.group_account_readonly`) can read it; the single group was not isolated.
9. The currency field of `res.company.po_double_validation_amount`, and the effect of `_approval_allowed` using `env.company` currency in multi-company setups.
10. The default digits of the "Product Unit" precision, which `product_qty` is rounded to. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)**: see "L1 live run". 2.
11. Closed-form `price_subtotal` and `amount_untaxed` with **price-included** taxes or fixed or group taxes.
12. Exact parity with Odoo's float maths.
    - **Verified:** `float_round` divides by the rounding step (inverting it when the step is below 1), then for HALF-UP adds an epsilon of `copysign(2**(log2(|x|)-50), x)` before Python `round()`. The code comment says the epsilon is there "to tip the tie-break in the right direction" ([GH/odoo/tools/float_utils.py#L104-L136](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/tools/float_utils.py#L104-L136)).
    - **Not verified:** that integer or decimal arithmetic in our code reproduces Odoo's float result in every case.
13. **R5 G1:** combined effect of the `account.move.line` / `account.account` ACLs with the global multi-company rules for a bot holding only `account.group_account_readonly`, and the value of `account.account.code` read over JSON-2 with and without `context.allowed_company_ids` (it is a non-stored compute at the root company). Gate **W2-L1**.
14. **R5 G1:** that a SQL trial balance over `account.move.line` (`parent_state='posted'`, Σ `balance` by `account_id`) equals Odoo's own figures. The Trial Balance report is `account_reports`, which is not in CE source. Gate **W2-L1**.
15. **R5 G4:** the exact JSON-2 `create` body for an `in_invoice` with `invoice_line_ids` Command tuples, which computed fields (`journal_id`, `account_id` on lines, `currency_id`) fill themselves, and the returned ids. Gate **W2-L5**.
16. **R5 G4:** at-most-once: no unique constraint on `ref` exists, so whether a retried create with the same `ref` + `partner_id` makes a second draft bill, and whether `search_read` on that domain finds the first one in time. Gate **W2-L5**.
17. **R5 G4/G6:** whether the write bot (`account.group_account_invoice`) can read `duplicated_ref_ids` over JSON-2 and what it returns for a just-created draft. Gate **W2-L5**.
18. **R5 G5:** whether `base_vat` is installed on target instances (it changes `vat` writes from free text to validated). The bot cannot read `ir.module.module` (admin-only, R2-O9), so this is settled by a partner write probe in **W2-L10**.
19. **R5 G7:** the least group that can create `product.template` besides `product.group_product_manager` (other modules' CSVs were not read), and the `is_storable` value on a JSON-2 create without `stock`. Gate **W2-L10**.
20. **R5 G8:** record rules for `sales_team.group_sale_salesman` (own documents only or all) on create and later lookup by `client_order_ref`. `sale` record rules were not read. Gate **W2-L11**.
21. **R5 G9:** the derived unapplied amount (Σ residual of the payment's receivable/payable lines) against the UI for a partly applied payment, in company and foreign currency. Gate **W2-L1 (read bot)**.
22. **R5 G10:** the live value and direction of `rate`/`company_rate`/`inverse_company_rate` read by the bot for one non-company currency, and whether non-stored `company_rate` can be read in `search_read`. Gate **W2-L1 (read bot)**.
23. **R5 G11:** the JSON-2 call sequence for both wizards (create the transient record with `context` `active_model`/`active_id(s)` or with explicit `picking_id` / `move_ids` + `company_id`, then call `action_create_returns` or `refund_moves` with `ids`), the act_window return shape, and whether a direct `create` of `in_refund`/`out_refund` accepts `reversed_entry_id`. Gate **W2-L13**.
24. **R5 all:** that every Odoo call above behaves the same on an Odoo Online **Custom** plan instance. Gate **W2-L14**.
