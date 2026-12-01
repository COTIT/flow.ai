# Zoho Inventory facts pack (Z0)

Retrieved 2026-11-30. This pack holds facts only. Each fact cites an official Zoho page. Anything a source does not state is marked **UNVERIFIED** and becomes a live gate **Z-L1..Z-L16** (listed at the end). No Zoho account was used: every behaviour below is the documented contract, not observed behaviour.

**Sources**
- **API reference:** module pages under `https://www.zoho.com/inventory/api/v1/<module>/`, written below as `ZI/<module>`. The module pages for `purchaseorders`, `purchasereceives`, `bills`, `items`, `locations`, `inventoryadjustments`, `transferorders`, `replenishment`, `salesorders`, `packages`, `shipmentorders` and `invoices` were downloaded on 2026-11-30 to `~/.verzo/research/zoho/<module>.{html,txt}` and read from there. Each page links a per-module OpenAPI file (`<module>.yml`, relative link), not read.
- **Re-read live on 2026-11-30 (WebFetch):** `ZI/introduction`, `ZI/oauth`, `ZI/errors`, `ZI/pagination`, `ZI/organizations`, the Self Client pages (`ZA/self-client/overview`, `ZA/self-client/authorization-code-flow` = `https://www.zoho.com/accounts/protocol/oauth/self-client/<page>.html`), pricing (`https://www.zoho.com/inventory/pricing/`), pricing comparison (`https://www.zoho.com/inventory/pricing-comparison/`), webhooks KB (`https://www.zoho.com/us/inventory/kb/automation/create-webhook.html`).
- **Research report:** `~/.verzo/research/erp-research-2026-11-30.md` (data). Where this pack repeats a report claim that the live re-read could not confirm, it says so.

**What each verdict means**
- **VERIFIED:** read directly in the cited source.
- **PARTIAL:** some of it is verified and the rest is listed as UNVERIFIED.
- **UNVERIFIED:** no official statement was found.
- **DOC CONFLICT:** two official statements disagree; the live gate decides.

---

## 0. Transport (shared) — **VERIFIED**, two gaps

