# ERP options for live testing

Researched 2026-11-30 from official vendor sources only. A URL follows each claim.
**UNVERIFIED** means no official page confirmed it. Section 4 is a recommendation, not a fact.

Verzo needs: purchase request → approval → PO; PO / receipt / vendor-bill matching; stock levels and
movements per location; sales order → fulfilment → invoice; reporting.

Caveat: some vendor pages render only with JavaScript or block automated reads (developer.intuit.com app
pages, developer.xero.com, developer.sage.com, help.core.cin7.com, help.acumatica.com). For those, the
facts come from the official page's search snippet. Re-check prices before you rely on them for a decision.

---

## 1. Self-hosted Odoo 19 Community: yes, the JSON-2 API is free to run

Verdict: the External JSON-2 API ships in the **Community** (LGPL) code for 19.0. It installs by itself and
uses API-key bearer auth. The purchase, stock, account and sale apps are Community too. The "Custom plan
only" note is about Odoo's paid **pricing plans**. A self-hosted Community install has no pricing plan, so
our existing Odoo client can be tested for free on a local `odoo:19` container.

| Fact | Source |
|---|---|
| `addons/rpc` exists in the community repo on branch 19.0. Its manifest says `'auto_install': True`, `'depends': ["base"]`, `'license': 'LGPL-3'` | https://github.com/odoo/odoo/blob/19.0/addons/rpc/__manifest__.py |
| `addons/rpc/controllers/json2.py` defines route `/json/2/<__model__>/<__method__>` with `methods=['POST']` and `auth='bearer'` (lines 49–55) | https://github.com/odoo/odoo/blob/19.0/addons/rpc/controllers/json2.py#L49-L55 |
| API keys are core: model `res.users.apikeys` (around line 1526); keys are checked with `scope='rpc'` | https://github.com/odoo/odoo/blob/19.0/odoo/addons/base/models/res_users.py |
| `purchase`, `stock`, `account`, `sale`, `purchase_requisition` all exist in the community repo on 19.0 (`purchase` and `purchase_requisition` manifests say LGPL-3) | https://github.com/odoo/odoo/tree/19.0/addons |
| Docker Hub official image tags `19.0-20261123, 19.0, 19` (also `20.0`/`latest`, so pin `odoo:19`) | https://github.com/docker-library/official-images/blob/master/library/odoo |
| The image installs the nightly **community** deb: `nightly.odoo.com/${ODOO_VERSION}/nightly/deb/odoo_...` | https://github.com/odoo/docker/blob/master/19.0/Dockerfile (line 78) |
| Docs: header `Authorization: bearer <api key>` | https://www.odoo.com/documentation/19.0/developer/reference/external_api.html |
| Docs note, quoted: "Access to data via the external API is only available on Custom Odoo pricing plans. Access to the external API is not available on One App Free or Standard plans." | same page |
| Pricing page: Standard hosts on "Odoo Online" only and does not list External API. Custom lists "Odoo Online / Odoo.sh / On-premise" and "External API". One App Free is Odoo Online | https://www.odoo.com/pricing-plan |
| XML-RPC / JSON-RPC (`/xmlrpc`, `/jsonrpc`) are removed in Odoo 22 (fall 2028) / Odoo Online 21.1 (winter 2027). JSON-2 is the replacement | external_api.html, "Migrating from XML-RPC / JSON-RPC" |

To be exact about the "Custom plan" line: it blocks Odoo-hosted Free and Standard databases. An Enterprise
subscription that runs on Odoo.sh or on-premise also needs Custom. A self-hosted Community database has no
subscription, so the plan line does not apply to it; the docs page does not say this in words. That reading
comes from the LGPL code above.

