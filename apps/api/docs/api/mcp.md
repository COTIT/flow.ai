# MCP (ChatGPT and Claude)

Staff connect ChatGPT or Claude to one workspace through an MCP server. The server is not part of this API. It lives in Office (`apps/office/lib/mcp/`, `apps/office/app/api/mcp/`) and calls the routes below with the employee's own bearer token, so every rule in this API still applies: permissions, workspace isolation, validation. Setup and operations: `deploy/MCP.md`.

Think of it as a hotel concierge. The guest asks in plain words, the concierge fills in one of a fixed set of forms, and the front desk (this API) still checks the guest's room key for each one.

## Endpoint

| | |
|---|---|
| URL | `https://office.genesy.app/api/mcp` (staging `https://staging-office.genesy.app/api/mcp`) |
| Transport | Streamable HTTP, `POST` only, stateless, JSON responses |
| Protocol versions | `2026-07-28`, `2025-11-25`, `2025-06-18`, `2025-03-26` |
| Auth | OAuth 2.1 authorization code with PKCE S256, scope `sayla:assist`, optional `offline_access` |
| Clients | `sayla-chatgpt`, `sayla-claude`. Preregistered, confidential. No dynamic registration |
| Discovery | `/.well-known/oauth-protected-resource/api/mcp`, `/.well-known/oauth-authorization-server` |
| Limits | 60 requests per minute per grant, 128 KiB request body |

Methods: `initialize`, `server/discover`, `ping`, `tools/list`, `tools/call`, `prompts/list`, `prompts/get`. Anything else is `-32601`.

`initialize` and `server/discover` return `instructions`: how tools chain, how to read minor units, and that `prepare_` tools save nothing.

## What a tool result looks like

```json
{
  "structuredContent": { "page": 1, "total": 1, "products": [{ "product_id": "…", "name": "Rice" }] },
  "content": [{ "type": "text", "text": "{\"page\":1,…}" }]
}
```

- `structuredContent` matches the tool's `outputSchema`. `content` carries the same JSON as text.
- A tool returns only the fields in its schema. A field this API adds later does not reach the assistant until the tool lists it.
- A refused or failed call returns `isError: true` with one sentence. API messages, field errors and status codes are not passed on.

| Error text | When |
|---|---|
| `Tool unavailable for this workspace or user.` | The caller lacks a permission the tool needs |
| `Invalid tool arguments.` | Arguments fail the input schema, including any extra field |
| `Not found in this workspace. Look up the ID first.` | The route answered 404 |
| `Your Sayla permissions do not allow this.` | The route answered 403 |
| `Unable to retrieve this workspace data.` | Any other failure |

## Tools and the routes they call

All paths are under `/v1/workspace/{workspace}`. The workspace comes from the grant, never from tool input. A tool is listed only when the caller holds every permission in its row. Owners and `workspace_admin` hold them all.

| Tool | Route | Permission | Contract |
|---|---|---|---|
| `sayla_help` | none | any row below | |
| `list_products` | `GET /products` (`q`, `category_id`, `page`) | `product.list` | `products.md` |
| `get_product` | `GET /products/{product}` | `product.view` | `products.md` |
| `list_categories` | `GET /erp/product-categories` | `productcategory.list` | `reference-data.md` |
| `check_stock` | `GET /products/{product}/stock-with-bins` | `stock.list` | `stock.md` |
| `list_negative_stock` | `GET /products/stocks/negative` | `stock.list` | `stock.md` |
| `stock_movements` | `GET /products/{product}/stock-movements` | `stock.list` | `stock.md` |
| `list_purchase_orders` | `GET /purchase-orders` | `purchaseorder.list` | `purchasing.md` |
| `get_purchase_order` | `GET /purchase-orders/{order}` and `/receipts` | `purchaseorder.get` | `purchasing.md` |
| `sales_summary` | `GET /sales-summary` | `order.list` | `analytics.md` |
| `sales_daily` | `GET /sales/daily` | `order.list` | `analytics.md` |
| `sales_compare` | `GET /sales/compare` | `order.list` | `analytics.md` |
| `top_products` | `GET /sales/top-products` | `order.list` | `analytics.md` |
| `list_orders` | `GET /orders` (`status`, `relation_id`, `created_from`, `created_to`) | `order.list` | `orders.md` |
| `get_order_status` | `GET /orders/{order}` | `order.view` | `orders.md` |
| `search_customers` | `GET /relations` (`q`) | `relation.list` | `relations.md` |
| `top_customers` | `GET /sales/top-customers` | `order.list`, `relation.list` | `analytics.md` |
| `list_invoices` | `GET /invoices` (`in_status`, `relation_id`, `q`, `due_before`) | `invoice.list` | `invoices.md` |
| `get_invoice` | `GET /invoices/{invoice}` | `invoice.view` | `invoices.md` |
| `list_order_shipments` | `GET /orders/{order}/shipments` | `shipment.list` | `shipments.md` |
| `list_sales_returns` | `GET /sales-returns`, `GET /sales-returns/{return}` | `salesreturn.list`, `salesreturn.get` | `sales-returns.md` |
| `prepare_order_draft` | `GET /products/{product}` per line, `GET /relations/{relation}` with a customer | `order.create`, `product.view`, `relation.list` with a customer | below |
| `prepare_customer_draft` | none | `relation.create` | below |