| Aspect | Fact | Source |
|---|---|---|
| Root endpoint | "https://www.zohoapis.com/inventory/v1" | [ZI/introduction](https://www.zoho.com/inventory/api/v1/introduction/) |
| Version path | Every module page example uses `/inventory/v1/<module>`. The introduction's invoice example uses `/inventory/v3/invoices`. **Which is current for which module: UNVERIFIED (Z-L16).** Verzo uses `v1` (all module pages). | ZI/introduction; ZI/purchaseorders etc. |
| Data centres (API host) | US `.com` → `https://www.zohoapis.com/inventory/`; EU `.eu`; India `.in`; Australia `.com.au`; Japan `.jp`; Canada `.ca`; China `.com.cn`; Saudi Arabia `.sa` (same pattern `https://www.zohoapis.<dc>/inventory/`) | ZI/introduction |
| `organization_id` | "The parameter organization_id along with the organization ID should be sent in with every API request". Every module example sends it as a **query parameter** (`…/purchaseorders?organization_id=10234695`) and every operation lists `organization_id string (Required)` under **Query Parameters** | ZI/introduction; ZI/purchaseorders |
| Finding the org id | "The organization_id can be obtained from the GET /organizations API's JSON response." | ZI/introduction |
| Auth header | "Access Token can be passed only in header and cannot be passed in the request param." Header `Authorization`, value `Zoho-oauthtoken {access_token}` | [ZI/oauth](https://www.zoho.com/inventory/api/v1/oauth/) |
| Request body | Create/update examples send `content-type: application/json` with a JSON object body | ZI/purchaseorders (Deluge/cURL examples) |
| Success envelope | `{"code": 0, "message": "success", "<object>": {...}}`; e.g. `"purchase_order": {…}` for GET one PO, `"organizations": [ … ]` for the org list | ZI/introduction; ZI/purchaseorders "Retrieve a Purchase Order" |
| Error envelope | `{"code": 1002, "message": "Invoice does not exist."}` (only example given) | [ZI/errors](https://www.zoho.com/inventory/api/v1/errors/) |

---

## 1. OAuth 2.0 — **PARTIAL**

### 1a. Registered client flow ([ZI/oauth](https://www.zoho.com/inventory/api/v1/oauth/))

| Step | Fact |
|---|---|
| Register | "go to https://accounts.zoho.com/developerconsole and click on `Add Client ID`"; you get a `Client ID` and `Client Secret` |
| Authorize | `GET https://accounts.zoho.com/oauth/v2/auth?` with `scope` (mandatory), `client_id` (mandatory), `state` (optional), `response_type=code` (mandatory), `redirect_uri` (mandatory), `access_type` (optional: `offline` or `online`), `prompt` (optional, e.g. `Consent`). "`online` access_type gives your application only the access_token which is valid for one hour." |
| Grant code | "this code is valid for 60 seconds" |
| Token | `POST https://accounts.zoho.com/oauth/v2/token?` with `code`, `client_id`, `client_secret`, `redirect_uri`, `grant_type=authorization_code` (all mandatory), `scope`, `state` (optional). "In the response, you will get both `access_token` and `refresh_token`." Access token expiry is "as given in `expires_in`" |
| Refresh token | "The `refresh_token` is permanent and will be used to regenerate new `access_token`". "The maximum limit is 20 refresh tokens per user. If this limit is crossed, the first refresh token is automatically deleted to accommodate the latest one." |
| Refresh | `POST https://accounts.zoho.com/oauth/v2/token?` with `refresh_token`, `client_id`, `client_secret`, `redirect_uri`, `grant_type=refresh_token` |
| Revoke | `POST https://accounts.zoho.com/oauth/v2/token/revoke?token=<access or refresh token>` |
| Accounts hosts | "The API URLs in this section should be modified, based on your domain": US `https://accounts.zoho.com/`, EU `https://accounts.zoho.eu/`, IN `https://accounts.zoho.in/`, AU `https://accounts.zoho.com.au/`, CA `https://accounts.zohocloud.ca/`. **JP, CN and SA accounts hosts are not listed: UNVERIFIED.** |

### 1b. Self Client (no redirect, one-time consent) ([ZA/self-client/overview](https://www.zoho.com/accounts/protocol/oauth/self-client/overview.html), [ZA/self-client/authorization-code-flow](https://www.zoho.com/accounts/protocol/oauth/self-client/authorization-code-flow.html))

| Step | Fact |
|---|---|
| Use | To "fetch data from your own Zoho account"; "you will be the resource owner and there will be no end-user authorization required." |
| Create | API Console → "GET STARTED" → Self Client "CREATE NOW" → "CREATE" → "OK"; Client ID and Client Secret are under the "Client Secret" tab |
| Grant code | Scope field: "Use commas to separate multiple scopes." Time duration: "Select an expiry time for the authorization code. By default, it is 3 minutes." Then "Copy or download the authorization code." |
| Exchange | `POST {accounts-server-url}/oauth/v2/token` with `client_id`, `client_secret`, `grant_type=authorization_code`, `code`. **No `redirect_uri` is listed** for the Self Client exchange |
| Response | `access_token` ("Validity: 1 hour"), `refresh_token` ("This token won't expire"), `api_domain` ("The domain the app needs to make service API requests to", example `https://www.zohoapis.in`), `token_type` (`Bearer`), `expires_in` (example `3600`) |
| Refresh response | Holds `access_token`, `api_domain`, `token_type`, `expires_in`; no new `refresh_token` |
| Client-credentials variant | "A refresh token won't be provided" in that flow. Verzo does not use it |

- **UNVERIFIED (Z-L2):** that a Self Client grant with `ZohoInventory.*` scopes yields a refresh token that works on `/inventory/v1`; whether the refresh call needs `redirect_uri` for a Self Client; whether `api_domain` always equals the org's data-centre API host.
- **UNVERIFIED (Z-L2):** error bodies of the token endpoint (invalid/revoked refresh token, wrong client secret, wrong data centre). No Zoho page read states them.

### 1c. Scopes — **DOC CONFLICT**

| Fact | Source |
|---|---|
| Format `ZohoInventory.<scope>.<ACTION>`, actions `CREATE`, `UPDATE`, `READ`, `DELETE`; "Multiple scopes … separated by commas"; example `ZohoInventory.FullAccess.all` | ZI/oauth |
| Exact strings on the module pages: `ZohoInventory.purchaseorders.READ`, `ZohoInventory.purchasereceives.READ`, `ZohoInventory.bills.READ`, `ZohoInventory.items.READ`, `ZohoInventory.salesorders.READ`, `ZohoInventory.packages.READ`, `ZohoInventory.shipmentorders.READ`, `ZohoInventory.invoices.READ`, `ZohoInventory.transferorders.READ`, `ZohoInventory.inventoryadjustments.READ`, `ZohoInventory.settings.READ` (locations, organizations) | ZI/<module> "OAuth Scope" lines; ZI/organizations |
| The OAuth page's scope table names modules differently (e.g. "purchaseorder", "purchase receives", "composite items") and has no per-module `ALL` action | ZI/oauth |

- **Which spelling the server accepts: UNVERIFIED (Z-L2).** Verzo requests the module-page spellings above, READ only.

---

## 2. Limits — **VERIFIED**, with a **DOC CONFLICT** on daily numbers

| Limit | Fact | Source |
|---|---|---|
| Per minute | "You can make 100 requests per minute per organization." | ZI/introduction |
| Per day (introduction page) | Free 1000, Standard 2000, Professional 5000, Premium 10000, Enterprise 10000 requests/day | ZI/introduction |
| Per day (comparison page) | Free 1000, Standard 2500, Professional 5000, Premium 7500, Enterprise 10000 calls/day | [pricing-comparison](https://www.zoho.com/inventory/pricing-comparison/) |
| Concurrency | "Free Plan - 5 concurrent calls"; "Paid Plans - 10 concurrent calls (soft limit)" | ZI/introduction |
| Over limit | HTTP **429** for rate, daily and concurrency limits | ZI/introduction |
| Code 44 | "For security reasons your organization has been blocked as it have exceeded the maximum number of requests" (per-minute) | ZI/introduction |
| Code 45 | "The API call for this organization has exceeded the maximum call rate limit of 1000." (per-day) | ZI/introduction |
| Code 1070 | "You have reached the maximum number of in process requests allowed. Kindly try again after some time." (concurrency) | ZI/introduction |

- Free = 1,000/day on both pages; Standard and Premium differ (DOC CONFLICT). Verzo budgets for the lower figure.
- **UNVERIFIED (Z-L8):** a `Retry-After` (or any rate) header; how long a code-44 block lasts; the daily reset time and time zone; whether token refresh calls count against the org limit.

---

## 3. Errors — **PARTIAL**

| HTTP | Doc meaning ([ZI/errors](https://www.zoho.com/inventory/api/v1/errors/)) |
|---|---|
| 200 | "Success" |
| 201 | "Created" |
| 400 | "Bad request" — "Usually because of malformed parameter or missing parameter." |
| 401 | "Unauthorized (Invalid AuthToken)" |
| 404 | "URL Not Found" |
| 405 | "Method Not Allowed" |
| 429 | "Too many requests" |
| 500 | "Server error" |

- Error codes documented anywhere read: `1002` ("Invoice does not exist.", errors page example), `44`, `45`, `1070` (§2). No full code list is published on the pages read.
- **UNVERIFIED (Z-L9):** HTTP status and body for a missing scope (403 is not in Zoho's list), a wrong `organization_id`, an unknown record id (404 or 400 with 1002-style code), an expired access token (401 body code), and whether a 2xx can carry `code != 0`.

---

## 4. Pagination — **PARTIAL**

| Fact | Source |
|---|---|
| `page` ("By default first page will be listed"), `per_page` ("paginated to 200 items by default") | [ZI/pagination](https://www.zoho.com/inventory/api/v1/pagination/) |
| Response node `page_context`: `{"page": 2, "per_page": 25, "has_more_page": false}` | ZI/pagination |
| Most list operations repeat "per_page … Default value is 200"; item masters (`GET /itemmasters`) say default 25 | ZI/purchaseorders, ZI/items |
| Maximum `per_page` | **not stated: UNVERIFIED (Z-L10)**. Verzo sends 200 |

---

## 5. Organizations — **VERIFIED** ([ZI/organizations](https://www.zoho.com/inventory/api/v1/organizations/))

- `GET /organizations` and `GET /organizations/{organization_id}`, scope `ZohoInventory.settings.READ`.
- List response fields: `organization_id` (string, e.g. `"10229182"`), `name`, `currency_id`, `currency_code` (`"USD"`), `currency_symbol`, `price_precision` (`2`), `time_zone` (`"PST"`), `is_default_org`, `plan_type` (`130`), `plan_name` (`"PROFESSIONAL"`), `plan_period` (`"Monthly"`).
- Get-one response adds `date_format` (`"dd MMM yyyy"`) and has **no** plan fields.
- `time_zone` is an abbreviation in the example (`PST`), not an IANA name. Its exact value set: **UNVERIFIED (Z-L16)**.

---

## 6. Purchase orders — **PARTIAL** ([ZI/purchaseorders](https://www.zoho.com/inventory/api/v1/purchaseorders/))

### 6a. Operations

| Operation | Scope |
|---|---|
| `POST /purchaseorders` (query `ignore_auto_number_generation`: "This mandates the purchase order number") | `purchaseorders.CREATE` |
| `GET /purchaseorders` (query: `organization_id`, `page`, `per_page` **only**) | `purchaseorders.READ` |
| `GET /purchaseorders/{purchaseorder_id}` | `purchaseorders.READ` |
| `PUT /purchaseorders/{id}`, `DELETE /purchaseorders/{id}` | UPDATE (PUT, per its section), DELETE |
| `POST …/{id}/status/issued`, `POST …/{id}/status/cancelled` | `purchaseorders.CREATE` |
| `POST …/{id}/submit` ("Submit a purchase order for approval workflow"), `POST …/{id}/approve` ("Approve a submitted purchase order"), `POST …/{id}/reject` (argument `reason`, "Max-length [500]"), `POST …/{id}/approve/final` ("Mark a submitted purchase order as final approved, bypassing the remaining approval sequence") | `purchaseorders.UPDATE` |
| `POST /purchaseorders/submit`, `POST /purchaseorders/approve` (query `purchaseorder_ids`, comma-separated) | `purchaseorders.UPDATE` |
| `GET /items/transactions/purchaseorders?item_id=` (status filter, sort `vendor_name`/`date`/`purchaseorder_number`) | `purchaseorders.READ` ([ZI/items](https://www.zoho.com/inventory/api/v1/items/)) |

- Create marks `vendor_id`, `line_items` and `purchaseorder_number` "(Required)"; the number is mandated when `ignore_auto_number_generation=true`. Whether it is required otherwise: **UNVERIFIED** (only matters for Z-L14).

### 6b. Fields read by Verzo (GET one; attribute table + response example)

| Field | Type (attribute table) | Example value |
|---|---|---|
| `purchaseorder_id` | string | `4815000000044972` (JSON **number**) |
| `purchaseorder_number`, `reference_number` | string | `"PO-00002"`, `"REF-P-00002"` |
| `date`, `expected_delivery_date` | string | `"2015-05-28"` |
| `status` | string | `"Partially_Received"` |
| `billed_status` | integer | `1` |
| `vendor_id`, `vendor_name` | string | number / `"Molly"` |
| `currency_id`, `currency_code`, `exchange_rate` | string, string, double | number, `"USD"`, `1` |
| `location_id` (header) | string | `"460000000038080"` (JSON **string**) |
| `sub_total`, `tax_total`, `total` | (example only) | `244`, `29`, `350` |
| `price_precision` | (example only) | `2` |
| `created_time`, `last_modified_time` | (example only) | `"2015-05-28T00:00:00.000Z"` |
| `line_items[]`: `line_item_id`, `item_id`, `quantity` (double), `quantity_received` (double), `purchase_rate` (double), `bcy_rate` (double), `item_total` (double), `unit` (string), `location_id`, `tax_id`, `tax_percentage` | see type | `"quantity": 2, "quantity_received": 2, "unit": "qty"` |
| `purchasereceives[]`: `receive_id`, `receive_number`, `date`, `notes`, `line_items[]` (same line shape as the PO) | array | `"receive_number": "PR-00002"` |
| `bills[]`: `bill_id`, `bill_number`, `status`, `date`, `due_date`, `total`, `balance` | array ("Bills raised for purchase order") | `"status": "Partially_Received"` |

- **DOC CONFLICT (Z-L5):** the attribute table describes `quantity_received` as "Quantity invoiced of the line item."
- **No billed quantity per PO line is documented.** Billed quantity must come from bill lines (§8).
- **Status values (Z-L6):** the item-transactions filter lists `draft, issued, closed, received, partially_received, billed, partially_billed, cancelled, drop_shipped, pending_approval, approved`; the GET example returns `"Partially_Received"` (capitalised). The PO page itself lists no allowed values. The example `bills[].status` is also `"Partially_Received"`, which looks like a copy error. Verzo compares statuses case-insensitively and stores the raw string.

---

## 7. Purchase receives — **PARTIAL** ([ZI/purchasereceives](https://www.zoho.com/inventory/api/v1/purchasereceives/))

| Fact | Detail |
|---|---|
| Create | `POST /purchasereceives?organization_id=…&purchaseorder_id=…` ("Pass purchaseorder_id as a query parameter"); `line_items` (Required) with `line_item_id` = "Purchase order line item ID to map this receive line item" and `quantity`; optional `bill_line_items[{bill_item_id, quantity}]`; `status` `in_transit`/`received`; `reference_number` "Max-length [50]" |
| List | `GET /purchasereceives` with `filter_by` (`ReceiveDate.*`, `Status.All/InTransit/Received/Billed/PartiallyBilled`), `status` (`in_transit, received, billed, partially_billed`), `vendor_id`, `from_date`/`to_date` (`yyyy-MM-dd`), `sort_column` (`receive_date, created_time, last_modified_time, purchaseorder_number, purchasereceive_number`), `location_id`, `purchaseorder_number` (+ `_startswith`, `_contains`), `page`, `per_page` (200). **No `purchaseorder_id` filter is documented** |
| Get one | `GET /purchasereceives/{purchasereceive_id}` |
| Approval | `POST …/{id}/submit`, `…/approve`, `…/reject` |
| Status setters | `POST …/{id}/setstatusasreceived`, `…/setstatusasintransit` (+ bulk) |
| Header fields | `purchaseorder_id`, `purchaseorder_number`, `receive_id`, `receive_number`, `date` (`yyyy-MM-dd`), `status`, `received_status` (`draft, in_transit, received`), `billed_status` (`billed, partially_billed, unbilled`), `is_billed`, `location_id`, `vendor_id`, `total_quantity_received` (double), `bills[]` |
| Line fields | `line_item_id` ("Unique ID generated by the server for each line item"), `item_id`, `quantity` (double), `unit`, `rate`, `item_total`, `warehouse_id`, `bill_line_items[]` |

- **UNVERIFIED (Z-L5):** in a GET response, whether a receive line's `line_item_id` is the PO line id (as on create) or the receive's own line id; how an `in_transit` receive counts in the PO line's `quantity_received`; partial-quantity and over-receipt rules.
- The response example shows `"status": "open"` / `"approved"` / `"received"` on different objects; the full `status` set is **UNVERIFIED (Z-L6)**.

---

## 8. Bills — **PARTIAL** ([ZI/bills](https://www.zoho.com/inventory/api/v1/bills/))

| Fact | Detail |
|---|---|
| Operations | `POST /bills`, `GET /bills` (query `page`, `per_page` **only**), `GET /bills/{bill_id}`, `PUT`, `DELETE`, `POST …/status/open`, `…/status/void`, `…/submit`, `…/approve`, `…/approve/final`, `…/reject`, bulk submit/approve. Scopes `bills.*` |
| Create required | `vendor_id`, `bill_number`, `date`, `due_date`, `line_items` |
| PO link (header) | `purchaseorder_id` ("Unique ID generated by the server for the Purchase Order") |
| PO line link | line `purchaseorder_item_id` ("Unique ID generated for a line item in the Purchase Order") |
| Receive link | line `receive_line_items[{receive_item_id, quantity}]`: "Received items mapped to this bill line item … When a bill is mapped to received items, receive_line_items is also returned." |
| Line fields | `line_item_id`, `item_id`, `rate`, `bcy_rate`, `quantity`, `item_total`, `unit`, `tax_id`, `tax_percentage` (example `"rate": 6, "quantity": 5, "item_total": 290`) |
| Header money | `currency_id`, `currency_code`, `exchange_rate`, `price_precision`, `total`, `balance` |

- **UNVERIFIED (Z-L5):** that a bill created from a PO in the UI fills `purchaseorder_item_id` on each line; that `receive_line_items` appears when the bill is converted from a receive.
- **UNVERIFIED (Z-L6):** the bill `status` set (examples `"paid"`; status endpoints `open`, `void`; approval states). Whether a draft or pending-approval bill exists and how it should count.
- Vendor credits (refunds) are not in this pack. Their effect on billed quantity: **UNVERIFIED** (out of Z scope).

---

## 9. Items and stock per location — **PARTIAL** ([ZI/items](https://www.zoho.com/inventory/api/v1/items/))

| Fact | Detail |
|---|---|
| List | `GET /items` with `page`, `per_page` (200), `filter_by` (`Status.*`, `ItemType.*`, incl. `Status.Lowstock`), `sort_column` (`name, sku, rate, purchase_rate, created_time, last_modified_time, reorder_level, stock_on_hand`), `sort_order` (`A`/`D`), `last_modified_time` ("Filter items modified after the given date and time. Format yyyy-MM-ddTHH:mm:ssZ"), `location_id`, `warehouse_id` |
| Get one | `GET /items/{item_id}`; bulk `GET /itemdetails` |
| Item stock | `stock_on_hand` (string, "Current available stock in your location"), `available_stock` (string), `actual_available_stock` (string); example `"stock_on_hand": 50` (JSON number) |
| Per location | `locations[]` ("Location-level stock details") with `location_id`, `location_name`, `location_stock_on_hand` (string), `location_available_stock` (string), `location_actual_available_stock` (string); example values are `""` |
| Reorder | `reorder_level` (double), example `5` |
| Variants | `GET /itemvariants`, `GET /itemmasters` (newer item model; `last_modified_time` "on or after this UTC datetime") |

- **DOC CONFLICT (Z-L4, Z-L12):** stock fields are typed `string` but the example sends a number; `location_*` examples are empty strings. Verzo parses either an exact decimal string or a JSON number token and treats `""` as unknown (NULL), never zero.
- **UNVERIFIED (Z-L12):** whether `GET /items` (list) carries `locations[]` or only `GET /items/{id}` does; the unit of the stock numbers (item's base unit assumed by no source).

## 10. Locations — **VERIFIED** ([ZI/locations](https://www.zoho.com/inventory/api/v1/locations/))

- `POST /settings/locations/enable`, `POST /locations`, `GET /locations`, `GET /locations/{location_id}`, `PUT`, `DELETE`, `…/active`, `…/inactive`, `…/markasprimary`, `GET …/{id}/users`. Scope `ZohoInventory.settings.*`.
- Plans: Free 2 locations, Standard 2, Professional 4, Premium 6, Enterprise 10 ([pricing-comparison](https://www.zoho.com/inventory/pricing-comparison/)).

---

## 11. Sales orders, packages, shipments, invoices — **PARTIAL**

| Object | Facts | Source |
|---|---|---|
| Sales orders | `GET /salesorders` query: `page`, `per_page` (200), `salesorder_ids` ("Maximum of 200 sales order IDs") — **no date, status or modified filter documented**. GET one returns line `quantity_invoiced`, `quantity_packed`, `quantity_shipped` (double), `invoices[]` (`invoice_id, invoice_number, status, date, due_date, total, balance`), `packages[]` (`package_id, package_number, status, shipment_id, shipment_status, shipment_date, …`), `purchaseorders`. Status endpoints `status/confirmed`, `status/void`, `status/fulfilled`, `status/unfulfilled`; approval `submit/approve/approve/final/reject` | [ZI/salesorders](https://www.zoho.com/inventory/api/v1/salesorders/) |
| SO statuses | item-transactions filter: `draft, pending_approval, approved, confirmed, overdue, shipped, partially_shipped, fulfilled, void, drop_shipped, partially_invoiced, invoiced, onhold, closed, backordered` | ZI/items |
| Packages | `GET /packages` with `sort_column` (`…|date|created_time|last_modified_time|…`), `filter_by` `Status.All|NotShipped|Shipped|Delivered`, `date_start/date_end`, `shipment_date_start/end`; create requires `salesorder_id` (query), `date`, `line_items` | [ZI/packages](https://www.zoho.com/inventory/api/v1/packages/) |
| Shipment orders | `POST /shipmentorders` (requires `package_ids`, `salesorder_id`, `date`, `delivery_method`, `shipment_number`, `tracking_number`), `GET/PUT/DELETE /shipmentorders/{id}`, `POST …/status/delivered`. **No list operation documented** | [ZI/shipmentorders](https://www.zoho.com/inventory/api/v1/shipmentorders/) |
| Invoices | `GET /invoices` with `date` (`yyyy-mm-dd`; the variants text names `due_date_*`, a doc slip), `due_date`, `status` (`sent, draft, overdue, paid, void, unpaid, partially_paid, viewed`), `customer_id`, `sort_column` (`customer_name, invoice_number, date, due_date, total, balance, created_time`), `page`, `per_page` (200). Line `salesorder_item_id` ("the unique ID(line_item_id) … for the line item in sales order"). Example `"total": 40.6`, `"last_modified_time": "2013-11-18"` (a date, not a datetime) | [ZI/invoices](https://www.zoho.com/inventory/api/v1/invoices/) |

- **UNVERIFIED (Z-L13):** `quantity_shipped` vs `quantity_packed` meaning (shipped = delivered or handed over); whether an invoice header names its sales order; `last_modified_time` format on invoices.

## 12. Adjustments, transfer orders, replenishment — **VERIFIED (operations only; not used in Z waves)**

- Inventory adjustments: CRUD + approval; create requires `date`, `reason`, `adjustment_type`, `line_items[{item_id, quantity_adjusted}]` ([ZI/inventoryadjustments](https://www.zoho.com/inventory/api/v1/inventoryadjustments/)).
- Transfer orders: CRUD, `intransit`, `markastransferred`, approval; create requires `transfer_order_number`, `date`, `from_location_id`, `to_location_id`, `line_items[{item_id, name, quantity_transfer}]` ([ZI/transferorders](https://www.zoho.com/inventory/api/v1/transferorders/)).
- Replenishment: `/replenishments…` ([ZI/replenishment](https://www.zoho.com/inventory/api/v1/replenishment/)). Not read in detail.

---

## 13. Change detection — **PARTIAL**

| Object | Documented way to find changes |
|---|---|
| Items, item variants, item masters | `last_modified_time` filter (on/after UTC datetime) |
| Purchase receives, packages | `sort_column=last_modified_time` (no "since" filter) |
| Invoices | `date` / `due_date` filters, `sort_column=created_time` |
| Purchase orders, bills, sales orders | **none** (`page`/`per_page` only; SO also `salesorder_ids`) |
| Webhooks | Workflow-rule webhooks (§15), Premium+ per the research report |

- **UNVERIFIED (Z-L7):** whether PO, bill and SO lists accept `sort_column=last_modified_time&sort_order=D` or a `last_modified_time` filter (not documented on their pages); whether a new receive or bill changes the PO's `last_modified_time`; whether list rows carry `last_modified_time`.

## 14. Numbers, ids, money — **DOC CONFLICT**

| Fact | Source |
|---|---|
| Ids are typed `string` in attribute tables, but most response examples send them as JSON **numbers** (`"purchaseorder_id": 4815000000044972`); some as strings (`"location_id": "460000000038080"`, `"organization_id": "10229182"`) | ZI/purchaseorders, ZI/organizations |
| One example id is `"image_id": 2077500000000002000`, above 2^53, so a float parser would change it | ZI/purchaseorders, ZI/bills |
| Money and quantities are typed `double` (`rate`, `quantity`, `exchange_rate`, `reorder_level`); examples are plain JSON numbers (`350`, `40.6`) | ZI/purchaseorders, ZI/invoices |
| `price_precision` (e.g. `2`) is sent on the org and on each document | ZI/organizations, ZI/purchaseorders |
| No page states a decimal-encoding rule (exact text vs binary double) | — |

- **UNVERIFIED (Z-L3, Z-L4):** the live wire type of every id Verzo reads; whether amounts ever arrive with binary-double artefacts (e.g. `0.30000000000000004`); rounding of `item_total` vs `quantity × rate`.
- **Verzo rule (from CLAUDE.md, not from Zoho):** parse every number token as exact decimal text (`serde_json` `arbitrary_precision` → `rust_decimal`), keep ids as exact digit text, never `f64`. Money becomes Postgres `numeric`; any conversion to integer cents happens in SQL.

## 15. Webhooks — **PARTIAL** ([KB create-webhook](https://www.zoho.com/us/inventory/kb/automation/create-webhook.html))

- Created under Settings → "+ New Webhook"; methods POST, PUT, DELETE; body "Default Payload" (JSON of all module parameters), x-www-form-urlencoded, or Raw; "Authorization Type": "Self-Authorization or Connections"; custom headers; query parameters "like Auth Token, Security Token, API Key".
- The KB page names no plan. The research report read the comparison page as webhooks and custom functions **Premium and Enterprise only**; the 2026-11-30 WebFetch re-read could see "Unlimited" in two of five columns but not map them. **Plan gating: UNVERIFIED (Z-L1, by looking at the plan screen).**
- No signing secret, retry policy or timeout is documented: **UNVERIFIED** (Z-L15; not needed while Verzo polls).

## 16. Plans and test org — **PARTIAL**

| Fact | Source |
|---|---|
| Prices per org/month billed annually: Standard $29, Professional $79, Premium $129, Enterprise $249; Free plan "50 orders", "1 user", "2 locations" | [pricing](https://www.zoho.com/inventory/pricing/) |
| "Enjoy your risk-free, 14-day free trial by signing up"; "After the trial period, you can continue using the forever-free plan"; "We'll get in touch with you to extend your trial." No credit-card statement | pricing FAQ |
| POs / bills per month: Free 20/20, Standard 300/300, Professional 1500/1500, Premium 3000/3000, Enterprise 7500/7500; users 1/2/2/2/7 | pricing-comparison |
| Purchase and sales approvals: Professional and above (research report; the WebFetch re-read could not see per-plan cells) | research report; pricing-comparison |
| Inventory and Books share one organization when joined; bills and invoices sync both ways (search-snippet only) | research report: `https://www.zoho.com/us/books/kb/integrations/data-sync.html` |

- **UNVERIFIED (Z-L1):** that signup is self-serve without a card or sales call; what the trial unlocks (approvals, webhooks); that the org drops to Free (not locked) after 14 days; `plan_name` values during trial and Free.
- **UNVERIFIED (Z-L11):** submit/approve behaviour and error when approvals are not enabled or the plan lacks them.

---

## 17. Per-module OpenAPI files (read 2026-11-30) — **VERIFIED (schema)**

Read with WebFetch and checked by grep on the raw YAML: `https://www.zoho.com/inventory/api/v1/<module>/<module>.yml` for `purchaseorders`, `purchasereceives`, `bills`, `items`, `salesorders`, `organizations` (all `openapi: 3.0.0`). Written below as `YML/<module>`.

| Fact | Source |
|---|---|
| `servers: - url: https://www.zohoapis.com/inventory/v1` | YML/purchaseorders |
| Security scheme `Zoho_Auth`, `type: oauth2`, scopes spelled `ZohoInventory.<module>.<ACTION>` with module names `purchaseorders`, `purchasereceives`, `bills`, `items`, `salesorders`, `invoices`, `settings` (e.g. `ZohoInventory.purchaseorders.READ: Read Purchaseorders`). This settles the spelling Verzo requests (§1c); acceptance by the server stays Z-L2 | YML/* `securitySchemes` |
| **Ids (Z-L3, schema):** `purchaseorder_id`, `line_item_id`, `item_id`, `vendor_id`, `currency_id`, `bill_id`, `receive_id`, `purchaseorder_item_id`, `receive_item_id`, `salesorder_id`, `location_id`, `organization_id` are all `type: string`. YAML examples are mostly unquoted digits (`example: 4815000000044972`, a YAML integer) and quoted for `location_id` (`'460000000038080'`) and `organization_id` (`'10229182'`) | YML/purchaseorders, YML/purchasereceives, YML/bills, YML/items, YML/salesorders, YML/organizations |
| **Statuses (Z-L6):** none of the six files has an `enum:`. `status` is `type: string` with examples only: PO `Partially_Received`, bill `paid`, SO `fulfilled`; PO `billed_status` `type: integer` (`1`); SO package `shipment_status` example `3` | same |
| Money and quantities: `type: number, format: double` (`quantity`, `quantity_received`, `total`, `sub_total`, `bcy_rate`, `purchase_rate`, `item_total`, `quantity_shipped`, `quantity_invoiced`, `stock_on_hand`, `reorder_level`); `price_precision` is `type: number, format: double` (example `2`) | same |
| Per-location stock: `location_stock_on_hand`, `location_available_stock` are `type: string`, example `''` | YML/items |
| `last_modified_time`: `type: string`, examples `2015-05-28T00:00:00.000Z` (PO, SO), `2015-05-29T00:00:00.000Z` (bill); no `format` | YML/purchaseorders, YML/bills, YML/salesorders |
| **List rows (Z-L7, schema):** `list-all-purchase-orders-response` rows carry `purchaseorder_id, status, purchaseorder_number, date, currency_code, price_precision, total, created_time, last_modified_time, receives, …`; `list-all-bills-response` rows carry `bill_id, purchaseorder_id, status, …, created_time, last_modified_time`; `list-all-sales-orders-response` rows carry `salesorder_id, status, date, quantity, quantity_invoiced, quantity_packed, quantity_shipped, currency_code, total, created_time, last_modified_time` | YML/purchaseorders, YML/bills, YML/salesorders |
| **Items (Z-L12, schema):** `list-all-the-items-response` rows have no `locations` and no stock fields (they do have `last_modified_time`); `bulk-fetch-item-details-response` (`GET /itemdetails`) and `retrieve-an-item-response` include `locations` | YML/items |
| `GET /purchaseorders` query parameters: `page` (default 1), `per_page` (default 200), `organization_id` (required). No filter or sort parameter | YML/purchaseorders |

What this settles and what stays open:
- **Z-L3:** the documented contract is "ids are strings". Whether the server sends JSON strings or JSON numbers stays a live gate; the parser accepts both (§14 rule).
- **Z-L6:** no status set is published anywhere read; stays a live gate. Verzo compares case-insensitively and stores the raw text.
- **Z-L7:** list rows carry `last_modified_time` per the schema, so a full list read can detect changed POs, bills and SOs without a filter. Filter/sort support and whether receives or bills bump the PO time stay live.
- **Z-L12:** per-location stock comes from `GET /itemdetails` or `GET /items/{id}`, not from `GET /items`. Units stay live.

---

## 18. R5 (wave 2): G5–G11

Read 2026-12-01 with curl (pages and per-module OpenAPI files, grep on both). Module pages `https://www.zoho.com/inventory/api/v1/<module>/`; OpenAPI file `<module>/<module>.yml`, written `YML/<module>`. New modules use hyphenated slugs (taken from the docs' own left-hand navigation): `contacts`, `contact-persons`, `customer-payments`, `currency`, `salesreturns`, `credit-notes`, `vendor-credits`, `purchase-returns`. The unhyphenated guesses (`customerpayments`, `creditnotes`, `vendorcredits`, `purchasereturns`, `currencies`, `vendorpayments`) return HTTP 404. G1–G4 and G12 are not Zoho.

### G5. Contacts: tax id, email, contact type — **PARTIAL** (tax ids are edition-specific)

| Fact | Source |
|---|---|
| One `contacts` module for customers and vendors: `POST/GET /contacts`, `GET/PUT/DELETE /contacts/{contact_id}`, `…/active`, `…/inactive`, `…/address`. Scope `ZohoInventory.contacts.*` | [ZI/contacts](https://www.zoho.com/inventory/api/v1/contacts/), YML/contacts |
| `contact_type`: "Allowed values are `customer` and `vendor`". Create requires only `contact_name` | YML/contacts (`create-a-contact-request`) |
| Tax-registration fields, each tagged `x-node_available_in` (edition): `gst_no` (in) "15 digit GST identification number of the customer/vendor"; `gst_treatment` (in); `vat_reg_no` (uk, Avalara, mx) "VAT Registration number … between 2 and 12 characters"; `vat_treatment` (uk); `tax_reg_no` (mx) "12 digit Tax Registration number" (Mexico RFC); `tax_treatment` (mx); `tax_regime`, `legal_name` (mx) | YML/contacts |
| `tax_id` is **not** a registration number: "ID of the tax or tax group that can be collected from the contact" (us, in), typed `boolean` with a numeric example (a doc slip). `is_taxable`, `tax_exemption_id` (us, ca, au) | YML/contacts |
| **No generic (edition-free) tax-number field** is documented; no US/CA/AU/other-edition registration field | YML/contacts |
| Create/update accept `gst_no`, `vat_reg_no`, `tax_reg_no`; `get-contact-response` lists `gst_no` but **not** `vat_reg_no`/`tax_reg_no` | YML/contacts |
| Email: list rows (`list-contacts-response`) carry `email`; GET one carries it only inside `contact_persons[]` (`first_name`, `email`, `is_primary_contact`, …). Contact persons also have their own module `/contacts/contactpersons…` | YML/contacts; [ZI/contact-persons](https://www.zoho.com/inventory/api/v1/contact-persons/) |
| List filters: `contact_name`, `company_name`, `email`, `phone`, `search_text`, `filter_by` (`Status.All/Active/Inactive/Duplicate/Crm`), `sort_column` (`…, created_time, last_modified_time`). **No `contact_type` filter and no tax-number filter** | YML/contacts |

- **UNVERIFIED:** whether GET one returns `vat_reg_no`/`tax_reg_no` on UK/MX orgs; which field holds a tax number on a US/global edition (none documented); whether list `email` is the primary contact person's. Gate: fold into **W2-L8** (read the vendor of the created bill) and **W2-L11** (read the customer of the created SO); no W2 gate is dedicated to G5.

### G6. Bills: vendor invoice number — **DOC CONFLICT / UNVERIFIED** (which field Verzo should use)

| Fact | Source |
|---|---|
| Create requires `vendor_id`, `bill_number`, `date`, `due_date`, `line_items` (also §8) | YML/bills (`create-a-bill-request`), [ZI/bills](https://www.zoho.com/inventory/api/v1/bills/) |
| `bill_number`: "Bill number of Purchase Order." example `BL-00002` | YML/bills |
| `reference_number`: "Reference number for the Bill." example `PO-00003` (optional on create) | YML/bills |
| Both appear on create, update, GET one and list rows | YML/bills |
| No `ignore_auto_number_generation` on bills (unlike PO/SO); `bill_number` is caller-supplied and required | YML/bills (0 matches) |
| `GET /bills` query: `page`, `per_page` only — **no filter by `bill_number` or `reference_number`** | YML/bills |
| No duplicate check, uniqueness rule or "duplicate" error is documented (0 matches for "duplicate" on page and YML) | ZI/bills, YML/bills |

- Neither description says "vendor's invoice number". The plan's assumption "Zoho `reference_number`" is **not** supported by the doc; `bill_number` is the required, caller-set document number and the likelier home for the vendor's invoice number. **UNVERIFIED (W2-L8):** which field the UI labels "Bill#"/vendor invoice; whether a repeated `bill_number` for the same vendor is refused, warned or accepted; how to find a bill by number (list has no filter, so a full list scan of `bill_number`/`reference_number` is the only documented lookup).

### G7. Items create — **VERIFIED** (one DOC CONFLICT on item masters)

| Fact | Source |
|---|---|
| `POST /items`: only `name` is "(Required)"; schema `required: [name]` | [ZI/items](https://www.zoho.com/inventory/api/v1/items/), YML/items (`create-an-item-request`) |
| Optional: `rate` ("Sales price"), `purchase_rate`, `unit` (string), `unit_id`, `item_type` (`inventory, sales, purchases, sales_and_purchases`; `inventory` if in a group), `product_type` (`goods` or `service`), `sku`, `upc`, `ean`, `isbn`, `part_number`, `track_inventory`, `can_be_sold`, `can_be_purchased`, `is_taxable`, `tax_id`, `purchase_account_id`, `inventory_account_id`, `reorder_level`, `locations`, `vendor_id`, `hsn_or_sac`, `custom_fields` | YML/items |
| `sku`: "This is unique for every item in the Inventory." | ZI/items, YML/items |
| Find-existing: `GET /items` accepts `sku` ("Filter by exact SKU"), `sku_startswith/_contains`, `name`, `name_startswith/_contains`, `search_text`, `item_ids` | YML/items |
| **DOC CONFLICT:** newer `POST /itemmasters` — page marks `item_master_name`, `unit`, `variant_name`, `rate` "(Required)"; YML `required: [item_master_name, unit]` | ZI/items, YML/items (`create-an-item-master-request`) |

- **UNVERIFIED (W2-L10):** error code/body for a duplicate `sku` (uniqueness is stated, enforcement shape is not); defaults when `item_type`/`product_type`/`unit` are omitted; whether `track_inventory` needs `inventory_account_id`; whether `name` must be unique.

### G8. Sales orders create — **PARTIAL** (same number rule conflict as PO §6a)

| Fact | Source |
|---|---|
| `POST /salesorders` required: `customer_id`, `salesorder_number`, `line_items` (page "(Required)" and YML `required`) | [ZI/salesorders](https://www.zoho.com/inventory/api/v1/salesorders/), YML/salesorders |
| Query `ignore_auto_number_generation`: "Ignore auto sales order number generation … This mandates the sales order number." | YML/salesorders |
| `salesorder_number`: "This is unique for each sales order." `reference_number`: "Reference number of the Sales Order" (optional) | YML/salesorders |
| Line items: no sub-field is marked required; documented `item_id`, `name`, `description`, `rate`, `quantity`, `unit`, `tax_id`, `item_total`, … | ZI/salesorders |
| Other create fields: `date`, `shipment_date`, `location_id`, `exchange_rate`, `pricebook_id`, `salesperson_id`, `is_inclusive_tax`, `discount`, `shipping_charge`, `adjustment`, `custom_fields`, `billing_address_id`, `shipping_address_id`, India GST fields | YML/salesorders |
| `GET /salesorders` query: `page`, `per_page`, `salesorder_ids` only — **no filter by `reference_number` or number** (also §11) | YML/salesorders |

- **DOC CONFLICT:** `salesorder_number` is "Required", yet `ignore_auto_number_generation` implies auto-numbering when omitted. **UNVERIFIED (W2-L11):** create without `salesorder_number`; duplicate-number reply; whether `reference_number` is unique (not documented); correlation lookup (only a list scan or a remembered `salesorder_id`).

### G9. Unapplied payment amount — **PARTIAL** (customer side only; no vendor payments module)

| Fact | Source |
|---|---|
| Customer payments exist: `POST/GET /customerpayments`, `GET/PUT/DELETE /customerpayments/{payment_id}`, `PUT /customerpayment/{id}/customfields`. Scope `ZohoInventory.customerpayments.*` | [ZI/customer-payments](https://www.zoho.com/inventory/api/v1/customer-payments/), YML/customer-payments |
| `unused_amount`: "Amount which is not used for invoice payment yet." `type: number, format: double`; in list rows, GET one, create and update responses | YML/customer-payments |
| Create requires `customer_id`, `payment_mode`, `amount`, `invoices` (`invoice_id`, `amount_applied`); also `bank_charges`, `exchange_rate`, `reference_number` | YML/customer-payments |
| List filters: `customer_name`, `reference_number`, `date`, `amount`, `notes`, `payment_mode`, `filter_by` (`PaymentMode.*`), `sort_column`, `search_text` | YML/customer-payments |
| **No vendor payments module** in the Inventory API: not in the docs navigation, `vendorpayments`/`vendor-payments` 404, no `vendorpayment` string in any downloaded page. Bills carry a read-only `payments[]` ("Payment details for the Bill": `payment_id`, `bill_payment_id`, `payment_mode`, `payment_number`, `date`, …) | YML/bills |
| Unapplied credits: credit note `balance` "The unapplied credits."; vendor credit `balance` "Balance in the Vendor Credit" | YML/credit-notes, YML/vendor-credits |

- **UNVERIFIED:** vendor-side unapplied payments (not in the Inventory API; may need the Zoho Books API on the shared org, §16, out of this pack); whether `unused_amount` is in payment or base currency. No W2 gate covers G9; proposed: add a payment read to **W2-L13** (credits/refunds) or a new gate.

### G10. Currencies and exchange rates — **PARTIAL**

| Fact | Source |
|---|---|
| `POST/GET /settings/currencies`, `GET/PUT/DELETE /settings/currencies/{currency_id}`. Scope `ZohoInventory.settings.*`. List filter `filter_by=Currencies.ExcludeBaseCurrency` | [ZI/currency](https://www.zoho.com/inventory/api/v1/currency/), YML/currency |
| Fields: `currency_id`, `currency_code`, `currency_name`, `currency_symbol`, `price_precision`, `currency_format`, `is_base_currency`; list rows also `exchange_rate` ("Foreign Exchange rate for the currency.", example `0`) and `effective_date` | YML/currency |
| **No exchange-rate endpoint** (`…/exchangerates`) is documented: the currency YML has only the two paths above, and "exchangerate" has 0 matches on the page | YML/currency, ZI/currency |
| Document orientation: bills and SOs `exchange_rate` "Exchange rate of the currency, with respect to the base currency."; `bcy_rate` "Item rate in the organization's base currency." Customer payment `exchange_rate`: "The payment amount would be the multiplicative product of the original amount and the exchange rate." | YML/bills, YML/salesorders, YML/customer-payments |

- The payments wording implies base = foreign × `exchange_rate` (base units per one foreign unit); the bill/SO wording does not state a direction. **UNVERIFIED:** orientation on bills/SOs (check `bcy_rate = rate × exchange_rate` on a foreign-currency document); rate history (only the current rate is exposed). No W2 gate covers G10; proposed: create the **W2-L8** bill in a foreign currency and read `exchange_rate`/`bcy_rate`.

### G11. Returns and credits — **PARTIAL**

| Object | Facts | Source |
|---|---|---|
| Sales returns | `POST/GET /salesreturns`, `GET/PUT/DELETE /salesreturns/{salesreturn_id}`, `POST/GET /salesreturnreceives…`. Create: "Sales return can be created for all the shipped units of the items in a sales order"; query `salesorder_id` (YML `required: false`); body `salesreturn_number` (RMA), `date`, `reason`, `location_id`, `custom_fields`, `line_items` (**Required**: `item_id`, `salesorder_item_id`, `quantity`, `non_receive_quantity`, `location_id`). Response: `salesreturn_status` (example `approved`), `receive_status` (`received`), `refund_status` (`refunded`), `creditnotes[]` (`creditnote_id`, `creditnote_number`, `status`). Scope `salesreturns.*` | [ZI/salesreturns](https://www.zoho.com/inventory/api/v1/salesreturns/), YML/salesreturns |
| Credit notes | `/creditnotes` CRUD, `void`, `status/draft`, `converttoopen`, `submit/approve/reject`, `…/invoices` (apply to invoices), `…/refunds`. Create requires `customer_id`, `date`, `creditnote_number`, `line_items`; query `invoice_id`, `ignore_auto_number_generation`. From a sales return, lines need `invoice_id`, `invoice_item_id`, `is_item_shipped`, `is_returned_to_stock`, `salesreturn_item_id` (doc text). `balance` = unapplied credits. Scope `creditnotes.*` | [ZI/credit-notes](https://www.zoho.com/inventory/api/v1/credit-notes/), YML/credit-notes |
| Purchase returns | `/purchasereturns` CRUD, `status/open|void|fulfilled|unfulfilled`, bulk `status/closed|reopen`. "Can be created standalone or from a purchase order". Create requires `date`, `vendor_id`, `line_items` (line `quantity` required; `po_item_id` "Unique ID of the corresponding purchase order line item"); `purchasereturn_number`, `reference_number` (max 100), `reason`; query `ignore_auto_number_generation`. List `filter_by` `Status.All|Draft|Confirmed|Void|Closed` | [ZI/purchase-returns](https://www.zoho.com/inventory/api/v1/purchase-returns/), YML/purchase-returns |
| Vendor credits | `/vendorcredits` CRUD, `status/open|void`, `submit/approve`, `…/bills` (apply to bills), `…/refunds`. Create requires `vendor_id`; query `bill_id` ("Bill Associated with the Vendor Credit"), `ignore_auto_number_generation`; body `vendor_credit_number`, `reference_number`, `date`, `exchange_rate`, `line_items`. `balance` field. **Scope is `ZohoInventory.debitnotes.*`**, not `vendorcredits` | [ZI/vendor-credits](https://www.zoho.com/inventory/api/v1/vendor-credits/), YML/vendor-credits |

- **UNVERIFIED (W2-L13):** sales return without `salesorder_id` (YML says optional; the description says "in a sales order"); full status sets; whether creating a sales return auto-creates a credit note; that `po_item_id` links a purchase return to the PO and caps quantity; whether a vendor credit made with `bill_id` auto-applies to the bill; that the `debitnotes` scope spelling is accepted.

---

## UNVERIFIED (Zoho) — live gates

A gate passes only when its `#[ignore]` test in `apps/api/src/integrations/live.rs` runs green against the test org and the observed blocks are copied into this pack (same rule as L1..L16).

| Gate | What it proves | Test | Blocks |
|---|---|---|---|
| **Z-L1** | Free org + 14-day trial by self-signup, no card; plan screen shows which plan gates approvals and webhooks; `GET /organizations` `plan_name` during trial and after | `live_zl1_zoho_org_and_plan` | production claim; D-Z9 |
| **Z-L2** | Self Client + `ZohoInventory.<module>.READ` scopes (module-page spelling) give a refresh token; refresh without `redirect_uri`; `api_domain` equals the DC table; token-endpoint error bodies (bad secret, revoked token) | `live_zl2_zoho_self_client_refresh` | ZW1 auth |
| **Z-L3** | Wire type of `purchaseorder_id`, `line_item_id`, `bill_id`, `receive_id`, `item_id`, `location_id`, `currency_id` (schema says string, §17; examples are numbers; any > 2^53) | `live_zl3_zoho_id_types` | ZW1 parser |
| **Z-L4** | Money and quantity encoding (exact decimal text or double artefacts); `item_total` vs `quantity × rate` rounding; stock string format | `live_zl4_zoho_number_encoding` | ZW2/ZW3 amounts |
| **Z-L5** | Triad links: PO line `quantity_received` meaning; receive line `line_item_id` in GET = PO line id or own id; bill line `purchaseorder_item_id` filled for a bill made from the PO; `receive_line_items` when made from a receive; `in_transit` receive counting | `live_zl5_zoho_triad_links` | ZW3 production claim |
| **Z-L6** | Full status strings and casing for PO, receive, bill (incl. draft / pending_approval / void) | `live_zl6_zoho_statuses` | ZW3 draft/void rules |
| **Z-L7** | `sort_column=last_modified_time` / `last_modified_time` filter on PO, bill, SO lists; PO `last_modified_time` bumped by a receive or bill (list rows carry the field per §17) | `live_zl7_zoho_change_detection` | ZW3 scan cost |
| **Z-L8** | 429 bodies for codes 44/45/1070; any `Retry-After`; daily reset time; token calls counted or not | `live_zl8_zoho_rate_limits` (sends ≤ 110 calls in one minute to a 1-row list; run once) | ZW1 backoff values |
| **Z-L9** | Status + body for missing scope, wrong `organization_id`, unknown id, expired token. **GUESSED in the fake** (`providers/zoho/fake.rs`): 401 body `{"message": "Unauthorized (Invalid AuthToken)"}` and token-refusal body `{"error": "invalid_client"}`; the client classifies by HTTP status only and copies a token `error` field into the detail when one is present (else names the status) | `live_zl9_zoho_error_shapes` | ZW1 error map |
| **Z-L10** | Largest accepted `per_page` | `live_zl10_zoho_per_page_max` | page sizing |
| **Z-L11** | PO submit/approve/reject on a trial Professional org; error on Free | `live_zl11_zoho_po_approval` | only if Zoho becomes a WF-01 approval target |
| **Z-L12** | Units of `location_stock_on_hand`; that `GET /itemdetails` returns `locations[]` as its schema says (§17: the `GET /items` list schema has none) | `live_zl12_zoho_stock_locations` | Zoho WF-04 read |
| **Z-L13** | SO line `quantity_shipped`/`quantity_invoiced` semantics after package → shipment → invoice; invoice ↔ SO link | `live_zl13_zoho_sales_quantities` | Zoho WF-05 template |
| **Z-L14** | Caller-set `purchaseorder_number` with `ignore_auto_number_generation=true`: duplicate refused or accepted; any PO list filter by number | `live_zl14_zoho_po_number_uniqueness` | only if Zoho becomes a WF-01 target |
| **Z-L15** | Webhook signing, retries, timeouts (Premium) | none yet | webhooks (out of scope) |
| **Z-L17** | `GET /itemdetails`: largest `item_ids` count per call; reply for an unknown or deleted id (left out, or an error) | `live_zl17_zoho_itemdetails_batch` | Zoho WF-04 batch size (25 until then) |
| **Z-L16** | `/inventory/v1` vs `/v3` for the modules used; org `time_zone` value set; JP/CN/SA accounts hosts | `live_zl16_zoho_paths_and_zones` | DC list, report time zone |
| **W2-L8 (Zoho)** | R5 G6/G10/G5: create a bill with `bill_number` + `reference_number` and a foreign `currency_id`; repeat the same `bill_number` for the same vendor (refused or accepted); find it by list scan; read `exchange_rate`/`bcy_rate` orientation; read the vendor's tax-number and email fields | plan gate W2-L8 | WF-13 Zoho target |
| **W2-L10 (Zoho)** | R5 G7: `POST /items` with `name` only (defaults for `item_type`, `product_type`, `unit`); duplicate `sku` reply; `GET /items?sku=` finds it | plan gate W2-L10 | WF-15 Zoho side |
| **W2-L11 (Zoho)** | R5 G8/G5: SO create without `salesorder_number` vs `ignore_auto_number_generation=true`; duplicate number reply; `reference_number` uniqueness; correlation by list scan; read the customer's tax-number/email fields | plan gate W2-L11 | WF-16 Zoho side |
| **W2-L13 (Zoho)** | R5 G11/G9: sales return with/without `salesorder_id`; status sets; credit note from sales return; purchase return with `po_item_id`; vendor credit with `bill_id` and `debitnotes` scope; customer payment `unused_amount` currency (proposed addition; no W2 gate covers G9) | plan gate W2-L13 | WF-22 Zoho side |
