# Sayla staff MCP setup

Office hosts a remote Streamable HTTP server for individually authorized staff. It is disabled by default. The production address below is a deployment target. Confirm discovery, sign-in and a test workspace before sharing it.

## Connect a team

1. An operator completes the deployment checks below. An administrator adds a custom OAuth app in [ChatGPT](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) or a remote custom connector in [Claude](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp). Limit access to a pilot group.
2. Enter `https://office.genesy.app/api/mcp` as the server URL. Select OAuth with a preregistered confidential client. Put the matching secret only in the provider's secure configuration. Never paste a secret, Office session, app key or review ticket into a chat.
3. Each employee connects with their own Office sign-in, checks the workspace and client name and chooses **Allow access**. Switch workspaces in Office before consenting if needed. Authorize each workspace separately. The assistant rollout list and current staff permissions still apply.
4. Try “@Sayla what can you do”, then “@Sayla get product olive jacket” and “@Sayla check stock for olive jacket”. Ask for an order proposal only after checking the product. Open the single-use Office review link within 10 minutes. Check the workspace, customer, items, quantities and estimated unit prices. **Decline** discards the proposal. **Approve and save draft** creates one unconfirmed order in the default warehouse. Review actual prices in Orders. A customer proposal works the same way and **Approve and save customer** creates one customer. If the result is uncertain, check Orders or Customers before trying again.
5. Open `https://office.genesy.app/mcp` to see connections and disconnect all clients for your account in the selected workspace. Disconnecting also invalidates associated pending proposals.

| Provider | OAuth client ID | Exact redirect URI |
| --- | --- | --- |
| ChatGPT | `sayla-chatgpt` | `https://chatgpt.com/connector_platform_oauth_redirect` |
| Claude | `sayla-claude` | `https://claude.ai/api/mcp/auth_callback` |