The operation catalog marks the purchase order, goods receipt, shipment and sales return routes `Internal until ERP M7 assistant review`. The owner approved those six reads for MCP on 2026-12-18; they are listed in `approvedInternal` in `apps/office/lib/mcp/tools.ts`. The server hides any tool built on another marked route.

Page sizes are fixed by the server: 20 rows, or 10 for products, customers and invoices. `list_invoices` uses this API's `limit` form, so it returns one batch without a total.

### What tools leave out

| Tool | Never returned |
|---|---|
| `list_products`, `get_product` | purchase price, supplier, custom fields, images |
| `search_customers`, `top_customers` | email, phone, website, street address, postcode, bank and VAT details |
| `list_orders`, `get_order_status` | lines, notes, payment method, customer contact |
| `list_invoices`, `get_invoice` | lines, notes, billing address, contact, payment link, margin |
| `list_order_shipments` | addresses, label files, public tracking URL, scan locations |
| `list_purchase_orders`, `get_purchase_order` | notes, supplier snapshot |

### Money

Amounts pass through as this API returns them. Sales, order and invoice amounts are integer minor units next to `currency` and `decimals`. Product prices, stock quantities and purchase amounts are decimal strings. Office does no arithmetic on them except `available` in `check_stock`, which subtracts two `decimal(19,2)` strings with integer math.

## Drafts and approval

A `prepare_` tool writes nothing to this API. It returns a preview and a single-use `review_url` (`https://office.genesy.app/mcp?review=…`, valid 10 minutes). The employee opens it in Office with their normal session.

| Kind | Tool | On approve | Body |
|---|---|---|---|
| `order` | `prepare_order_draft` | `POST /orders` → `201` | `{ "lines": [{ "product_id", "quantity" }], "relation_id"? }` |
| `customer` | `prepare_customer_draft` | `POST /relations` → `201` | `{ "type", "company_name"?, "email"?, "phone_number"?, "contact"?: { "first_name"?, "last_name", "email"?, "default_contact": true } }` |

Rules:

- Order drafts take 1 to 10 distinct products, quantity `0.01` to `100000` with at most two decimals, all in one currency. Prices come from the catalog; the draft cannot set a price, discount, warehouse or note.
- Customer drafts need `company_name` for `business`, or `last_name` and no `company_name` for `personal`. No address, VAT number or financial account can be set; add those in Office.
- On view and on approve, Office runs the same preparation again with the employee's current session. If the preview differs (a price, a name, the customer), the answer is `409` and nothing is written.
- One decision per proposal, claimed in the database before the write. A second approve gets `409`.
- The write carries `Idempotency-Key: mcp-<proposal id>`. A lost response is reported as uncertain and never retried.
- A proposal belongs to one grant, one employee and one workspace. Another account or workspace gets `404`.
- No MCP method approves a proposal. `/api/mcp/office` accepts only the same-origin Office browser session.

## Prompts

Clients that show MCP prompts (Claude) list these starters. Each is hidden unless the caller holds every tool it uses.

| Prompt | Argument | Tools |
|---|---|---|
| `what_can_sayla_do` | | `sayla_help` |
| `get_product` | `product` | `list_products`, `get_product` |
| `products_in_category` | `category` | `list_categories`, `list_products` |
| `sales_overview` | `period` | `sales_summary` |
| `unpaid_invoices` | | `list_invoices` |
| `draft_order` | `items` | `list_products`, `prepare_order_draft` |

Arguments are at most 200 characters and are inserted as quoted text.

## Tests

`apps/office`: `pnpm exec vitest run lib/mcp app/api/mcp`. Set `MCP_TEST_DATABASE_URL` to a disposable database initialised with `deploy/mcp.sql` to include the consent, review and revocation test. Browser: `packages/e2e/tests/office/mcp.spec.ts`.