Gaps: Community lacks Enterprise-only apps such as Studio and some approval flows. `purchase`
double-validation (PO approval above an amount) **is in Community 19: OBSERVED (live, 2026-11-30, `odoo:19` =
19.0-20261123, local db)**. Settings "Purchase Order Approval" / "Levels of Approvals *" / "Minimum Amount";
with `two_step` and amount 0 a `Purchase / User` confirm lands in `to approve` and that user cannot approve.
Live gate L1 ran green against this container. Details: [facts/odoo-19-ops.md](facts/odoo-19-ops.md) (LIVE probes),
[facts/odoo-19.md](facts/odoo-19.md) (L1 live run), [SANDBOX.md §1b](SANDBOX.md).

---

## 2. "SendDesk" means Zendesk, which is not an ERP

Searches found no ERP product named "SendDesk". The user confirmed they meant **Zendesk**.

| Fact | Source |
|---|---|
| Zendesk is customer-service software (Support tickets, Help Center, Chat). Its own blog sets ERP apart from CRM | https://www.zendesk.com/blog/erp-vs-crm-whats-difference/ |
| Purchasing, inventory, invoicing: the Support API has none. Zendesk **Sell** (sales CRM) has `Orders` and `Products`. An order belongs to a deal (`deal_id`: "Id of the deal the order is associated to") | https://developer.zendesk.com/api-reference/sales-crm/resources/orders/ , https://developer.zendesk.com/api-reference/sales-crm/resources/products/ |
| No purchase orders, receipts, vendor bills, warehouses or shipments in the Zendesk API reference | **UNVERIFIED** as a negative (not found in the API reference nav) |
| Free trial: 14 days. Partners can get a "sponsored" instance for up to 5 agents that "does not expire after 14 days": start a trial, add the `d3v-` subdomain prefix, then file the request form | https://developer.zendesk.com/documentation/api-basics/getting-started/getting-a-trial-or-sponsored-account-for-development/ |
| "Customer developers or individual private app developers should use their own instances or sandboxes" | same page |
| API: v2, SSL-only, `api/v2/*.json`. Auth is an OAuth bearer token (recommended). API tokens via Basic auth are marked deprecated | https://developer.zendesk.com/api-reference/introduction/security-and-auth/ |
| Rate limits (Support API, requests/min): Team 200, Growth 400, Professional 400, Enterprise 700, Enterprise Plus 2500 | https://developer.zendesk.com/api-reference/introduction/rate-limits/ |
| Webhooks API exists | https://developer.zendesk.com/api-reference/webhooks/webhooks-api/webhooks/ |

Where it could fit Verzo: as a **side connector**, not ERP glue. Examples: open a ticket when a goods receipt
is short or a delivery is late, or show order and invoice status inside a ticket. It cannot be a source of
truth for POs, stock or invoices.

---

## 3. Candidate comparison

Coverage key: **Y** = native API object, **P** = partial, **N** = none, **?** = UNVERIFIED.
Columns: PO = purchase order, GR = goods receipt, Bill = vendor bill, Stock/loc = stock per location,
SO = sales order, Ful = fulfilment/shipment, Inv = sales invoice.