Provider support depends on workspace policy and client version. Require [OAuth authorization code with PKCE S256](https://modelcontextprotocol.io/specification/latest/basic/authorization), the exact resource URL on authorization and code exchange, and client_secret_basic or client_secret_post. The scope is `sayla:assist`. With `offline_access`, access tokens last 15 minutes and refresh tokens rotate within an absolute seven-day grant. Otherwise access lasts one hour. The original Office session must remain valid. Authorization codes expire after 90 seconds. Dynamic registration and alternate callbacks are disabled. If a client cannot meet these requirements, leave it disabled. See [OpenAI authentication](https://developers.openai.com/apps-sdk/build/auth/).

## Set up ChatGPT

1. Workspace admin: **Settings → Apps** (called Connectors in older builds) → add a custom app. See [OpenAI's guide](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) for the current menu names; custom MCP apps may require developer mode on the workspace.
2. Server URL `https://office.genesy.app/api/mcp` (staging: `https://staging-office.genesy.app/api/mcp`). Authentication OAuth, client ID `sayla-chatgpt`, client secret from `mcp_chatgpt_secret`. ChatGPT reads the authorization and token endpoints from discovery.
3. Publish to the pilot group only. Each employee opens the app, chooses **Connect**, signs in to Office and chooses **Allow access**.
4. ChatGPT asks for confirmation before any tool not marked read-only. Only the two `prepare_` tools are in that group. The Office review link remains the only way to save.
5. After every Sayla release that changes tools, open the app's details page and **Refresh**. ChatGPT keeps its own copy of the tool list, titles, descriptions and server instructions. On that page an admin can also switch individual tools off.
6. ChatGPT offers no menu of a connector's actions after `@Sayla`. Employees ask in their own words; `@Sayla what can you do` calls `sayla_help` and lists their actions. ChatGPT access lasts one hour per sign-in, because ChatGPT does not request `offline_access`.

## Set up Claude

1. Owner: **Settings → Connectors → Add custom connector**. See [Anthropic's guide](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp).
2. URL `https://office.genesy.app/api/mcp`. Under advanced settings enter client ID `sayla-claude` and the secret from `mcp_claude_secret`. The callback `https://claude.ai/api/mcp/auth_callback` is fixed on our side.
3. Each employee chooses **Connect**, signs in to Office and chooses **Allow access**. Claude requests `offline_access`, so access renews for up to seven days.
4. Claude lists the server's prompts in its **+** menu: What can Sayla do, Get product, Products in a category, Sales overview, Unpaid invoices, Draft an order. A prompt appears only when the employee holds every tool it uses.
5. The server must be reachable from Anthropic's network on port 443. Staging's IP allow-list blocks it unless Anthropic's ranges are added.

## Tools

The server lists only tools the current employee can use. It accepts no caller-supplied workspace, custom path, raw request, password or approval parameter. Every tool carries a title, an output schema and explicit `readOnlyHint`, `destructiveHint` and `openWorldHint` annotations. Results come as `structuredContent` with the same JSON as text. Responses can contain business data. Apply the company's provider retention and sharing policies before enabling a workspace.

Lists return at most 20 rows per page (10 for products, customers and invoices). Amounts named `total`, `subtotal`, `vat`, `paid`, `open`, `gross` or `net` are integer minor units with a `decimals` field. Product prices, quantities and purchase amounts are decimal strings. Nothing is recalculated in Office.

| Tool | Needs permission | Inputs | Result |
| --- | --- | --- | --- |
| `sayla_help` | any tool below | none | The caller's own actions by area, each with an example |
| `list_products` | `product.list` | optional `query`, `category_id`, `page` | Product IDs, names, references, status, catalog price, category |
| `get_product` | `product.view` | `product_id` | Codes, description, brand, category, prices excluding and including VAT |
| `list_categories` | `productcategory.list` | optional `query`, `parent_id`, `page` | Category IDs, names, product counts |
| `check_stock` | `stock.list` | `product_id` | On-hand, reserved and available quantities per warehouse |
| `list_negative_stock` | `stock.list` | optional `query`, `page` | Stock rows below zero with product and warehouse |
| `stock_movements` | `stock.list` | `product_id`, optional `type`, `page` | Changes with quantity before and after, and reason |
| `list_purchase_orders` | `purchaseorder.list` | optional `state`, `supplier_id`, `page` | Supplier, state, receipt status, ordered, received and open amounts |
| `get_purchase_order` | `purchaseorder.get` | `purchase_order_id` | The same plus lines and goods receipts |
| `sales_summary` | `order.list` | `from`, `to` (RFC 3339, up to 366 days), optional `source` | Totals per currency |
| `sales_daily` | `order.list` | `from`, `to` (`YYYY-MM-DD`, up to 92 days), optional `source` | Orders, gross and net per day and currency |
| `sales_compare` | `order.list` | `from`, `to`, `compare_from`, `compare_to`, optional `source` | Both periods, differences and change in basis points |
| `top_products` | `order.list` | `from`, `to`, optional `source`, `limit` up to 10 | Best sellers per currency |
| `list_orders` | `order.list` | optional `status`, `customer_id`, `created_from`, `created_to`, `page` | Number, status, source, customer name, totals, milestones |
| `get_order_status` | `order.view` | `order_id` | Order number, status and milestones |
| `search_customers` | `relation.list` | `query`, optional `page` | Customer ID, type, name, reference, city, country |
| `top_customers` | `order.list` and `relation.list` | `from`, `to`, optional `source`, `limit` up to 10 | Customers by sales per currency |
| `list_invoices` | `invoice.list` | optional `statuses`, `customer_id`, `query`, `due_before` | Up to 10 invoices: number, status, customer name, dates, amounts |
| `get_invoice` | `invoice.view` | `invoice_id` | Status, dates, reference and amounts |
| `list_order_shipments` | `shipment.list` | `order_id`, optional `page` | State, carrier, service, tracking code and status |
| `list_sales_returns` | `salesreturn.list` and `salesreturn.get` | optional `return_id`, `page` | State, reason, order number, customer name, net, tax and credit |
| `prepare_order_draft` | `order.create` and `product.view`; `relation.list` for a customer | `lines` of 1–10 distinct product UUIDs and decimal quantity strings, optional `customer_id` | Proposed lines, customer name and an expiring Office review URL |
| `prepare_customer_draft` | `relation.create` | `type` of business or personal, `company_name` for a business, `last_name` for a person, optional `first_name`, `email`, `phone_number` | The proposed fields and an expiring Office review URL |

Workspace owners and administrators hold every permission above. Customer tools never return email addresses, phone numbers, street addresses, bank details or notes. Shipment tools return no addresses. Order status hides customers and lines.

Example draft arguments, using illustrative IDs, follow.

```json
{"lines":[{"product_id":"00000000-0000-4000-8000-000000000003","quantity":"2"}],"customer_id":"00000000-0000-4000-8000-000000000004"}
```

```json
{"type":"business","company_name":"Acme BV","email":"info@acme.example"}
```

The proposal stores encrypted temporary data with its kind, order or customer. Each kind maps to one fixed API call, `POST /orders` or `POST /relations`; nothing from the chat chooses the path. No MCP tool can approve it. Office requires the employee's same-origin, cookie-bound browser session, rechecks the original grant, permissions and the exact preview shown, then claims the decision once. Saving uses the employee's own credentials and a fixed idempotency key. Purchase orders, shipments and sales returns are read-only: the operation catalog marks those routes internal until their assistant review, the owner approved these six reads for MCP on 2026-12-18 (`approvedInternal` in `apps/office/lib/mcp/tools.ts`), and the server refuses to build a tool on any other marked route. Creating purchase orders, stock changes and reservations, order confirmation and cancellation, payments, shipments, refunds, edits, deletions and arbitrary writes are outside the connector.

## Troubleshooting

| Sign | Cause | Fix |
| --- | --- | --- |
| The client keeps asking to sign in | The Office session behind the grant ended, the grant expired, or the client secret is wrong | Sign in to Office, reconnect, then compare the secret with the `secrets` file |
| A tool is missing | The employee lacks its permission, or the client shows a cached list | Grant the permission in Office, then refresh the app or reconnect |
| `Not found in this workspace. Look up the ID first.` | The ID belongs to another workspace or does not exist | Let the assistant search first; check the connected workspace on `/mcp` |
| The review page says unavailable | The link expired after 10 minutes, was used, or was opened in another workspace or account | Switch to the right workspace in Office and ask for the draft again |
| The review page says changed | A price, product name or customer changed after the proposal | Ask for the draft again |
| HTTP 429 | More than 60 requests in a minute on one grant | Wait one minute |
| HTTP 404 on `/api/mcp` | `MCP_ENABLED` is not `true` or the workspace is not on the assistant allow-list | See Operator rollout |

## Operator rollout

1. Install the release and deployment scripts with `MCP_ENABLED=false` first. Deployment selects overlays before checkout. Configure the existing [Office assistant](ASSISTANT.md), including `ASSISTANT_ENABLED=true`, a nonempty `ASSISTANT_WORKSPACE_ALLOWLIST` of comma-separated workspace UUIDs, and the trusted internal `API_URL` ending in `/v1`. Changes to this allowlist affect both features.
2. Provision an isolated PostgreSQL database per environment over a private, authenticated connection. Apply [mcp.sql](mcp.sql) as its owner. Give a separate runtime login only CONNECT on this database, USAGE on schema `sayla_mcp` and SELECT, INSERT, UPDATE, DELETE on its two tables. Keep it separate from business and checkpoint databases. Verify server certificates for network connections. Size for up to four pooled connections per Office process.
3. Supply the four files below in the environment's `SECRETS_DIR` (default `./secrets`). Use separate secrets for each environment. The Office process must be able to read them. Do not commit them, log them or put them in browser-facing variables.

| Filename | Runtime setting for direct Node use | Value |
| --- | --- | --- |
| `mcp_database_url` | `MCP_DATABASE_URL` | Runtime login's PostgreSQL connection string |
| `mcp_encryption_key` | `MCP_ENCRYPTION_KEY` | 32 random bytes as 64 lowercase hex characters |
| `mcp_chatgpt_secret` | `MCP_CHATGPT_SECRET` | Independent random client secret |
| `mcp_claude_secret` | `MCP_CLAUDE_SECRET` | Independent random client secret |

Run `openssl rand -hex 32` separately for each random value in secure provisioning. Both client files must exist. Leave one empty to disable that client. Configure at least one. Direct Node deployments may use the listed variables or their `_FILE` alternatives, never both. Set `MCP_ORIGIN` to the exact HTTPS Office origin with no trailing slash. Compose supplies this value.

For staging, the overlay provides an isolated PostgreSQL instance with no TCP listener. Supply one additional file, `mcp_db_owner`, containing a unique random owner password readable by the PostgreSQL container. Only the database receives this secret. The runtime URL uses the socket, for example `postgresql://mcp_runtime:<url-encoded-password>@localhost/sayla_mcp?host=%2Frun%2Fmcp-pg`. With the staging overlay selected, start only `mcp-db` first, initialize the role and schema as above, and verify its permissions before restarting Office. The staging proxy preserves the shared allowlist and adds a rate limit for MCP paths.

4. Apply ingress request limits before authentication, including authorization, token, revocation and Office decision routes. The MCP server limits each active grant to 60 requests per minute. Keep cookies, authorization headers, request bodies, query strings, OAuth redirects and review URLs out of logs, analytics and shared caches. Allow the two discovery routes through the proxy. Keep staging access restrictions in force. Provider requests originate outside the user's browser.
5. Enable `MCP_ENABLED=true` in staging and redeploy Office through the normal deployment process. The overlay uses `https://staging-office.genesy.app`. Verify from an approved network. After pilot acceptance repeat separately for `https://office.genesy.app`. Never reuse credentials between them.

```sh
origin=https://staging-office.genesy.app
curl -fsS "$origin/.well-known/oauth-authorization-server"
curl -fsS "$origin/.well-known/oauth-protected-resource/api/mcp"
curl -si -X POST "$origin/api/mcp"
```

Expect the exact issuer and resource, then HTTP 401 with a Bearer resource metadata challenge. Disabled routes return 404. Authorization, token and revocation endpoints are under `/api/mcp/authorize`, `/api/mcp/token` and `/api/mcp/revoke`. Only the browser uses `/api/mcp/office`. Test both providers independently, including denial, insufficient rights, a second workspace, expired links, paired approvals, disconnect and an invalidated staff session. Call one tool from each area and run both draft kinds through approve and decline. Use synthetic test products and customers and confirm only deliberately approved records appear.

## Operations

- Use a separate disposable PostgreSQL database initialized with the same SQL for automated checks. In `apps/office`, set `MCP_TEST_DATABASE_URL` to that test database only and run `pnpm exec vitest run lib/mcp app/api/mcp`. The database test is skipped if unset. Run directly to avoid cached results.
- Expiry is enforced on use. New requests opportunistically remove old rows. Schedule regular cleanup even in quiet environments. Delete expired proposals, then grants expired more than 10 minutes ago. Grant deletion cascades to proposals. These tables are temporary and do not provide a durable audit log. Keep the normal Office order records and audit controls.
- For a pause, set `MCP_ENABLED=false` and redeploy before disabling the assistant. Pausing alone preserves unexpired grants. For a compromise, block ingress, revoke affected grants in the dedicated database and rotate the relevant secrets before re-enabling. Rotating the encryption key invalidates sealed credentials. Require reconnection after rotation.
