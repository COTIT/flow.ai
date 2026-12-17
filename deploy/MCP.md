# Sayla staff MCP setup

Office hosts a remote Streamable HTTP server for individually authorized staff. It is disabled by default. The production address below is a deployment target. Confirm discovery, sign-in and a test workspace before sharing it.

## Connect a team

1. An operator completes the deployment checks below. An administrator adds a custom OAuth app in [ChatGPT](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) or a remote custom connector in [Claude](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp). Limit access to a pilot group.
2. Enter `https://office.genesy.app/api/mcp` as the server URL. Select OAuth with a preregistered confidential client. Put the matching secret only in the provider's secure configuration. Never paste a secret, Office session, app key or review ticket into a chat.
3. Each employee connects with their own Office sign-in, checks the workspace and client name and chooses **Allow access**. Switch workspaces in Office before consenting if needed. Authorize each workspace separately. The assistant rollout list and current staff permissions still apply.
4. Try “Find the olive jacket, then check available stock by warehouse.” Ask for an order proposal only after checking the product. Open the single-use Office review link within 10 minutes. Check the workspace, items, quantities and estimated unit prices. **Decline** discards the proposal. **Approve and save draft** creates one unconfirmed order in the default warehouse. Review actual prices in Orders. If the result is uncertain, check Orders before trying again.
5. Open `https://office.genesy.app/mcp` to see connections and disconnect all clients for your account in the selected workspace. Disconnecting also invalidates associated pending proposals.

| Provider | OAuth client ID | Exact redirect URI |
| --- | --- | --- |
| ChatGPT | `sayla-chatgpt` | `https://chatgpt.com/connector_platform_oauth_redirect` |
| Claude | `sayla-claude` | `https://claude.ai/api/mcp/auth_callback` |

Provider support depends on workspace policy and client version. Require [OAuth authorization code with PKCE S256](https://modelcontextprotocol.io/specification/latest/basic/authorization), the exact resource URL on authorization and code exchange, and client_secret_basic or client_secret_post. The scope is `sayla:assist`. With `offline_access`, access tokens last 15 minutes and refresh tokens rotate within an absolute seven-day grant. Otherwise access lasts one hour. The original Office session must remain valid. Authorization codes expire after 90 seconds. Dynamic registration and alternate callbacks are disabled. If a client cannot meet these requirements, leave it disabled. See [OpenAI authentication](https://developers.openai.com/apps-sdk/build/auth/).

## Tools

The server lists only tools the current employee can use. It accepts no caller-supplied workspace, custom path, raw request, password or approval parameter. Responses can contain business data. Apply the company's provider retention and sharing policies before enabling a workspace.

| Tool | Inputs | Result |
| --- | --- | --- |
| `search_products` | `query`, optional 1-based `page` | Product identifiers, references, names, status and catalog prices |
| `check_stock` | `product_id` UUID | On-hand, reserved and available quantities |
| `sales_summary` | RFC 3339 `from` inclusive and `to` exclusive, up to 366 days, optional `source` of office, storefront or till | Totals per currency in minor units with decimal precision |
| `get_order_status` | `order_id` UUID | Order number, status and milestones |
| `prepare_order_draft` | `lines` of 1–10 distinct product UUIDs and decimal quantity strings | Proposed lines and an expiring Office review URL |

Example draft arguments, using an illustrative product ID, follow.

```json
{"lines":[{"product_id":"00000000-0000-4000-8000-000000000003","quantity":"2"}]}
```

The proposal stores encrypted temporary data. No MCP tool can approve it. Office requires the employee's same-origin, cookie-bound browser session, rechecks the original grant, permissions and catalog preview, then claims the decision once. Saving uses the employee's own credentials and a fixed idempotency key. Stock reservations, order confirmation, payments, shipments, refunds and arbitrary writes are outside the connector.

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

Expect the exact issuer and resource, then HTTP 401 with a Bearer resource metadata challenge. Disabled routes return 404. Authorization, token and revocation endpoints are under `/api/mcp/authorize`, `/api/mcp/token` and `/api/mcp/revoke`. Only the browser uses `/api/mcp/office`. Test both providers independently, including denial, insufficient rights, a second workspace, expired links, paired approvals, disconnect and an invalidated staff session. Use synthetic test products and confirm only a deliberately approved draft appears.

## Operations

- Use a separate disposable PostgreSQL database initialized with the same SQL for automated checks. In `apps/office`, set `MCP_TEST_DATABASE_URL` to that test database only and run `pnpm exec vitest run lib/mcp app/api/mcp`. The database test is skipped if unset. Run directly to avoid cached results.
- Expiry is enforced on use. New requests opportunistically remove old rows. Schedule regular cleanup even in quiet environments. Delete expired proposals, then grants expired more than 10 minutes ago. Grant deletion cascades to proposals. These tables are temporary and do not provide a durable audit log. Keep the normal Office order records and audit controls.
- For a pause, set `MCP_ENABLED=false` and redeploy before disabling the assistant. Pausing alone preserves unexpired grants. For a compromise, block ingress, revoke affected grants in the dedicated database and rotate the relevant secrets before re-enabling. Rotating the encryption key invalidates sealed credentials. Require reconnection after rotation.