| ERP | Test env (cost, self-serve) | API / auth | PO | GR | Bill | Stock/loc | SO | Ful | Inv | Rate limit | Webhooks | Fit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Odoo 19 CE (self-host)** | Free Docker, no signup | JSON-2 POST, bearer API key | Y | Y | Y | Y | Y | Y | Y | none documented | ? (CE automation-rule webhooks UNVERIFIED) | SMB–mid |
| **ERPNext / Frappe** | Free Docker (`frappe_docker`), or Frappe Cloud 14-day trial, self-serve; sites from $5/mo | REST `/api/resource/<DocType>`, token or OAuth2 | Y | Y | Y | P | Y | Y | Y | opt-in on self-host | Y, HMAC-signed | SMB |
| **Zoho Inventory** | Free plan (50 orders, 2 locations) + 14-day trial; self-serve **?** | REST, OAuth (`Zoho-oauthtoken`) | Y (+ native approval API, Professional+) | Y | Y | Y | Y | Y | Y | 100/min/org; 1,000/day on Free (paid tiers differ between two official pages) | Y (workflow rules, **Premium+ only**) | SMB |
| **Dolibarr** | Free Docker (`dolibarr/dolibarr`), no signup; online demo | REST + Swagger, `DOLAPIKEY` header | Y | Y | Y | Y | Y | Y | Y | none documented | Y (Webhook module) | SMB |
| **Business Central** | Free trial; needs work/school email (Microsoft 365 tenant) | OData v4 REST v2.0, Entra OAuth2 (S2S ok) | Y | P (read; post via PO action) | Y | P (total only) | Y | P (read) | Y | 6,000 / 5 min per user | Y (subscriptions; no PO/receipt) | SMB–mid |
| **QuickBooks Online** | Free sandbox (up to 10, 2 years), self-serve | REST + GraphQL, OAuth2 | Y | N? | Y | P (no locations?) | N? | N? | Y | 500/min per company | Y, HMAC-signed | SMB |
| **Xero** | Free demo company (resets every 28 days); Starter tier free, 5 connections | REST, OAuth2 | Y | N | Y (ACCPAY) | P (one location) | N | N | Y (ACCREC) | 60/min, 1,000/day (Starter) | Y (no PO/item events) | SMB |
| **Katana MRP** | Free plan, "no card required", API included; self-serve **?** | REST, OpenAPI, bearer API key | Y | Y | P (via QBO/Xero) | Y | Y | Y | P (via QBO/Xero) | 60/min | Y | SMB? |
| **Cin7 Core** | 14-day trial, self-serve, no card; API is a paid add-on | REST v2, account-id + app-key headers | Y | Y | Y | Y | Y | Y | Y | 60/min | Y (Automation module) | small biz |
| **Sage Intacct** | No self-serve; paid Web Services licence through sales | REST OAuth2 (+ legacy XML) | Y | Y | Y | Y | Y | ? | Y | monthly tiers (100k+) | P (Smart Events, no retry) | mid-market |
| **Acumatica** | No self-serve; "Schedule a demo" / partner | Contract REST, OAuth2 | Y? | Y? | Y? | Y? | Y? | ? | Y? | 50–300/min by edition (half-verified) | Y (push notifications) | SMB–mid? |

### Sources per candidate

**ERPNext / Frappe**
- Trial and pricing: https://frappe.io/cloud/pricing. Self-host via `docker compose -f pwd.yml up -d` (evaluation only): https://github.com/frappe/frappe_docker
- REST and auth: https://docs.frappe.io/framework/user/en/api/rest
- PO, Purchase Receipt (accepted/rejected warehouse), Purchase Invoice: https://docs.frappe.io/erpnext/user/manual/en/purchase-receipt
- SO, Delivery Note, Sales Invoice: https://docs.frappe.io/erpnext/user/manual/en/delivery-note
- Material Request (requisition): https://docs.frappe.io/erpnext/user/manual/en/material-request. Its approval workflow is **UNVERIFIED**, and so is a stock-per-warehouse entity (Bin).
- Rate limits: https://docs.frappe.io/framework/deployment/rate-limiting. Frappe Cloud CPU quota per plan comes from a 2020 blog, so it is **UNVERIFIED** as current.
- Webhooks (HMAC-SHA256 in `X-Frappe-Webhook-Signature`): https://docs.frappe.io/framework/user/en/guides/integration/webhooks
- Fit, "small and medium businesses": https://frappe.io/erpnext

**Zoho Inventory / Books**
- Plans (Free: 50 orders, 1 user, 2 locations): https://www.zoho.com/inventory/pricing/
- Books: free under US$50K revenue; PO/SO need Professional or higher: https://www.zoho.com/books/pricing/
- API objects (Purchase Orders, Purchase Receives, Bills, Locations, Transfer Orders, Sales Orders, Packages, Shipment Orders, Invoices) and limits (100/min; per day Free 1,000 → Premium 10,000; HTTP 429): https://www.zoho.com/inventory/api/v1/introduction/
- Webhooks: https://www.zoho.com/us/inventory/kb/automation/create-webhook.html. Signing is **UNVERIFIED**.

