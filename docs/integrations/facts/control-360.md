# CONTROL 360 facts pack (C0)

> **Legacy CONTROL 360, not the deck's CONTROL.** Scope change 2026-11-30 (user): the deck's "CONTROL" is this repo's own Office module (`apps/api` + `apps/office`), the improved v2 of CONTROL 360. See [../PLAN-OFFICE-NATIVE.md](../PLAN-OFFICE-NATIVE.md). This pack stays as reference only.

Retrieved 2026-11-30. This pack holds facts only. Each fact cites the CONTROL 360 source code. Anything the code does not show is marked **UNVERIFIED** and gets a live gate **C-L*n***.

**Source**
- Repository `/Users/cotit/Documents/cotit/control-360` (COTIT's own ERP; README/remote still say `retail-360`), branch `main`, commit `706767d5dfedc9e8820102e622ffef96f2414421` ("update invoices pdf qty"). Read only; nothing was built or run.
- Backend: `apps/vimdesk-api` (Laravel 12, PHP 8.4, domain folders `src/Domain/*`). Short form below: `C360/<path>:<line>` = `apps/vimdesk-api/<path>` at that commit.
- Table shapes come from the schema dump `C360/database/schema/mysql-schema.sql` (MariaDB/MySQL). The dump can lag behind later migrations (newest migration in the folder: `2026_08_27_120000_add_device_id_index_to_pos_registers_table.php`); a column read from the dump is VERIFIED for the dump only.
- Not read: `apps/vimdesk-management`, `apps/control-360-pos*`, `apps/retail-ai`, the sibling folders `c360-wt`, `control-360-pos`, `genesy-360`.

**What each verdict means**
- **VERIFIED:** read directly in the cited code.
- **PARTIAL:** some of it is verified, the rest is listed as UNVERIFIED.
- **UNVERIFIED:** not found in code; needs the named live gate against a running CONTROL instance.

Nothing here was run against a live CONTROL instance. That is gate C-L1.

**Plain summary.** CONTROL has a real, authenticated JSON REST API: the same one its own web app (`apps/vimdesk-web`) uses. It covers every object the workflows need. It has **no integration-grade access**: no API keys, no service accounts, no token scopes, no token expiry, no "changed since" filters, no rate limits, no signed webhooks, and it sends quantities and money as rounded strings made from PHP floats. Section 13 lists what is missing.

---

## 0. Transport (shared by every operation)

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Base path | Every business route is `/v1/workspace/{workspace}/<area>/…`, where `{workspace}` is the workspace UUID. Example prefixes: `v1/workspace/{workspace}/orders`, `…/products` (stock), `…/erp/purchase-orders`, `…/incoming-invoices`, `…/invoices`, `…/warehouses`, `…/warehouse-picking`, `…/approvals` | VERIFIED | `C360/src/Domain/ERP/Order/V1/Providers/RouteServiceProvider.php:21`, `ERP/Stock/V1/Providers/RouteServiceProvider.php:21`, `ERP/Procurement/PurchaseOrder/V1/Providers/RouteServiceProvider.php:22`, `ERP/IncomingInvoice/V1/Providers/RouteServiceProvider.php:21`, `Finance/Invoice/V1/Providers/RouteServiceProvider.php:21`, `ERP/Warehouse/V1/Providers/RouteServiceProvider.php:21`, `ERP/WarehousePicking/V1/Providers/RouteServiceProvider.php:15`, `System/Approval/V1/Providers/RouteServiceProvider.php:21` |
| Host | Not in the API code. The web app's example env points at `http://localhost:9080/v1/`; a commented staging line names `https://staging1-api.360.cotit.io/v1/`. Production host and whether each customer has its own host: **UNVERIFIED (C-L1)** | PARTIAL | `apps/vimdesk-web/.env.example:2,5` |
| Workspace check | Middleware `accessToWorkspace` refuses a non-UUID with 400 `{"message":"Invalid workspace id"}`, loads the workspace, sets the user's active workspace id, and merges `workspace_id` into the request | VERIFIED | `C360/app/Http/Middleware/AccessToWorkspace.php:21-45` |
| Tenant filter | Every model extending `BaseModel` gets the global `WorkspaceScope`, which adds `where workspace_id = <active workspace>` on web requests | VERIFIED | `C360/src/Infrastructure/Models/BaseModel.php:108`, `C360/src/Infrastructure/Scopes/WorkspaceScope.php:23-33` |
| Membership / permission | Controllers call `$this->authorize(...)`; `MainPolicy::hasPermission` → `User::hasWorkspacePermission(permission, workspaceId)`, true for workspace owner, for `workspace_admin`, or when the user's role in that workspace holds the permission (names like `order.view`, built from the model class name). A user with no role in the workspace gets false | VERIFIED | `C360/src/Infrastructure/Permissions/MainPolicy.php:24-60`, `C360/src/Domain/UserManagement/User/V1/Models/User.php:275-291`, e.g. `ERP/Order/V1/Controllers/ListOrdersController.php:35` |
| Exact permission names needed for a read-only integration user, and whether every controller Verzo uses calls `authorize` | **UNVERIFIED (C-L3)** | — | — |
| Content type | Success and handled errors use `Content-Type: application/vnd.api+json` (the body is plain JSON, not JSON:API documents) | VERIFIED | `C360/src/Infrastructure/Http/Responses/ApiResponse.php:14-16`, `C360/app/Exceptions/Handler.php:135-160` |
| Unknown route | 404 `{"message":"Page Not Found. If error persists, contact us"}` | VERIFIED | `C360/routes/api/v1.php:84-86` |
| OpenAPI | A generated `api.json` (Scramble, OpenAPI 3.1, 615 paths, `bearerAuth` = Sanctum bearer) exists, but its server URL `http://localhost:8000/workspaces/{workspaceId}` does not match the real `v1/workspace/{workspace}` prefix. Code wins; the file is not a contract | VERIFIED (mismatch) | `C360/api.json` (head), `C360/config/scramble.php:8,19` |

## 1. Authentication

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Scheme | Laravel Sanctum personal access tokens: `Authorization: Bearer <id>|<token>` on every business route (`auth:sanctum` in each route group) | VERIFIED | e.g. `C360/src/Domain/ERP/Order/V1/Providers/RouteServiceProvider.php:15-20` |
| How a token is obtained | Only by a user signing in: `POST /v1/login` `{"email","password"}` → 200 `{"data":{"access_token","token_type":"Bearer","workspace_ids":[…]}}`; wrong credentials → 401 `{"data":{"message":…}}`; user with no active workspace → 422-style validation error on `email` with status 401. Also magic link (`/v1/send-login-magic-link`, `/v1/verify-login-magic-link`) and a POS device flow (`/v1/pos/auth/*`) | VERIFIED | `C360/routes/api/v1.php:46-54`, `C360/src/Domain/UserManagement/User/V1/Controllers/LoginRequestController.php:37-69` |
| Token creation | `createToken(name: 'auth_token')` with no abilities argument, so every token has all abilities (`*`) | VERIFIED | `C360/src/Domain/UserManagement/User/V1/Models/User.php:188-191` |
| Token expiry | `sanctum.expiration = null`: tokens never expire. Logout deletes only the current token | VERIFIED | `C360/config/sanctum.php:39`, `C360/src/Domain/UserManagement/User/V1/Controllers/LogoutRequestController.php:31` |
| API keys / service accounts / OAuth clients / token management screen | **None found.** No route creates a token except login flows; `personal_access_tokens.abilities` exists (Sanctum default table) but nothing writes abilities | VERIFIED (absence, by search of `createToken`, `PersonalAccessToken`, `api_key` in `src`, `app`) | `C360/database/schema/mysql-schema.sql:3556-3570` |
| Does a password change or user deactivation revoke existing tokens | **UNVERIFIED (C-L2)** | — | — |
| Two-factor / SSO on `/v1/login` that would block a scripted sign-in | Not in `LoginRequestController`; other login paths not traced. **UNVERIFIED (C-L2)** | PARTIAL | `LoginRequestController.php:37-53` |

## 2. Errors

| Case | Shape | Verdict | Source |
|---|---|---|---|
| Validation (422) | Laravel default: `{"message": "...", "errors": {"field": ["..."]}}` | VERIFIED (delegates to framework) | `C360/app/Exceptions/Handler.php:100-103` |
| Domain exceptions with a status | `{"message": "..."}` with that status; 5xx messages replaced by a generic translated text | VERIFIED | `C360/app/Exceptions/Handler.php:85-89, 135-160` |
| 401 / 403 / 404 | `{"message": <translated "errors.unauthorized" / "errors.forbidden" / "errors.not_found">}` | VERIFIED | `C360/app/Exceptions/Handler.php:105-111, 145-150` |
| Idempotency errors | `{"error": "Missing Idempotency-Key header"}` 400, `{"error": "Invalid Idempotency-Key format. Must be a valid UUID."}` 400, `{"error": "Idempotency-Key reused with different request payload"}` 422 (note: key `error`, not `message`) | VERIFIED | `C360/app/Http/Middleware/Idempotency.php:31-38, 63-65` |
| Messages are translated (en/nl by workspace language) | `App::setLocale` from the workspace profile language | VERIFIED | `C360/app/Http/Middleware/AccessToWorkspace.php:38-43` |
| Machine-readable error codes | None in the shapes above | VERIFIED (absence) | — |

## 3. Rate limits

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Throttle on API routes | `throttle:api` is commented out of the `api` group; no route group in `src` adds `throttle` | VERIFIED (absence) | `C360/app/Http/Kernel.php:74-78`; search of `throttle` in `src`, `app`, `routes` |
| Defined limiter | A `v1` limiter of 60/min per user or IP is defined but not attached to any route | VERIFIED | `C360/app/Providers/RouteServiceProvider.php:30-35` |
| Proxy / web-server limits in front of the API | **UNVERIFIED (C-L4)** | — | — |

## 4. Paging, sorting, change detection

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Page size | `BaseModel::$perPage = 50`; `?page_size=` overrides, capped at 100 | VERIFIED | `C360/src/Infrastructure/Models/BaseModel.php:77, 81, 221-226` |
| Page number | Laravel paginator `?page=` (framework default). Response of a `Resource::collection(paginator)` is Laravel's `{data, links, meta{current_page,last_page,per_page,total,…}}` | PARTIAL: controllers verified (e.g. `ListStocksController` returns `StockResource::collection($paginator)`), body shape is framework behaviour → **C-L5** | `C360/src/Domain/ERP/Stock/V1/Controllers/ListStocksController.php:26-33`, `ERP/Stock/V1/Actions/ListStock.php:13-18` |
| `limit` instead of pages | Orders: `?limit=` (0..1000) returns a plain list without paging; POs: `?limit=` (0..100) | VERIFIED | `C360/src/Domain/ERP/Order/V1/Requests/GetOrderRequest.php:120`, `ERP/Order/V1/Actions/ListOrder.php:184-189`, `ERP/Procurement/PurchaseOrder/V1/Requests/ListPurchaseOrdersRequest.php:53` |
| Sorting | Orders: `order_by` ∈ `id, created_at`, default `id desc` | VERIFIED | `GetOrderRequest.php:130`, `ListOrder.php:176` |
| Search path | Orders with a search query go through Meilisearch (Laravel Scout), else SQL | VERIFIED | `C360/src/Domain/ERP/Order/V1/Actions/ListOrder.php:38-91` |
| "Changed since" filter (`updated_at >`) on any list | **None found.** Orders have `created_at` range and `limit_days` (created in the last N days); no request class reads `updated_at` | VERIFIED (absence, search of `updated_at|updated_since|modified_since` in Requests) | `GetOrderRequest.php:22-27, 132` |
| `updated_at` is readable per record | Orders and POs expose it as `last_updated_at` | VERIFIED | `ERP/Order/V1/Resources/OrderResource.php:82`, `ERP/Procurement/PurchaseOrder/V1/Resources/PurchaseOrderResource.php:53` |
| Does a receipt, pick, shipment or invoice bump the parent order/PO `updated_at` | **UNVERIFIED (C-L6)** | — | — |

## 5. Number formats (money and quantities)

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Stored precision | Line quantities and prices `decimal(40,8)` (`items.quantity`, `items.price`, `purchase_order_items.quantity`, `.quantity_received`, `.purchase_price`); `items.qty_billed decimal(15,4)`; `items.backorder decimal(15,2)`; `stocks.stock_lvl`, `stocks.reserved decimal(19,2)`; `stocks.minimal_stock_level`, `maximum_stock_level int`; `purchase_orders.total decimal(40,8)`; `incoming_invoices.invoice_total decimal(10,2)` | VERIFIED (schema dump) | `mysql-schema.sql:2025-2040, 4764-4772, 4822, 5339-5342, 1771-1774` |
| Order / invoice totals | `orders.subtotal`, `orders.total`, `invoices.subtotal`, `invoices.total` are `bigint`. Unit (cents?) **UNVERIFIED (C-L7)**; `OrderResource` does not output them directly (it outputs `summary`, not traced) | PARTIAL | `mysql-schema.sql:3443-3444, 1958-1959`; `OrderResource.php:36-104` |
| Model casts | `Item` casts `quantity`, `picked`, `qty_shipped`, `qty_cancelled`, `qty_billed`, `backorder` to PHP `float` | VERIFIED | `C360/src/Domain/Shared/Item/V1/Models/Item.php:66-79` |
| API output | Quantities and prices go through `MoneyHelper::formatDecimals(value, decimals = 2)`: cast to `float`, `round`, `number_format(…, '.', '')`, trailing zeros and dot trimmed, falsy → `"0.00"`. So the API sends **strings**, quantities rounded to **2** decimals, `price` to 4, `price_incl_vat` to 2, all after a float step | VERIFIED | `C360/src/Infrastructure/Helpers/MoneyHelper.php:31-49`; `ERP`-side use: `Shared/Item/V1/Resources/ItemResource.php:31-72`, `ERP/Procurement/PurchaseOrderItem/V1/Resources/PurchaseOrderItemResource.php:29-36` |
| Consequence for Verzo | A CONTROL quantity of `1.125` reaches Verzo as `"1.13"` (or `"1.12"`, depending on float rounding); `0` reaches Verzo as `"0.00"`, `5.10` as `"5.1"`. Verzo can store the string exactly but it is CONTROL's display value, not the stored value | VERIFIED (follows from above) | — |
| Stock row numbers | `StockResource` passes `stock_lvl`, `minimal_stock_level`, `maximum_stock_level` raw (decimal → JSON string or number per PDO settings: **UNVERIFIED C-L7**) | PARTIAL | `C360/src/Domain/ERP/Stock/V1/Resources/StockResource.php:24-30` |
| Currency | `currencies` per workspace with `decimals` (default 2); orders, POs and invoices carry `currency_id`; resources expose `relationships.currency` when loaded | VERIFIED | `mysql-schema.sql:429-444`; `OrderResource.php` (`currency`), `PurchaseOrderResource.php:59` |
| Ids | Public ids are UUIDs (`'id' => $this->uuid`); internal bigint ids are not exposed in the resources read | VERIFIED | `OrderResource.php:36`, `PurchaseOrderResource.php:33`, `StockResource.php:24` |

## 6. Sales orders

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Routes | `GET /orders` (list), `GET /orders/{orderId}`, `GET /orders/pickable`, `GET /orders/summary`, `POST /orders` (create), `POST /orders/{orderId}` (update), state verbs: `/ready-for-fulfillment`, `/pick-items`, `/complete-picking`, `/fulfilled`, `/in-backorder`, `/cancel`, `/update-status`, `/shipments`, `/shipments/{id}/ship`, `/convert-to-invoice`, `/convert-shipped-to-invoice`, `/process` | VERIFIED | `C360/src/Domain/ERP/Order/V1/Routes/routes.php:44-79` |
| Statuses | `awaiting_payment, cancelled, draft, fulfilled, import_incomplete, in_backorder, in_transit, partially_picked_items, partially_refunded, partially_shipped, pending, pending_refund, processing, ready_for_fulfillment, refunded` | VERIFIED | `C360/src/Domain/ERP/Order/V1/Enums/OrderStatus.php:12-27` |
| Order body | `id` (uuid), `reference`, `order_nr`, `status`, `items[]`, `items_to_pick`, `picked_items`, `fulfillment_method`, `pickup_warehouse_id`, `shipping_address`, `payments`, `import_id`, `import_source`, `sales_channel_id`, `created_at`, `last_updated_at`, `customer_ref`, `relationships.{relation, invoices, currency, shipments, child_orders, …}` | VERIFIED | `C360/src/Domain/ERP/Order/V1/Resources/OrderResource.php:36-104` |
| Order line body | `quantity`, `price`, `subtotal`, `total`, `picked`, `qty_shipped`, `qty_cancelled`, `qty_backorder`, `qty_to_ship`, `qty_billed`, `backorder`, `amount_left_to_pick` (all `formatDecimals` strings) | VERIFIED | `C360/src/Domain/Shared/Item/V1/Resources/ItemResource.php:31-72` |
| List filters | `status`, `in_status`, `fulfillment_method`, `has_paid_invoice`, `has_stock`, `import_source`, `created_at`, `limit_days`, `relation`, search | VERIFIED | `GetOrderRequest.php:22-150` |
| Find by external id | `import_source` filter exists on the list; filtering by `import_id` or `reference` exactly: **UNVERIFIED (C-L8)** | PARTIAL | `GetOrderRequest.php:44` |

## 7. Stock per warehouse, reservations, reorder levels

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Routes (prefix `…/products`) | `GET /stocks` (paged, all stock rows with `product` and `warehouse`), `GET /stocks/{stockId}`, `GET /stocks/id/{productId}`, `GET /stocks/reference/{reference}`, `GET /stocks/ean/{ean}`, `GET /stocks/negative`, `GET /{productId}/stock-with-bins`, `GET /{productId}/stock-movements`; writes: `POST /{productId}/stocks` (mutate), `/move-stocks`, `/set-stock-levels`, `/set-stock-requirements` | VERIFIED | `C360/src/Domain/ERP/Stock/V1/Routes/routes.php:24-40` |
| Stock row | One `stocks` row per product × warehouse (optionally shelf/bin): `stock_lvl`, `reserved`, `minimal_stock_level`, `maximum_stock_level` | VERIFIED (schema) | `mysql-schema.sql:5331-5342` |
| `reserved` in the API | `StockResource.reserved` is **the product's total reserved** (`product->getTotalReservedStock()` or `negative_stock_reserved`), not the row's own `reserved` column | VERIFIED | `C360/src/Domain/ERP/Stock/V1/Resources/StockResource.php:26-28` |
| Who changes `stocks.reserved` | Warehouse-picking actions: releasing a pick wave adds `quantity_required`; short pick, cancel, complete subtract | VERIFIED | `ERP/WarehousePicking/V1/Actions/ReleasePickWave.php:101`, `ShortPickTaskLine.php:77`, `CancelPickTask.php:55`, `CompletePickTask.php:142` |
| Per-product reservation list | `GET …/products/{productId}/reservations` | VERIFIED (route only; body **C-L9**) | `C360/src/Domain/ERP/Product/V1/Routes/routes.php:123` |
| Reorder rule | `minimal_stock_level` / `maximum_stock_level` per stock row (integers). Purchase advice uses `available_stock`, min, max, rounded to integers | VERIFIED | `mysql-schema.sql:5341-5342`; `ERP/Procurement/PurchaseOrder/V1/Actions/GetPurchaseAdvice.php:82-90` |
| Reorder advice reads | `GET …/products/order-advice/{relationId}` (per vendor), `…/order-advice/product/{productId}`, `…/store-advice` | VERIFIED (routes; bodies **C-L9**) | `ERP/Product/V1/Routes/routes.php:80-87` |
| Warehouses | `GET …/warehouses` and `/{id}`, `/bins`, `/{id}/location-hierarchy` | VERIFIED | `C360/src/Domain/ERP/Warehouse/V1/Routes/routes.php:19-28` |
| Stock mutation body | `product_id`, `warehouse_id`, `mutation_value` (numeric, must leave enough stock), `is_correction`, `reason` (required for corrections) | VERIFIED | `C360/src/Domain/ERP/Stock/V1/Requests/MutateStockRequest.php:48-54` |

## 8. Pick lists, deliveries, backorders

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Pick tasks (module `warehouse-picking`, gated by middleware `warehousePickingEnabled`) | `GET /tasks`, `GET /tasks/{id}`, waves, start/complete/cancel, short-pick, exceptions | VERIFIED | `C360/src/Domain/ERP/WarehousePicking/V1/Routes/routes.php:40-69`, `Providers/RouteServiceProvider.php:14` |
| Pick task statuses | `pending, assigned, in_progress, paused, completed, cancelled`; line: `cancelled, exception, partially_picked, pending, picked, short_picked, skipped` | VERIFIED | `ERP/WarehousePicking/V1/Enums/PickTaskStatus.php:9-14`, `PickTaskLineStatus.php:9-15` |
| Pick line → order | `pick_task_lines.order_id`, `quantity_required`, `quantity_picked decimal(12,4)` | VERIFIED (schema) | `mysql-schema.sql:3749-3760` |
| Order-level picking without the module | `POST /orders/{id}/pick-items`, `/complete-picking`, `GET /orders/pickable` | VERIFIED | `ERP/Order/V1/Routes/routes.php:47, 51, 53` |
| Deliveries | Shipments per order: `shipments.status` (default `draft`), `shipped_at`; routes `POST /orders/{id}/shipments`, `/ship`, `/cancel`. Shipment statuses `cancelled, confirmed, draft, shipped`; shipment body **C-L9** | PARTIAL | `mysql-schema.sql:5197-5215`; `ERP/Order/V1/Routes/routes.php:62-64`; `ERP/Order/V1/Enums/ShipmentStatus.php:13-16` |
| Picqer (external WMS) | Many workspaces pick in Picqer; orders/POs carry Picqer deep links; Picqer webhooks for stock and closed picklists come in | VERIFIED | `C360/routes/api/v1.php:40-42`, `OrderResource.php:91-93` |
| Backorders | Order status `in_backorder` + verb `POST /orders/{id}/in-backorder`; line `backorder`, `qty_backorder` | VERIFIED | `OrderStatus.php:18`, `routes.php:60`, `ItemResource.php:63, 69` |

## 9. Purchase orders and receipts

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Routes (prefix `…/erp/purchase-orders`) | `GET /`, `GET /{id}`, `POST /` (create), `POST /{id}` (update), `POST /{id}/items` (add line), `/send`, `/mark-as-purchased`, `/mark-as-completed`, `/cancel`, `/receipts/create`, `GET /{id}/receipts/{receiptId}`, `/book-stock`, `/bulk-create` | VERIFIED | `C360/src/Domain/ERP/Procurement/PurchaseOrder/V1/Routes/routes.php:28-46`, `PurchaseOrderItem/V1/Routes/routes.php:16-22` |
| PO statuses | `cancelled, completed, draft, fully_received, import_incomplete, invoice_checked_and_settled, partially_received, pending, ready_to_book_stock` | VERIFIED | `ERP/Procurement/PurchaseOrder/V1/Enums/PurchaseOrderStatus.php:9-17` |
| PO line statuses | `booked_in_stock, pending_process, received_all, received_partially` | VERIFIED | `ERP/Procurement/PurchaseOrderItem/V1/Enums/PurchaseOrderItemStatus.php:9-12` |
| PO body | `id`, `reference`, `purchase_order_nr`, `status`, `type`, `warehouse_id`, `items[]`, `purchase_date`, `expected_delivery_date`, `summary`, `import_id`, `import_source`, `last_updated_at`, `relationships.{relation, currency, purchase_order_receipts, incoming_invoices[{id, invoice_number, status}], child_purchase_orders, parent_purchase_order}` | VERIFIED | `PurchaseOrderResource.php:33-82` |
| PO line body | `quantity`, `quantity_received`, `quantity_stocked`, `quantity_closed`, `remaining_quantity`, `stockable_quantity`, `is_closed_short`, `purchase_price`, `status` | VERIFIED | `PurchaseOrderItemResource.php:24-38` |
| Create body | `reference` (required), `purchase_date` (required, `Y-m-d`, after yesterday), `relation_id` (vendor, required), `warehouse_id`, `currency_id`, `import_id`, `import_source`, `note`, `meta`; lines are added by separate calls | VERIFIED | `ERP/Procurement/PurchaseOrder/V1/Requests/StorePurchaseOrderRequest.php:37-50`; `PurchaseOrderItem/V1/Routes/routes.php:19` |
| List filters | `relation_id`, `product_id`, `status[]`, `q` (≤100 chars), `limit` (≤100). No `import_id` / `reference` exact filter | VERIFIED | `ListPurchaseOrdersRequest.php:48-53` |
| Receipts | `purchase_order_receipts` (`receipt_number`, `source` default `picqer`, `received_at`, …) and `purchase_order_receipt_items.quantity_received decimal(40,8)`; create body per line `received_total` / `received_delta` / `close_delta` | VERIFIED | `C360/database/migrations/2026_06_15_000000_create_purchase_order_receipts_tables.php:19-83`; `CreatePurchaseOrderReceiptRequest.php:16-21` |

## 10. Vendor bills (incoming invoices) and customer invoices

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Vendor bill routes (prefix `…/incoming-invoices`) | `GET /`, `GET /{id}`, `POST /`, `POST /{id}`, `/auto-match-purchase-orders`, `GET /{id}/validate-purchase-orders`, `GET /{id}/match-results`, `POST /{id}/match-results/rerun`, line-match override | VERIFIED | `C360/src/Domain/ERP/IncomingInvoice/V1/Routes/routes.php:23-36` |
| Vendor bill statuses | `cancelled, delivery-investigation, duplicate, finalized, pending, pending-entry, price-difference, processing, received, rejected, released, review-approved, under-review, under-review-declined` | VERIFIED | `ERP/IncomingInvoice/V1/Enums/IncomingInvoiceStatusEnum.php:9-24` |
| Bill ↔ PO | `incoming_invoices.purchase_order_id` plus pivot `incoming_invoice_purchase_order` (many POs, selected receipt ids) | VERIFIED (schema/migrations) | `mysql-schema.sql:1742, 1765`; migrations `2026_06_11_…`, `2026_06_25_000001_…` |
| CONTROL's own 3-way match | `incoming_invoice_match_runs`, `incoming_invoice_line_matches` (status `matched, overridden, partial_match, unmatched`), `incoming_invoice_match_exceptions` | VERIFIED | `mysql-schema.sql:1642-1741`; `IncomingInvoiceLineMatchStatus.php:9-12` |
| Bill line quantities per PO line (for a Verzo billed-qty sum) | Bill amounts are header-level (`invoice_subtotal`, `invoice_total`); a per-line billed quantity is only visible through match results. **UNVERIFIED (C-L10)** | PARTIAL | `mysql-schema.sql:1771-1774` |
| Customer invoices (prefix `…/invoices`) | `GET /`, `GET /{id}`, `POST /` …; statuses `awaiting_payment, awaiting_pos_payment, cancelled, credited, draft, paid, partially_paid, pending, planned`; `invoices.order_id` links to the order | VERIFIED | `C360/src/Domain/Finance/Invoice/V1/Routes/routes.php:48-78`, `Enums/InvoiceStatus.php:13-21`, `mysql-schema.sql:1951` |
| Shipped vs invoiced per order line | Order lines carry `qty_shipped` and `qty_billed` | VERIFIED | `ItemResource.php:61, 65` |

## 11. Approvals

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Generic approvals | `approvals(user_id, approved, reject_reason, parent_domain, parent_id)`; routes `POST /approvals` (toggle), `GET/DELETE /approvals/{parentDomain}/{parentId}` | VERIFIED | `mysql-schema.sql:161-175`; `C360/src/Domain/System/Approval/V1/Routes/routes.php:12-14` |
| Which documents require approval before a PO can be sent / purchased | **UNVERIFIED (C-L11)** | — | — |

## 12. Writes: idempotency

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Middleware | Every business route group includes `idempotency`. When enabled, every POST/PUT/PATCH/DELETE **must** send `Idempotency-Key: <UUID>`; the response is cached 60 min (configurable) and replayed; a reused key with a different body → 422 | VERIFIED | `C360/app/Http/Middleware/Idempotency.php:16-108`, `C360/config/idempotency.php:26, 38, 118, 131` |
| Default | `IDEMPOTENCY_ENABLED` defaults to `false`. Value on CONTROL production: **UNVERIFIED (C-L12)** | PARTIAL | `C360/config/idempotency.php:107` |
| Durable find-by-external-id for POs | Create accepts `import_id` / `import_source`, but the list has no filter for them (§9). **UNVERIFIED (C-L8)** whether `q` matches `reference` exactly | PARTIAL | — |
| Atomic PO create with lines | Not available: header and lines are separate calls; `bulk-create` body **C-L13** | PARTIAL | §9 |

## 13. Webhooks (CONTROL → outside)

| Aspect | Fact | Verdict | Source |
|---|---|---|---|
| Mechanism | Per-workspace "workflow" rules send a webhook (Spatie WebhookServer) on model actions `created, updated, increased_stock, decreased_stock, manual_set_stock, accepted_hours` | VERIFIED | `C360/src/Domain/WorkspaceSetting/Workflow/V1/Actions/SendWorkflowWebhookAction.php:100-123`, `Enums/ModelActionEnum.php:9-14` |
| Signature | Signed with the **hard-coded secret `'1212'`** (retries with `''`), header `Signature`; any receiver can be forged by anyone who reads this | VERIFIED | `SendWorkflowWebhookAction.php:121`, `RetryWorkflowWebhookAction.php:61`, `C360/config/webhook-server.php:38, 43` |
| Delivery | 3 s timeout, 3 tries | VERIFIED | `C360/config/webhook-server.php:56, 61` |
| Which models a rule can watch | **UNVERIFIED (C-L14)** | — | — |

## 14. Other observations (CONTROL side, outside Verzo's scope)

- **Unauthenticated stock endpoint with string-built SQL.** `GET /v1/export/{workspace}/products/stock/{productNr}` has only the `api` middleware (no `auth:sanctum`) (`C360/src/Domain/ERP/Product/V1/Providers/RouteServiceProvider.php:27-35`). The controller builds SQL by concatenating `$productNr->number` (a substring of the URL segment after splitting on `-`, not cast to an integer) and `$productNr->iteration` into the query text (`ERP/Product/V1/Controllers/GenerateProductStockController.php:52` and the `$iteration` line above it; `ERP/Product/V1/Requests/GenerateProductStockRequest.php:29-37`; rule `product_nr` = `string|max:20`). This looks like an injectable query on a public route. It needs review by the CONTROL owner; Verzo will not use this route.
- `AccessToWorkspace` itself does not check membership; membership is enforced only where a controller calls `authorize` (§0). Controllers that skip `authorize` were not audited.

---

## UNVERIFIED → live gates

| Gate | Question | How to run (once a CONTROL test workspace + integration user exist) |
|---|---|---|
| C-L1 | Production/staging host per customer; end-to-end read with a token | `live_cl1_control_read`: login, `GET …/orders?page_size=1`, `GET …/products/stocks?page_size=1` |
| C-L2 | Token revocation on password change / deactivation; 2FA/SSO on `/v1/login` | change password, re-use old token |
| C-L3 | Minimal permission set for a read-only integration role; which Verzo-used routes call `authorize` | role with only `*.view`, call each route |
| C-L4 | Proxy / web-server rate limits; `Retry-After` | burst 100 GETs |
| C-L5 | Paginated body shape (`data/links/meta`), `page_size` cap | `GET …/products/stocks?page_size=500` |
| C-L6 | Whether receipt / pick / shipment / invoice bumps parent `updated_at` | create each, re-read parent |
| C-L7 | Unit of `orders.total` / `invoices.total`; JSON type of raw decimals in `StockResource` | compare UI vs API |
| C-L8 | Exact find of an order/PO by `reference` or `import_id` | create with unique reference, search `q` |
| C-L9 | Bodies of reservations, order-advice, store-advice, shipments | GET each |
| C-L10 | Billed quantity per PO line (from match results or bill lines) | bill against a PO, read `match-results` |
| C-L11 | Approval rules before send/purchase | try `mark-as-purchased` on an unapproved PO |
| C-L12 | `IDEMPOTENCY_ENABLED` on the target environment | POST without key |
| C-L13 | `bulk-create` PO body and atomicity | create a PO with 2 lines, make line 2 invalid |
| C-L14 | Models a workflow webhook can watch | read the workflow rule UI |