**Corrections (2026-11-30, research report `~/.verzo/research/erp-research-2026-11-30.md`; full facts in [facts/zoho-inventory.md](facts/zoho-inventory.md))**
- **Webhooks are Premium ($129) and Enterprise only.** The comparison page shows a cross for Free, Standard and
  Professional and "Unlimited" for Premium and Enterprise; custom functions follow the same split:
  https://www.zoho.com/inventory/pricing-comparison/. The webhook KB page itself names no plan. A WebFetch re-read
  on 2026-11-30 saw "Unlimited" in two of five columns but could not map them to plans, so Z-L1 confirms it on
  the plan screen.
- **Two official daily-limit tables disagree.** API introduction: Free 1,000 / Standard 2,000 / Professional
  5,000 / Premium 10,000 / Enterprise 10,000 requests per day
  (https://www.zoho.com/inventory/api/v1/introduction/). Comparison page: 1,000 / 2,500 / 5,000 / 7,500 /
  10,000 calls per day (https://www.zoho.com/inventory/pricing-comparison/). Free is 1,000 on both. Both pages
  agree on 100 requests per minute per organization; 429 carries code 44 (minute), 45 (day) or 1070
  (concurrency: Free 5, paid 10 soft).
- **Native PO approval API exists.** `POST /purchaseorders/{id}/submit`, `…/approve`, `…/reject` (`reason`
  ≤ 500), `…/approve/final` ("bypassing the remaining approval sequence"), plus bulk `POST
  /purchaseorders/submit` and `/approve`; receives, bills, sales orders and invoices have the same verbs:
  https://www.zoho.com/inventory/api/v1/purchaseorders/. Purchase approvals need Professional ($79) or higher
  per the research report's reading of https://www.zoho.com/inventory/pricing-comparison/.

**Dolibarr**
- Docker: https://github.com/Dolibarr/dolibarr-docker. Demo and SaaS: https://www.dolibarr.org/
- REST module, `DOLAPIKEY`, explorer at `/api/index.php/explorer`: https://wiki.dolibarr.org/index.php/Module_Web_Services_API_REST_(developer)
- Coverage comes from API class files in https://github.com/Dolibarr/dolibarr (`supplierorders`, `receptions`, `supplierinvoices`, `warehouses`/`stockmovements`, `orders`, `shipments`, `invoices`). Only that the files exist was checked; no calls were made.
- Webhook module: https://github.com/Dolibarr/dolibarr/blob/develop/htdocs/core/modules/modWebhook.class.php

**Microsoft Dynamics 365 Business Central**
- Trial (work email, 30-day own-data trial, extend once): https://learn.microsoft.com/en-us/dynamics365/business-central/trial-faq
- Paid subscriptions include 3 sandboxes: https://learn.microsoft.com/en-us/dynamics365/business-central/dev-itpro/administration/environment-types
- Auth: https://learn.microsoft.com/en-us/dynamics365/business-central/dev-itpro/webservices/authenticate-web-services-using-oauth
- `purchaseOrders` + `receiveAndInvoice`: https://learn.microsoft.com/en-us/dynamics365/business-central/dev-itpro/api-reference/v2.0/resources/dynamics_purchaseorder
- `purchaseReceipts` (GET only): .../resources/dynamics_purchasereceipt
- `salesOrders` + `shipAndInvoice`: .../resources/dynamics_salesorder
- `salesShipments` (GET only): .../resources/dynamics_salesshipment
- `items.inventory` (total only): .../resources/dynamics_item
- Limits: https://learn.microsoft.com/en-us/dynamics365/business-central/dev-itpro/administration/operational-limits-online
- Webhooks (3-day expiry, no PO/receipt/shipment): https://learn.microsoft.com/en-us/dynamics365/business-central/dev-itpro/api-reference/v2.0/dynamics-subscriptions

**QuickBooks Online**
- Sandboxes: https://static.developer.intuit.com/output_html/qbo/docs/develop/sandboxes/sandbox-faqs.html. Sandbox calls are not metered: https://static.developer.intuit.com/output_html/qbo/docs/get-started/partner-faq.html
- Entities: https://static.developer.intuit.com/output_html/qbo/docs/learn/explore-the-quickbooks-online-api.html. Receipt, SalesOrder, shipment and per-location stock entities were not found; **UNVERIFIED** negatives.
- Limits: https://static.developer.intuit.com/output_html/qbo/docs/learn/limits-and-throttles.html
- App Partner Program (free Builder tier, 500k read calls/month): https://blogs.intuit.com/2025/05/15/introducing-the-intuit-app-partner-program/
- Webhooks: https://static.developer.intuit.com/output_html/qbo/docs/develop/webhooks/configure-webhooks.html

**Xero**
- Demo company and trial org: https://developer.xero.com/documentation/development-accounts/
- Developer pricing (AUD; Starter free, 5 connections): https://developer.xero.com/pricing
- PurchaseOrders: https://developer.xero.com/documentation/api/accounting/purchaseorders
- Items (tracked stock rises via ACCPAY bills): https://developer.xero.com/documentation/api/accounting/items
- Multi-location advice: https://developer.xero.com/documentation/guides/how-to-guides/inventory-integration-options/
- Limits: https://developer.xero.com/documentation/guides/oauth2/limits/
- Webhooks: https://developer.xero.com/documentation/guides/webhooks/overview/

**Katana MRP**
- Pricing (Free plan, API included): https://katanamrp.com/pricing/
- Auth: https://developer.katanamrp.com/docs/api-authentication
- PO receive with `location_id`: https://developer.katanamrp.com/reference/receivepurchaseorder.md
- Inventory by `variant_id` + `location_id`: https://developer.katanamrp.com/reference/the-inventory-object.md
- Fulfilment: https://developer.katanamrp.com/reference/create-sales-order-fulfillment.md
- Bills and invoices live in QBO/Xero: https://developer.katanamrp.com/changelog/new-invoiced-and-billed-webhook-events-for-sales-and-purchase-orders.md
- Rate limit (60/60 s; the page's example says 30): https://developer.katanamrp.com/reference/api-rate-limiting.md
- Webhooks: https://developer.katanamrp.com/reference/createwebhook.md

**Cin7 Core**
- Trial: https://www.cin7.com/start-a-free-trial/
- Pricing (API is a paid add-on; Standard $349/mo): https://www.cin7.com/pricing/
- API, coverage, 60/min limit, webhooks: https://dearinventory.docs.apiary.io/
- Omni API: **UNVERIFIED**, not researched.

**Sage Intacct**
- Licence via account manager: https://developer.sage.com/intacct/docs/1/sage-intacct-rest-api/get-started
- Sender ID authorisation: https://developer.intacct.com/support/faq/
- Transaction tiers: https://developer.sage.com/intacct/docs/developer-portal/api-essentials/txn-volume-concurrency-scaling/
- Smart Events: https://developer.intacct.com/customization-services/smart-event-examples/
- Fit: https://www.sage.com/en-us/sage-business-cloud/intacct/
- Exact PO, receiver and shipper document names depend on each company's setup: **UNVERIFIED**.

**Acumatica**
- No self-serve trial on https://www.acumatica.com/. A free developer sandbox is **UNVERIFIED**.
- REST and OAuth: https://www.acumatica.com/media/2020/09/AcumaticaERP_IntegrationDevelopmentGuide.pdf
- Entity names were confirmed only through MYOB's licensed copy of the guide, https://help.myob.com.au/advanced/Docs/Published/IntegrationDevelopmentGuide/, so they are **UNVERIFIED** on acumatica.com.
- Limits by edition: https://www.acumatica.com/media/2026/05/Acumatica-Licensing-Guide-April2026-Final-May-21.pdf (read from search excerpts only).

---

## 4. Ranked recommendation (RECOMMENDATION, NOT FACT)

1. **Self-hosted Odoo 19 Community first.** It unblocks the Odoo work we already built at zero cost:
   run `odoo:19` beside our dev Postgres, install purchase/stock/account/sale, create an API key, and point
   the existing JSON-2 client at it. It covers every Verzo object, with no signup and no rate limit. Risk: some
   approval features may be Enterprise-only, so check this in the container first.
2. **ERPNext (Frappe) second.** It is free in Docker and self-serve on Frappe Cloud. It covers all seven
   objects plus a requisition (Material Request) and has signed webhooks. Its generic `/api/resource/<DocType>`
   shape is close to Odoo's model/method style, so the connector should be cheap to build.
3. **Zoho Inventory third.** It is the strongest *hosted SaaS* option with a free plan: all seven objects,
   multi-location stock on the free tier, and documented limits. It proves Verzo against a real cloud
   tenant with OAuth, where the first two are self-hosted. Watch the 1,000 calls/day on the free plan.

Update 2026-11-30 (user decision): Zoho Inventory build starts now in parallel; NetSuite is the lowest priority.
Plan: [PLAN-ZOHO.md](PLAN-ZOHO.md).

Update 2026-11-30 (user decision): ERPNext build starts now in parallel, from the official source at v16.61.0.
Plan: [PLAN-ERPNEXT.md](PLAN-ERPNEXT.md); facts: [facts/erpnext.md](facts/erpnext.md). The source settles two UNVERIFIED
items above: Material Request approval = submit (`docstatus 1`) or a Frappe Workflow, and per-warehouse stock = `Bin`.

Not next: Business Central (needs a work-email Microsoft 365 tenant; receipts, shipments and per-location
stock are read-only or partial in the standard API). QBO and Xero (accounting only: no receipts, sales orders
or shipments). Sage Intacct, Acumatica and NetSuite (sales-gated). Dolibarr is a free fallback if ERPNext
disappoints. Katana and Cin7 suit manufacturing/inventory niches, and Cin7's API costs extra.

---

## 5. Widely used ERPs: vendor-stated counts (2026-11-30)

From the research report `~/.verzo/research/erp-research-2026-11-30.md`, Part 2. Each vendor counts something
different (customers, users, subscribers, finance teams), so the numbers are not comparable with each other.
**UNVERIFIED** = no official page gave a figure.

| ERP | Vendor count (as stated) | Source |
|---|---|---|
| SAP Business One | 85,000+ customers; also "83,000+" customers / 1.2M users | https://www.sap.com/products/erp/business-one.html ; https://news.sap.com/2025/12/global-success-of-sap-business-one/ |
| SAP S/4HANA Cloud Public | UNVERIFIED (30-day trial; integration not in trial) | https://www.sap.com/products/erp/s4hana/trial.html |
| Oracle NetSuite | 44,000+ | oracle.com (Nov 2026) |
| Epicor Kinetic | 23,000+ (as of 2024) | https://www.epicor.com/en/company/why |
| Infor CloudSuite | 60,000+ (old IDC excerpt; current figure UNVERIFIED) | — |
| Sage X3 / 200 / 50 | UNVERIFIED | — |
| Odoo | 28M+ users | https://www.odoo.com/page/about-us |
| Dynamics 365 Business Central | over 55,000 SMBs | https://www.microsoft.com/en-us/dynamics-365/products/business-central |
| QuickBooks | 7 million businesses | https://quickbooks.intuit.com/ |
| Xero | 4.6M subscribers (Jan 2026); 5.1M on the factsheet | https://www.xero.com/us/media/factsheet/ |
| Acumatica | 10K+ | https://www.acumatica.com/about-us/ |
| Sage Intacct | 30,000+ finance teams | (research report; vendor page) |
| ERPNext | UNVERIFIED | — |
| Zoho (all products) | 1M+ paying customers, 150M+ users (Feb 2026); Zoho Inventory alone UNVERIFIED | https://www.zoho.com/news/zoho-corporation-marks-30-years-now-supports-over-one-million-organisations.html |
