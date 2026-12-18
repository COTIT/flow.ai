# Route reference

Every route of the Sayla API, generated from `openapi.json` and the operation catalog. Do not edit by hand: run `node scripts/api-routes.mjs` in `apps/api`. `scripts/api-routes.test.mjs` fails when this file is stale.

Think of it as the index at the back of a book: one entry per route with who may call it, what it takes and what it answers. The chapter that explains the rules is the linked contract file. Request and response shapes named here are defined in `openapi.json` under `components.schemas`.

908 routes in 104 groups. 569 link to a written contract; the other 339 are described here and in the spec only.

Every path is under `/v1`. `{workspace}` is the workspace id and is left out of the Path lines. Errors follow `conventions.md`.

## Groups

- [accounting](#accounting) (47)
- [app_keys](#app-keys) (3)
- [approvals](#approvals) (9)
- [assistant](#assistant) (37)
- [attention](#attention) (6)
- [auth](#auth) (7)
- [bank_reconciliations](#bank-reconciliations) (2)
- [bank_statements](#bank-statements) (4)
- [contacts](#contacts) (3)
- [currencies](#currencies) (5)
- [currency_rates](#currency-rates) (3)
- [custom_statuses](#custom-statuses) (5)
- [custom_types](#custom-types) (5)
- [customer_deposits](#customer-deposits) (4)
- [deal_pipelines](#deal-pipelines) (7)
- [deals](#deals) (8)
- [discount_groups](#discount-groups) (8)
- [discounts](#discounts) (5)
- [email_profiles](#email-profiles) (5)
- [email_templates](#email-templates) (6)
- [farm_bug_reports](#farm-bug-reports) (3)
- [farm_crops](#farm-crops) (3)
- [farm_documents](#farm-documents) (3)
- [farm_equipment](#farm-equipment) (7)
- [farm_loans](#farm-loans) (4)
- [farm_logins](#farm-logins) (10)
- [farm_market](#farm-market) (20)
- [farm_memberships](#farm-memberships) (4)
- [farm_passbook](#farm-passbook) (6)
- [farm_payouts](#farm-payouts) (6)
- [farm_pue](#farm-pue) (7)
- [farm_records](#farm-records) (32)
- [farm_supply](#farm-supply) (12)
- [farm_surveys](#farm-surveys) (20)
- [farm_tower](#farm-tower) (3)
- [farm_villages](#farm-villages) (5)
- [farm_vouchers](#farm-vouchers) (8)
- [files](#files) (4)
- [flow_scenes](#flow-scenes) (4)
- [group](#group) (23)
- [hourly_rates](#hourly-rates) (5)
- [imports](#imports) (7)
- [integrations](#integrations) (21)
- [invites](#invites) (6)
- [invoice_payments](#invoice-payments) (3)
- [invoices](#invoices) (20)
- [legacy_return_costs](#legacy-return-costs) (1)
- [lots](#lots) (14)
- [messages](#messages) (5)
- [nav_prefs](#nav-prefs) (3)
- [orders](#orders) (17)
- [payments](#payments) (10)
- [pdf_templates](#pdf-templates) (7)
- [permissions](#permissions) (1)
- [price_corrections](#price-corrections) (5)
- [pricing](#pricing) (2)
- [product_brands](#product-brands) (5)
- [product_bulk](#product-bulk) (20)
- [product_categories](#product-categories) (5)
- [product_fields](#product-fields) (5)
- [product_variants](#product-variants) (6)
- [products](#products) (14)
- [purchase_cost_adjustments](#purchase-cost-adjustments) (7)
- [purchase_orders](#purchase-orders) (9)
- [purchase_receipts](#purchase-receipts) (5)
- [purchase_returns](#purchase-returns) (8)
- [purchase_units](#purchase-units) (3)
- [relations](#relations) (6)
- [reports_cross](#reports-cross) (5)
- [review_cases](#review-cases) (4)
- [sales_groups](#sales-groups) (5)
- [sales_return_restocks](#sales-return-restocks) (2)
- [sales_returns](#sales-returns) (12)
- [scheduled_reports](#scheduled-reports) (5)
- [search](#search) (2)
- [settings](#settings) (2)
- [shipment_methods](#shipment-methods) (5)
- [shipments](#shipments) (11)
- [shipping](#shipping) (2)
- [special_offers](#special-offers) (10)
- [stock](#stock) (11)
- [stocktakes](#stocktakes) (8)
- [storage_locations](#storage-locations) (3)
- [storefront](#storefront) (17)
- [storefront_connection](#storefront-connection) (2)
- [storefront_design](#storefront-design) (14)
- [supplier_bills](#supplier-bills) (11)
- [supplier_payments](#supplier-payments) (9)
- [supply_chain](#supply-chain) (4)
- [supply_links](#supply-links) (5)
- [tax_profiles](#tax-profiles) (6)
- [teams](#teams) (8)
- [till](#till) (36)
- [users](#users) (5)
- [vat_groups](#vat-groups) (5)
- [warehouse_bins](#warehouse-bins) (6)
- [warehouse_locations](#warehouse-locations) (6)
- [warehouse_rows](#warehouse-rows) (5)
- [warehouse_sections](#warehouse-sections) (5)
- [warehouse_shelves](#warehouse-shelves) (5)
- [warehouses](#warehouses) (6)
- [webhooks](#webhooks) (6)
- [workflows](#workflows) (75)
- [workspaces](#workspaces) (2)

## accounting

### `GET /v1/workspace/{workspace}/accounting/accounts`

List the chart of accounts

- Operation: `accounting_accounts_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_AccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/accounts`

Create a ledger account

- Operation: `accounting_accounts_create`
- Access: user token; permission `accounting.read` and `accounting.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_AccountPayload` as application/json
- Answers: 201 `Envelope_AccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/accounts/{account}`

Get one ledger account

- Operation: `accounting_accounts_get`
- Access: user token; permission `accounting.read`
- Path: `account`
- Answers: 200 `Envelope_AccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/accounting/accounts/{account}`

Rename or (de)activate a ledger account

- Operation: `accounting_accounts_update`
- Access: user token; permission `accounting.read` and `accounting.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `account`
- Headers: `Idempotency-Key` (required)
- Body: `Action_AccountPatch` as application/json
- Answers: 200 `Envelope_AccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/activate`

Activate the books from a reviewed opening

- Operation: `accounting_activate`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Action_ActivatePayload` as application/json
- Answers: 200 `Envelope_SetupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/bank-accounts`

List bank accounts

- Operation: `accounting_bank_accounts_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Answers: 200 `Envelope_Vec_BankAccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/bank-accounts`

Add a bank account money can be attributed to

- Operation: `accounting_bank_accounts_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_BankAccountPayload` as application/json
- Answers: 201 `Envelope_BankAccountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/cash-adjustments`

Post a reviewed cash adjustment Member authority.

- Operation: `accounting_cash_adjustments_create`
- Access: user token; permission `accounting.read` and `cashregister.adjust`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_OfficeAdjustPayload` as application/json
- Answers: 201 `Envelope_CashAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md), [till.md](till.md)

### `POST /v1/workspace/{workspace}/accounting/cash-adjustments/review`

Preview a cash adjustment (no writes)

- Operation: `accounting_cash_adjustments_create_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `OfficeReviewRequest` as application/json
- Answers: 200 `Envelope_AdjustReviewResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/cash-places`

Drawers and vaults with book cash Balance = reviewed adjustments + posted place movements, minor units.

- Operation: `accounting_cash_places_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Answers: 200 `Envelope_Vec_CashPlaceResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/exceptions`

List accounting exceptions

- Operation: `accounting_exceptions_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `state`, `before`, `limit`
- Answers: 200 `Envelope_Vec_ExceptionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/exceptions/{exception}`

Read an accounting exception

- Operation: `accounting_exceptions_get`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `exception`
- Answers: 200 `Envelope_ExceptionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/exceptions/{exception}/resolve`

Resolve an accounting exception

- Operation: `accounting_exceptions_resolve`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `exception`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ResolvePayload` as application/json
- Answers: 200 `Envelope_ExceptionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/exceptions/{exception}/resolve/review`

Preview resolving an accounting exception

- Operation: `accounting_exceptions_resolve_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `exception`
- Body: `ResolveReviewBody` as application/json
- Answers: 200 `Envelope_ResolveReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/exceptions/{exception}/retry`

Retry posting a provider observation

- Operation: `accounting_exceptions_retry`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `exception`
- Headers: `Idempotency-Key` (required)
- Body: `Action_RetryPayload` as application/json
- Answers: 200 `Envelope_ExceptionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/fiscal-years`

List fiscal years

- Operation: `accounting_years_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_YearResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/fiscal-years`

Create a fiscal year

- Operation: `accounting_years_create`
- Access: user token; permission `accounting.read` and `accounting.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_YearPayload` as application/json
- Answers: 201 `Envelope_YearResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/fiscal-years/{year}/close`

Post the year-end close, then close the final period and the year

- Operation: `accounting_year_close`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `year`
- Headers: `Idempotency-Key` (required)
- Body: `Action_PostPayload` as application/json
- Answers: 200 `Envelope_YearCloseResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/fiscal-years/{year}/close/review`

Preview a fiscal year's year-end close (no writes)

- Operation: `accounting_year_close_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `year`
- Answers: 200 `Envelope_YearCloseResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/journals`

List journals, newest date first

- Operation: `accounting_journals_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/journals`

Create a manual draft journal

- Operation: `accounting_journals_create`
- Access: user token; permission `accounting.read` and `accounting.journal_create`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_JournalPayload` as application/json
- Answers: 201 `Envelope_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/journals/{journal}`

Read one journal with its lines

- Operation: `accounting_journals_get`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `journal`
- Answers: 200 `Envelope_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/accounting/journals/{journal}`

Replace a manual draft journal

- Operation: `accounting_journals_update`
- Access: user token; permission `accounting.read` and `accounting.journal_create`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `journal`
- Headers: `Idempotency-Key` (required)
- Body: `Action_JournalPayload` as application/json
- Answers: 200 `Envelope_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/journals/{journal}/post`

Post a reviewed manual draft

- Operation: `accounting_journals_post`
- Access: user token; permission `accounting.read` and `accounting.post`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `journal`
- Headers: `Idempotency-Key` (required)
- Body: `Action_PostPayload` as application/json
- Answers: 200 `Envelope_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/journals/{journal}/post/review`

Preview posting a draft (no writes)

- Operation: `accounting_journals_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `journal`
- Answers: 200 `Envelope_ReviewResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/journals/{journal}/reverse`

Reverse a posted manual journal into an open period

- Operation: `accounting_journals_reverse`
- Access: user token; permission `accounting.read` and `accounting.reverse`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `journal`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReversePayload` as application/json
- Answers: 200 `Envelope_JournalResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/journals/{journal}/reverse/review`

Preview reversing a posted manual journal (no writes)

- Operation: `accounting_journals_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `journal`
- Body: `ReverseReviewBody` as application/json
- Answers: 200 `Envelope_ReviewResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/opening-baselines`

The opening's receivables and payables, as corrected

- Operation: `accounting_opening_baselines_list`
- Access: user token; permission `accounting.read`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/opening-corrections`

Append a reviewed opening correction in the current period

- Operation: `accounting_opening_corrections_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_CorrectionPayload` as application/json
- Answers: 201 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/opening-corrections/review`

Preview a typed opening correction (no writes)

- Operation: `accounting_opening_corrections_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `CorrectionPayload` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/opening/validate`

Review staged opening batches (no writes)

- Operation: `accounting_opening_validate`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `ReviewBody` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/periods`

List posting periods

- Operation: `accounting_periods_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PeriodResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/periods`

Create a posting period inside a fiscal year

- Operation: `accounting_periods_create`
- Access: user token; permission `accounting.read` and `accounting.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_PeriodPayload` as application/json
- Answers: 201 `Envelope_PeriodResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/accounting/periods/{period}/close`

Close an ordinary period whose close checks pass

- Operation: `accounting_periods_close`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `period`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ClosePayload` as application/json
- Answers: 200 `Envelope_PeriodResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/periods/{period}/revalue`

Post a reviewed FX revaluation of a period

- Operation: `accounting_periods_revalue`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `period`
- Headers: `Idempotency-Key` (required)
- Body: `Action_RevaluePayload` as application/json
- Answers: 200 `Envelope_RevaluationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/periods/{period}/revalue/review`

Preview a period's FX revaluation (no writes)

- Operation: `accounting_periods_revalue_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `period`
- Body: `RevalueReviewBody` as application/json
- Answers: 200 `Envelope_RevaluationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/reports/balance-sheet`

Balance sheet on as_of

- Operation: `accounting_balance_sheet`
- Access: user token; permission `accounting.read`
- Query: `as_of` (required)
- Answers: 200 `Envelope_BalanceSheetResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/close-checks`

Close checks of a period

- Operation: `accounting_close_checks`
- Access: user token; permission `accounting.read`
- Query: `period_id` (required)
- Answers: 200 `Envelope_CloseChecksResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/reports/general-ledger`

General ledger of one account for [from, to)

- Operation: `accounting_general_ledger`
- Access: user token; permission `accounting.read`
- Query: `account_id` (required), `from` (required), `to` (required), `page`, `page_size`
- Answers: 200 `Envelope_GeneralLedgerResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/inventory-valuation`

Inventory valuation on as_of

- Operation: `accounting_inventory_valuation`
- Access: user token; permission `accounting.read`
- Query: `as_of` (required), `warehouse_id`
- Answers: 200 `Envelope_InventoryValuationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/party-ledger`

Party ledger of one relation for [from, to)

- Operation: `accounting_party_ledger`
- Access: user token; permission `accounting.read`
- Query: `relation_id` (required), `from` (required), `to` (required), `page`, `page_size`
- Answers: 200 `Envelope_PartyLedgerResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/payables-aging`

Payables aging on as_of

- Operation: `accounting_payables_aging`
- Access: user token; permission `accounting.read`
- Query: `as_of` (required), `relation_id`, `page`, `page_size`
- Answers: 200 `Envelope_AgingResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/profit-and-loss`

Profit and loss for [from, to)

- Operation: `accounting_profit_and_loss`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `from` (required), `to` (required)
- Answers: 200 `Envelope_ProfitAndLossResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/receivables-aging`

Receivables aging on as_of

- Operation: `accounting_receivables_aging`
- Access: user token; permission `accounting.read`
- Query: `as_of` (required), `relation_id`, `page`, `page_size`
- Answers: 200 `Envelope_AgingResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/reports/trial-balance`

Trial balance for [from, to)

- Operation: `accounting_trial_balance`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `from` (required), `to` (required)
- Answers: 200 `Envelope_TrialBalanceResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/accounting/setup`

Read the workspace book's setup

- Operation: `accounting_setup_get`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Answers: 200 `Envelope_SetupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/accounting/setup`

Change setup (currency, timezone, role mappings) before activation

- Operation: `accounting_setup_update`
- Access: user token; permission `accounting.read` and `accounting.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Action_SetupPayload` as application/json
- Answers: 200 `Envelope_SetupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## app-keys

### `GET /v1/workspace/{workspace}/app-keys`

List app keys

- Operation: `app_keys_list`
- Access: user token; permission `workspace_admin`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_AppKeyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [app-keys.md](app-keys.md), [till.md](till.md)

### `POST /v1/workspace/{workspace}/app-keys`

Issue an app key

- Operation: `app_keys_create`
- Access: user token; permission `workspace_admin`
- Body: `CreateAppKeyRequest` as application/json
- Answers: 201 `Envelope_AppKeyCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [app-keys.md](app-keys.md), [till.md](till.md)

### `DELETE /v1/workspace/{workspace}/app-keys/{key}`

Revoke an app key

- Operation: `app_keys_revoke`
- Access: user token; permission `workspace_admin`
- Path: `key`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [app-keys.md](app-keys.md)

## approvals

### `GET /v1/workspace/{workspace}/approvals/policies`

List approval policies

- Operation: `approvals_policies_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PolicyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/policies`

Create an approval policy One active policy per workflow and currency.

- Operation: `approvals_policies_create`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Body: `CreatePolicyRequest` as application/json
- Answers: 201 `Envelope_PolicyCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/policies/{policy}`

Update an approval policy

- Operation: `approvals_policies_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `policy`
- Body: `UpdatePolicyRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/approvals/requests`

List approval requests Newest first, without `snapshot`.

- Operation: `approvals_requests_list`
- Access: user token
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Members see their own requests; integration.view, integration.approve, integration.approve_high, integration.reconcile or integration.manage see every request
- Query: `workflow_key`, `status`, `scope`, `page`, `page_size`
- Answers: 200 `Paginated_ApprovalRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/approvals/requests/{request}`

Get an approval request Full request with `snapshot`.

- Operation: `approvals_requests_get`
- Access: user token
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Members see their own requests; integration.view, integration.approve, integration.approve_high, integration.reconcile or integration.manage see every request
- Path: `request`
- Answers: 200 `Envelope_ApprovalRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/requests/{request}/approve`

Approve a request Not the requester (owner included: 403 `four_eyes_required`).

- Operation: `approvals_requests_approve`
- Access: user token; permission one of `integration.approve`, `integration.approve_high`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Four-eyes: the requester cannot decide their own request
- Rule: Request must be pending and need a permission the member holds (integration.approve_high also covers integration.approve)
- Path: `request`
- Headers: `Idempotency-Key`
- Body: `DecideRequest` as application/json
- Answers: 200 `Envelope_ApprovalRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/requests/{request}/reject`

Reject a request Not the requester (owner included: 403 `four_eyes_required`).

- Operation: `approvals_requests_reject`
- Access: user token; permission one of `integration.approve`, `integration.approve_high`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Four-eyes: the requester cannot decide their own request
- Rule: Request must be pending and need a permission the member holds (integration.approve_high also covers integration.approve)
- Path: `request`
- Headers: `Idempotency-Key`
- Body: `DecideRequest` as application/json
- Answers: 200 `Envelope_ApprovalRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/requests/{request}/resubmit`

Resubmit a rejected or returned request The requester or `integration.manage`.

- Operation: `approvals_requests_resubmit`
- Access: user token
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Only the requester or a member with integration.manage may resubmit
- Path: `request`
- Headers: `Idempotency-Key`
- Body: `ResubmitRequest` as application/json
- Answers: 201 `Envelope_Resubmitted`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/approvals/requests/{request}/return`

Return a request to its requester Not the requester (owner included: 403 `four_eyes_required`).

- Operation: `approvals_requests_return`
- Access: user token; permission one of `integration.approve`, `integration.approve_high`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Rule: Four-eyes: the requester cannot decide their own request
- Rule: Request must be pending and need a permission the member holds (integration.approve_high also covers integration.approve)
- Path: `request`
- Headers: `Idempotency-Key`
- Body: `DecideRequest` as application/json
- Answers: 200 `Envelope_ApprovalRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## assistant

### `GET /v1/assistant/cleanup`

Internal signed inventory survives logout; never model-discoverable.

- Operation: `assistant_cleanup_list`
- Access: assistant bridge
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Trusted signed cleanup bridge; independent of user login expiry
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Answers: 200 `ControlListDoc`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `POST /v1/assistant/cleanup/{session}/ack`

Internal signed ack follows confirmed whole-conversation deletion.

- Operation: `assistant_cleanup_ack`
- Access: assistant bridge
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Trusted signed cleanup bridge; independent of user login expiry
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Path: `session`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `POST /v1/assistant/conversations/ingest`

Replace provisional complete text with signed canonical snapshot.

- Operation: `assistant_conversations_ingest`
- Access: assistant bridge
- Rule: Signed bridge ingestion after native signature validation or fixed-origin reconciliation
- Rule: Allocated source and agent must match; deleted content cannot be restored; final snapshot immutable
- Body: `IngestInput` as application/json
- Answers: 200 `Envelope_ConversationStateResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant-conversations.md](assistant-conversations.md)

### `POST /v1/assistant/gaps/{gap}/follow-up`

Set one follow-up signal within 10 minutes of the gap; signature only, filtered by workspace.

- Operation: `assistant_gaps_follow_up`
- Access: assistant bridge
- Rule: Gap id and workspace id must match; another workspace gets 404
- Rule: One follow-up per gap within 10 minutes; route pattern only
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Path: `gap`
- Body: `FollowUpInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `POST /v1/workspace/{workspace}/assistant/actions`

Persist exact bounded business draft, never approving model output.

- Operation: `assistant_actions_create`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Rule: Raw multipart body_sha256/content_type proposals additionally require signed bridge proof
- Body: `ProposalInput` as application/json
- Answers: 201 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `GET /v1/workspace/{workspace}/assistant/actions/{action}`

Read durable status; consumed/expired drafts are absent.

- Operation: `assistant_actions_get`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `action`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/actions/{action}/approve`

Approve only signature-authenticated UI/explicit-instruction proof from bridge.

- Operation: `assistant_actions_approve`
- Access: assistant bridge + user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Path: `action`
- Body: `ActionInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/actions/{action}/cancel`

Cancel wins only before dispatch.

- Operation: `assistant_actions_cancel`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `action`
- Body: `ActionInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches`

Capture exact ordered business drafts.

- Operation: `assistant_batches_create`
- Access: assistant bridge + user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Rule: Timestamped HMAC bridge signature over exact method, path and body; model tools cannot approve or start
- Body: `BatchInput` as application/json
- Answers: 201 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/batches/{batch}`

Read owned batch with permission-projected child reviews.

- Operation: `assistant_batches_get`
- Access: user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Path: `batch`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches/{batch}/advance`

Acknowledge verified completion before another child can dispatch.

- Operation: `assistant_batches_advance`
- Access: assistant bridge + user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Rule: Timestamped HMAC bridge signature over exact method, path and body; model tools cannot approve or start
- Path: `batch`
- Body: `AdvanceInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches/{batch}/approve`

Approve one immutable batch after independent user consent.

- Operation: `assistant_batches_approve`
- Access: assistant bridge + user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Rule: Timestamped HMAC bridge signature over exact method, path and body; model tools cannot approve or start
- Path: `batch`
- Body: `ActionInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches/{batch}/cancel`

Cancel unclaimed remainder without undoing admitted effects.

- Operation: `assistant_batches_cancel`
- Access: user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Path: `batch`
- Body: `PauseInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches/{batch}/pause`

Pause future admissions; admitted work may finish.

- Operation: `assistant_batches_pause`
- Access: user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Path: `batch`
- Body: `PauseInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/batches/{batch}/start`

Claim one private request-bound controller.

- Operation: `assistant_batches_start`
- Access: assistant bridge + user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Rule: Timestamped HMAC bridge signature over exact method, path and body; model tools cannot approve or start
- Path: `batch`
- Body: `ActionInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/conversations`

List own durable conversations.

- Operation: `assistant_conversations_list`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Query: `session_id`, `cursor`, `revision`, `q`, `source_id`, `limit`, `tail`
- Answers: 200 `Envelope_ConversationListResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant-conversations.md](assistant-conversations.md)

### `POST /v1/workspace/{workspace}/assistant/conversations`

Create durable member dialogue.

- Operation: `assistant_conversations_create`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Body: `CreateInput` as application/json
- Answers: 201 `Envelope_ConversationResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant-conversations.md](assistant-conversations.md)

### `GET /v1/workspace/{workspace}/assistant/conversations/{conversation}`

Read own dialogue metadata and bounded sources.

- Operation: `assistant_conversations_get`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Path: `conversation`
- Query: `source_before`, `source_limit`
- Answers: 200 `Envelope_ConversationDetailResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/assistant/conversations/{conversation}`

Erase dialogue content and retain cleanup tombstone.

- Operation: `assistant_conversations_delete`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Path: `conversation`
- Answers: 200 `Envelope_ConversationStateResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/conversations/{conversation}/end`

End linked execution controls; final flush remains valid.

- Operation: `assistant_conversations_end`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Path: `conversation`
- Answers: 200 `Envelope_ConversationResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/conversations/{conversation}/events`

Store original execution login observations without tool state.

- Operation: `assistant_conversations_events`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Rule: Source and execution session require exact original login; client dialogue remains provisional
- Path: `conversation`
- Body: `EventsInput` as application/json
- Answers: 200 `Envelope_ConversationResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/conversations/{conversation}/messages`

Page exact dialogue text under content revision.

- Operation: `assistant_conversations_messages`
- Access: user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Path: `conversation`
- Query: `session_id`, `cursor`, `revision`, `q`, `source_id`, `limit`, `tail`
- Answers: 200 `Envelope_ConversationMessagesResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/conversations/{conversation}/sources`

Bind provider source after signed execution attachment.

- Operation: `assistant_conversations_sources_create`
- Access: assistant bridge + user token
- Rule: Workspace and user ownership across authorized logins; current membership required
- Rule: Conversation tombstones and content revisions prevent stale writes and resurrection
- Rule: Signed provider binding must match active execution session and exact original login; competing active source rejected
- Path: `conversation`
- Body: `SourceInput` as application/json
- Answers: 201 `Envelope_ConversationSourceResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/gaps`

Record one gap for this workspace; Office bridge signature required.

- Operation: `assistant_gaps_create`
- Access: assistant bridge + user token
- Rule: Workspace member bearer; row stored under that workspace only
- Rule: Redacted catalog-word intent; no transcripts, names, numbers or record data
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Body: `GapInput` as application/json
- Answers: 201 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `POST /v1/workspace/{workspace}/assistant/sessions`

Start login-bound session; task ownership uses same server-generated id.

- Operation: `assistant_sessions_create`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Body: `SessionInput` as application/json
- Answers: 201 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant.md](assistant.md)

### `GET /v1/workspace/{workspace}/assistant/sessions/{session}`

Inspect only this login's session, including expired history; `with=identity` adds `/me/workspaces` ids, this workspace's `/me` permissions and `/farm/me` roles.

- Operation: `assistant_sessions_get`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Query: `with`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/assistant/sessions/{session}`

End session; remote references remain until cleanup confirms provider deletion.

- Operation: `assistant_sessions_close`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/sessions/{session}/actions`

Restore owned pending drafts and unknown action history after reload.

- Operation: `assistant_actions_list`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Query: `before`
- Answers: 200 `ControlListDoc`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/sessions/{session}/attach`

Bind provider conversation created by trusted bridge; replacement refused.

- Operation: `assistant_sessions_attach`
- Access: assistant bridge + user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Path: `session`
- Body: `AttachInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [assistant-conversations.md](assistant-conversations.md)

### `GET /v1/workspace/{workspace}/assistant/sessions/{session}/batches`

Read bounded owned session batch summaries.

- Operation: `assistant_batches_list`
- Access: user token
- Rule: Workspace, actor, exact login and session ownership; native HTTP authorization remains required
- Rule: Immutable ordered fingerprint, once-only child claims and request-bound controller fencing
- Path: `session`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/sessions/{session}/heartbeat`

Heartbeat cannot revive ended session or extend one-hour hard expiry.

- Operation: `assistant_sessions_heartbeat`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/sessions/{session}/price-import`

Match price-list rows to this workspace's products; read only, review comes later as a batch.

- Operation: `assistant_price_import_resolve`
- Access: user token; permission `product.update`
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; matches only this workspace's products
- Path: `session`
- Body: `PriceImportInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/sessions/{session}/uploads`

Restore at most ten upload references belonging to this session and login.

- Operation: `assistant_uploads_list`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Answers: 200 `ControlListDoc`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/sessions/{session}/uploads`

Reserve one of ten lifetime files, at most two concurrently.

- Operation: `assistant_uploads_reserve`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`
- Body: `UploadInput` as application/json
- Answers: 201 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/assistant/sessions/{session}/uploads/{upload}`

Read one provider file reference only through its original owned session.

- Operation: `assistant_uploads_get`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`, `upload`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/assistant/sessions/{session}/uploads/{upload}`

Cancel reservation; remote references remain cleanup-visible.

- Operation: `assistant_uploads_cancel`
- Access: user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Path: `session`, `upload`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/assistant/sessions/{session}/uploads/{upload}/complete`

Record provider file only after trusted upload; no bytes/names enter ledger.

- Operation: `assistant_uploads_complete`
- Access: assistant bridge + user token
- Rule: Internal native session/control flow; never available to the model or secure business form
- Rule: Workspace, user and exact login ownership; active session checks on new work
- Rule: Timestamped HMAC bridge signature over exact method, path and body
- Path: `session`, `upload`
- Body: `CompleteInput` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## attention

### `GET /v1/workspace/{workspace}/attention`

Today's to-do: what needs attention, anything urgent or overdue (vandaag, taken, dringend; leo, kazi, haraka) Answers "what do I need to deal with today?" in one call.

- Operation: `attention_summary`
- Access: user token
- Answers: 200 `Envelope_Attention`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [attention.md](attention.md)

### `GET /v1/workspace/{workspace}/attention/advisor`

Financial advisor: where are we losing money, why, what should we do first? Today’s exposures and latest 30 completed days versus preceding 30.

- Operation: `attention_advisor`
- Access: user token; permission one of `accounting.read`, `invoice.list`, `stock.list`, `purchaseorder.list`
- Rule: Workspace rollout and individual finding permissions checked on every request
- Answers: 200 `Envelope_Option_Advisor`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [financial-advisor.md](financial-advisor.md)

### `PUT /v1/workspace/{workspace}/attention/advisor`

Track a financial finding without changing business records

- Operation: `attention_advisor_update`
- Access: user token; permission one of `accounting.read`, `invoice.list`, `stock.list`, `purchaseorder.list`
- Rule: Workspace rollout and individual finding permissions checked on every request
- Body: `AdvisorUpdate` as application/json
- Answers: 200 `Envelope_String`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [financial-advisor.md](financial-advisor.md)

### `PUT /v1/workspace/{workspace}/attention/marks`

Acknowledge or snooze one noticed item for me (seen it, remind me tomorrow, snooze a week) Marks one attention item for the caller only.

- Operation: `attention_marks_set`
- Access: user token
- Rule: Caller's own marks only (workspace_id and user_id); another member's or workspace's is 404
- Rule: The kind's list permission (stock.list, order.list, invoice.list, cashregister.list, workspace_admin) checked on every write; ref must be a live record of that kind in this workspace
- Body: `MarkBody` as application/json
- Answers: 200 `Envelope_Mark`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [attention.md](attention.md)

### `DELETE /v1/workspace/{workspace}/attention/marks/{mark}`

Undo my acknowledge or snooze of a noticed item

- Operation: `attention_marks_delete`
- Access: user token
- Rule: Caller's own marks only (workspace_id and user_id); another member's or workspace's is 404
- Path: `mark`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [attention.md](attention.md)

### `GET /v1/workspace/{workspace}/attention/priorities`

What Flow noticed: alerts grouped by kind, most urgent first (low stock below minimum, open orders, overdue invoices) Alert groups the caller may see, each with `count`, `open_count`, `acknowledged_count`, `snoozed_count` and up to 5 not-snoozed items, all from one statement per kind.

- Operation: `attention_priorities`
- Access: user token
- Answers: 200 `Envelope_Priorities`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [attention.md](attention.md), [shipping.md](shipping.md)

## auth

### `POST /v1/browser/authorize`

Authorize a staff application with an S256 challenge

- Operation: `auth_browser_authorize`
- Access: user token
- Body: `BrowserAuthorize` as application/json
- Answers: 200 `Envelope_BrowserCode`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/browser/exchange`

Redeem an Office login for Flow or Field

- Operation: `auth_browser_exchange`
- Access: public
- Body: `BrowserExchange` as application/json
- Answers: 200 `Envelope_TokenResponse`, 403 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/create-workspace`

Sign up with a new workspace

- Operation: `auth_create_workspace`
- Access: public
- Body: `CreateWorkspaceRequest` as application/json
- Answers: 201 `Envelope_TokenResponse`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [auth.md](auth.md)

### `POST /v1/email/verification-notification`

Send the verification email again

- Operation: `auth_resend_verification`
- Access: user token
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [auth.md](auth.md), [farm-logins.md](farm-logins.md)

### `POST /v1/login`

Log in Office browser clients send X-Sayla-Browser with a same-origin request.

- Operation: `auth_login`
- Access: public
- Body: `LoginRequest` as application/json
- Answers: 200 `Envelope_TokenResponse`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [auth.md](auth.md), [demo-seed.md](demo-seed.md)

### `POST /v1/logout`

Log out (ends this token)

- Operation: `auth_logout`
- Access: user token
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [auth.md](auth.md), [farm-logins.md](farm-logins.md)

### `GET /v1/verify-email/{token}`

Confirm an email address (link from the email)

- Operation: `auth_verify_email`
- Access: public
- Path: `token`
- Answers: 303, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [auth.md](auth.md)

## bank-reconciliations

### `POST /v1/workspace/{workspace}/accounting/bank-reconciliations`

Match a statement line to posted bank journal lines

- Operation: `bank_reconciliations_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_ReconcilePayload` as application/json
- Answers: 201 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/accounting/bank-reconciliations/{reconciliation}/reverse`

Reverse a match; the statement line and capacity are free again

- Operation: `bank_reconciliations_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `reconciliation`
- Headers: `Idempotency-Key` (required)
- Body: `Action_UnmatchPayload` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

## bank-statements

### `GET /v1/workspace/{workspace}/accounting/bank-statements`

List bank statements, newest first

- Operation: `bank_statements_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/bank-statements/{statement}`

One bank statement

- Operation: `bank_statements_get`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `statement`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/bank-statements/{statement}/lines`

Lines of a bank statement with their live match and residual

- Operation: `bank_statements_lines`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `statement`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/accounting/bank-statements/{statement}/lines/{line}/candidates`

Journal lines a statement line can be matched to, with capacity left

- Operation: `bank_statements_line_candidates`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `statement`, `line`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [accounting.md](accounting.md)

## contacts

### `POST /v1/workspace/{workspace}/relations/{relation}/contacts`

Add a contact to a relation

- Operation: `contacts_create`
- Access: user token; permission `contact.create`
- Path: `relation`
- Body: `ContactInput` as application/json
- Answers: 201 `Envelope_ContactCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md)

### `POST /v1/workspace/{workspace}/relations/{relation}/contacts/{contact}`

Update a contact

- Operation: `contacts_update`
- Access: user token; permission `contact.update`
- Path: `relation`, `contact`
- Body: `UpdateContactRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md)

### `DELETE /v1/workspace/{workspace}/relations/{relation}/contacts/{contact}`

Delete a contact

- Operation: `contacts_delete`
- Access: user token; permission `contact.delete`
- Path: `relation`, `contact`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md)

## currencies

### `GET /v1/workspace/{workspace}/currencies`

List currencies

- Operation: `currencies_list`
- Access: user token
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_CurrencyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/currencies`

Create a currency

- Operation: `currencies_create`
- Access: user token; permission `currency.create`
- Body: `CreateCurrencyRequest` as application/json
- Answers: 201 `Envelope_CurrencyCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/currencies/{currency}`

Get a currency

- Operation: `currencies_get`
- Access: user token
- Path: `currency`
- Answers: 200 `Envelope_CurrencyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/currencies/{currency}`

Update a currency (send only changed fields)

- Operation: `currencies_update`
- Access: user token; permission `currency.update`
- Path: `currency`
- Body: `UpdateCurrencyRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/currencies/{currency}`

Delete a currency

- Operation: `currencies_delete`
- Access: user token; permission `currency.delete`
- Path: `currency`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## currency-rates

### `GET /v1/workspace/{workspace}/currency-rates`

List the workspace's exchange rates (history, newest first)

- Operation: `currency_rates_list`
- Access: user token
- Query: `from_currency_id`, `to_currency_id`, `page`, `page_size`
- Answers: 200 `Paginated_RateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/currency-rates`

Set an exchange rate for a currency pair from a day on (never edits old rates)

- Operation: `currency_rates_create`
- Access: user token; permission `currency.update`
- Body: `CreateRateRequest` as application/json
- Answers: 201 `Envelope_RateCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/currency-rates/convert`

Convert an amount to another currency at the workspace's own exchange rate Read only.

- Operation: `currency_rates_convert`
- Access: user token
- Query: `from_currency_id` (required), `to_currency_id` (required), `amount_minor` (required), `on`
- Answers: 200 `Envelope_Conversion`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## custom-statuses

### `GET /v1/workspace/{workspace}/custom-status`

List custom statuses

- Operation: `custom_statuses_list`
- Access: user token; permission `customstatus.list`
- Query: `q`, `domain`, `limit`, `page`
- Answers: 200 `Paginated_CustomStatusResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deal-pipelines.md](deal-pipelines.md), [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/custom-status`

Create a custom status

- Operation: `custom_statuses_create`
- Access: user token; permission `customstatus.create`
- Body: `CreateCustomStatusRequest` as application/json
- Answers: 201 `Envelope_CustomStatusCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deal-pipelines.md](deal-pipelines.md), [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/custom-status/{custom_status}`

Get a custom status

- Operation: `custom_statuses_get`
- Access: user token; permission `customstatus.get`
- Path: `custom_status`
- Answers: 200 `Envelope_CustomStatusResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/custom-status/{custom_status}`

Update a custom status

- Operation: `custom_statuses_update`
- Access: user token; permission `customstatus.update`
- Path: `custom_status`
- Body: `UpdateCustomStatusRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/custom-status/{custom_status}`

Delete a custom status

- Operation: `custom_statuses_delete`
- Access: user token; permission `customstatus.delete`
- Path: `custom_status`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## custom-types

### `GET /v1/workspace/{workspace}/custom-types`

List custom types

- Operation: `custom_types_list`
- Access: user token; permission `customtype.list`
- Query: `q`, `domain`, `default_for_work_order`, `is_leave_hours_type`, `is_supplier`, `page`, `page_size`
- Answers: 200 `Paginated_CustomTypeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/custom-types`

Create a custom type

- Operation: `custom_types_create`
- Access: user token; permission `customtype.create`
- Body: `CreateCustomTypeRequest` as application/json
- Answers: 201 `Envelope_CustomTypeCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/custom-types/{custom_type}`

Get a custom type

- Operation: `custom_types_get`
- Access: user token; permission `customtype.view`
- Path: `custom_type`
- Answers: 200 `Envelope_CustomTypeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/custom-types/{custom_type}`

Update a custom type

- Operation: `custom_types_update`
- Access: user token; permission `customtype.update`
- Path: `custom_type`
- Body: `UpdateCustomTypeRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/custom-types/{custom_type}`

Delete a custom type

- Operation: `custom_types_delete`
- Access: user token; permission `customtype.delete`
- Path: `custom_type`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## customer-deposits

### `POST /v1/workspace/{workspace}/customer-deposits`

Receive a customer deposit

- Operation: `customer_deposits_receive`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_DepositPayload` as application/json
- Answers: 201 `Envelope_DepositResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/customer-deposits/review`

Preview receiving a customer deposit

- Operation: `customer_deposits_receive_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `DepositReviewBody` as application/json
- Answers: 200 `Envelope_DepositReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/customer-deposits/{deposit}/apply`

Apply a deposit to a recognised sale

- Operation: `customer_deposits_apply`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `deposit`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ApplyPayload` as application/json
- Answers: 200 `Envelope_DepositResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/customer-deposits/{deposit}/apply/review`

Preview applying a deposit

- Operation: `customer_deposits_apply_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `deposit`
- Body: `ApplyReviewBody` as application/json
- Answers: 200 `Envelope_DepositReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

## deal-pipelines

### `GET /v1/workspace/{workspace}/deal-pipelines`

List pipelines with their columns

- Operation: `deal_pipelines_list`
- Access: user token; permission `dealpipeline.list`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PipelineResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deal-pipelines.md](deal-pipelines.md)

### `POST /v1/workspace/{workspace}/deal-pipelines`

Create a pipeline

- Operation: `deal_pipelines_create`
- Access: user token; permission `dealpipeline.create`
- Body: `CreatePipelineRequest` as application/json
- Answers: 201 `Envelope_PipelineCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deal-pipelines.md](deal-pipelines.md)

### `GET /v1/workspace/{workspace}/deal-pipelines/{pipeline}`

Get a pipeline

- Operation: `deal_pipelines_get`
- Access: user token; permission `dealpipeline.get`
- Path: `pipeline`
- Answers: 200 `Envelope_PipelineResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/deal-pipelines/{pipeline}`

Update a pipeline (send only changed fields)

- Operation: `deal_pipelines_update`
- Access: user token; permission `dealpipeline.update`
- Path: `pipeline`
- Body: `UpdatePipelineRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/deal-pipelines/{pipeline}/status`

Add a column to a pipeline

- Operation: `deal_pipelines_create_status`
- Access: user token; permission `dealpipelinestatus.create`
- Path: `pipeline`
- Body: `CreateStatusRequest` as application/json
- Answers: 201 `Envelope_StatusCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/deal-pipelines/{pipeline}/status/{status}`

Update or move a column (send only changed fields)

- Operation: `deal_pipelines_update_status`
- Access: user token; permission `dealpipelinestatus.update`
- Path: `pipeline`, `status`
- Body: `UpdateStatusRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/deal-pipelines/{pipeline}/status/{status}`

Delete a column; its deals move to another column

- Operation: `deal_pipelines_delete_status`
- Access: user token; permission `dealpipelinestatus.delete`
- Path: `pipeline`, `status`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## deals

### `GET /v1/workspace/{workspace}/deal-pipelines/{pipeline}/status/{status}/deals`

One board column of deals (pages of 999)

- Operation: `deals_column`
- Access: user token; permission `deal.list`
- Path: `pipeline`, `status`
- Query: `page`
- Answers: 200 `Paginated_DealResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `GET /v1/workspace/{workspace}/deals`

List deals, newest first

- Operation: `deals_list`
- Access: user token; permission `deal.list`
- Query: `q`, `relation_id`, `pipeline_id`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_DealResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `POST /v1/workspace/{workspace}/deals`

Create a deal at the end of a column

- Operation: `deals_create`
- Access: user token; permission `deal.create`
- Body: `CreateDealRequest` as application/json
- Answers: 201 `Envelope_DealCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `GET /v1/workspace/{workspace}/deals/{deal}`

Get a deal with its pipeline and column

- Operation: `deals_get`
- Access: user token; permission `deal.get`
- Path: `deal`
- Answers: 200 `Envelope_DealResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `POST /v1/workspace/{workspace}/deals/{deal}`

Update a deal (send only changed fields); a new column appends it there

- Operation: `deals_update`
- Access: user token; permission `deal.update`
- Path: `deal`
- Body: `UpdateDealRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `DELETE /v1/workspace/{workspace}/deals/{deal}`

Delete a deal

- Operation: `deals_delete`
- Access: user token; permission `deal.delete`
- Path: `deal`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `POST /v1/workspace/{workspace}/deals/{deal}/add-relation`

Attach a relation to a deal that has none

- Operation: `deals_add_relation`
- Access: user token; permission `deal.update`
- Path: `deal`
- Body: `AddRelationRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

### `POST /v1/workspace/{workspace}/deals/{deal}/update-status`

Move a deal on the board (kanban drag)

- Operation: `deals_move`
- Access: user token; permission `deal.update`
- Path: `deal`
- Body: `MoveDealRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [deals.md](deals.md)

## discount-groups

### `GET /v1/workspace/{workspace}/products/discount-groups`

List discount groups

- Operation: `discount_groups_list`
- Access: user token; permission `discountgroup.list`
- Query: `q`, `page`, `page_size`, `limit`, `active`, `internal`
- Answers: 200 `DiscountGroupList`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discount-groups`

Create a discount group

- Operation: `discount_groups_create`
- Access: user token; permission `discountgroup.create`
- Body: `CreateDiscountGroupRequest` as application/json
- Answers: 201 `Envelope_GroupCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/discount-groups/{group}`

Get a discount group

- Operation: `discount_groups_get`
- Access: user token; permission `discountgroup.view`
- Path: `group`
- Answers: 200 `Envelope_GroupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discount-groups/{group}`

Update a discount group (send only changed fields)

- Operation: `discount_groups_update`
- Access: user token; permission `discountgroup.update`
- Path: `group`
- Body: `UpdateDiscountGroupRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/products/discount-groups/{group}`

Delete a discount group

- Operation: `discount_groups_delete`
- Access: user token; permission `discountgroup.delete`
- Path: `group`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discount-groups/{group}/attach-to-relations`

Link relations to a discount group

- Operation: `discount_groups_attach`
- Access: user token; permission `discountgroup.attach`
- Path: `group`
- Body: `DiscountGroupRelationsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discount-groups/{group}/detach-from-relations`

Unlink relations from a discount group

- Operation: `discount_groups_detach`
- Access: user token; permission `discountgroup.detach`
- Path: `group`
- Body: `DiscountGroupRelationsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/discount-groups/{group}/relations`

List relations linked to a discount group

- Operation: `discount_groups_relations`
- Access: user token; permission `discountgroup.view`
- Path: `group`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## discounts

### `GET /v1/workspace/{workspace}/products/discounts`

List discounts

- Operation: `discounts_list`
- Access: user token; permission `discount.list`
- Query: `discount_group_id`, `page`, `page_size`
- Answers: 200 `Paginated_DiscountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discounts`

Create a discount

- Operation: `discounts_create`
- Access: user token; permission `discount.create`
- Body: `DiscountRequest` as application/json
- Answers: 201 `Envelope_DiscountCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/discounts/{discount}`

Get a discount

- Operation: `discounts_get`
- Access: user token; permission `discount.view`
- Path: `discount`
- Answers: 200 `Envelope_DiscountResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/discounts/{discount}`

Update a discount (send only changed fields)

- Operation: `discounts_update`
- Access: user token; permission `discount.update`
- Path: `discount`
- Body: `DiscountRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/products/discounts/{discount}`

Delete a discount

- Operation: `discounts_delete`
- Access: user token; permission `discount.delete`
- Path: `discount`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## email-profiles

### `GET /v1/workspace/{workspace}/email-profiles`

List email profiles

- Operation: `email_profiles_list`
- Access: user token; permission `emailprofile.list`
- Query: `page`, `page_size`, `relation_type`, `language`, `relation_custom_type_id`
- Answers: 200 `Paginated_ProfileSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [email-profiles.md](email-profiles.md)

### `POST /v1/workspace/{workspace}/email-profiles`

Create an email profile

- Operation: `email_profiles_create`
- Access: user token; permission `emailprofile.create`
- Body: `ProfileRequest` as application/json
- Answers: 201 `Envelope_ProfileCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [email-profiles.md](email-profiles.md)

### `GET /v1/workspace/{workspace}/email-profiles/{profile}`

Get an email profile (password masked)

- Operation: `email_profiles_get`
- Access: user token; permission `emailprofile.get`
- Path: `profile`
- Answers: 200 `Envelope_ProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/email-profiles/{profile}`

Update an email profile

- Operation: `email_profiles_update`
- Access: user token; permission `emailprofile.update`
- Path: `profile`
- Body: `ProfileRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/email-profiles/{profile}`

Delete an email profile

- Operation: `email_profiles_delete`
- Access: user token; permission `emailprofile.delete`
- Path: `profile`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## email-templates

### `GET /v1/workspace/{workspace}/email-templates`

List email templates

- Operation: `email_templates_list`
- Access: user token; permission `emailtemplate.list`
- Query: `page`, `page_size`, `template_domain`, `q`, `relation_type`, `language`, `relation_custom_type_id`
- Answers: 200 `Paginated_EmailTemplateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [email-templates.md](email-templates.md)

### `POST /v1/workspace/{workspace}/email-templates`

Create an email template

- Operation: `email_templates_create`
- Access: user token; permission `emailtemplate.create`
- Body: `CreateEmailTemplateRequest` as application/json
- Answers: 201 `Envelope_EmailTemplateCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [email-templates.md](email-templates.md)

### `GET /v1/workspace/{workspace}/email-templates/variables/{domain}`

Template variables of a domain

- Operation: `email_templates_variables`
- Access: user token
- Path: `domain`
- Answers: 200 `Envelope_TemplateVariables`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/email-templates/{template}`

Get an email template

- Operation: `email_templates_get`
- Access: user token; permission `emailtemplate.get`
- Path: `template`
- Answers: 200 `Envelope_EmailTemplateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/email-templates/{template}`

Update an email template

- Operation: `email_templates_update`
- Access: user token; permission `emailtemplate.update`
- Path: `template`
- Body: `UpdateEmailTemplateRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/email-templates/{template}`

Delete an email template

- Operation: `email_templates_delete`
- Access: user token; permission `emailtemplate.delete`
- Path: `template`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-bug-reports

### `GET /v1/workspace/{workspace}/farm/bug-reports`

List bug reports Farm admin only; not even the reporter reads a report back.

- Operation: `farm_bug_reports_list`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Query: `page`, `page_size`, `active`
- Answers: 200 `Paginated_BugReportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-bug-reports.md](farm-bug-reports.md)

### `POST /v1/workspace/{workspace}/farm/bug-reports`

File a bug report Anyone with a farm role, always under their own name.

- Operation: `farm_bug_reports_create`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Body: `BugReportForm` as multipart/form-data
- Answers: 200 `Envelope_BugReportFiled`, 201 `Envelope_BugReportFiled`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-bug-reports.md](farm-bug-reports.md)

### `GET /v1/workspace/{workspace}/farm/bug-reports/{report}`

Get a bug report Farm admin only, with 10-minute image links.

- Operation: `farm_bug_reports_get`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `report`
- Answers: 200 `Envelope_BugReportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-bug-reports.md](farm-bug-reports.md)

## farm-crops

### `GET /v1/workspace/{workspace}/farm/crops`

List crops

- Operation: `farm_crops_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CropResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `POST /v1/workspace/{workspace}/farm/crops`

Add a crop ops or admin.

- Operation: `farm_crops_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `CreateCropRequest` as application/json
- Answers: 201 `Envelope_CropResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `PATCH /v1/workspace/{workspace}/farm/crops/{crop}`

Change a crop

- Operation: `farm_crops_update`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `crop`
- Body: `UpdateCropRequest` as application/json
- Answers: 200 `Envelope_CropResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-documents

### `GET /v1/workspace/{workspace}/farm/plots/{plot}/documents`

List a plot's title documents Field staff of the plot's village.

- Operation: `farm_documents_list`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `plot`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PlotDocumentResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-documents.md](farm-documents.md)

### `POST /v1/workspace/{workspace}/farm/plots/{plot}/documents`

File a plot title document Field staff of the plot's village.

- Operation: `farm_documents_create`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `plot`
- Body: `PlotDocumentForm` as multipart/form-data
- Answers: 200 `Envelope_PlotDocumentResource`, 201 `Envelope_PlotDocumentResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-documents.md](farm-documents.md)

### `GET /v1/workspace/{workspace}/farm/plots/{plot}/documents/{document}`

Get a title document and a download link

- Operation: `farm_documents_get`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `plot`, `document`
- Answers: 200 `Envelope_PlotDocumentDownload`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-documents.md](farm-documents.md)

## farm-equipment

### `GET /v1/workspace/{workspace}/farm/equipment`

List equipment

- Operation: `farm_equipment_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `active`
- Answers: 200 `Paginated_EquipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `POST /v1/workspace/{workspace}/farm/equipment`

Add a machine ops or admin.

- Operation: `farm_equipment_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `EquipmentRequest` as application/json
- Answers: 200 `Envelope_EquipmentResource`, 201 `Envelope_EquipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `GET /v1/workspace/{workspace}/farm/equipment-categories`

List equipment categories

- Operation: `farm_equipment_categories_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `active`
- Answers: 200 `Paginated_EquipmentCategoryResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `POST /v1/workspace/{workspace}/farm/equipment-categories`

Add an equipment category ops or admin.

- Operation: `farm_equipment_categories_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `EquipmentCategoryRequest` as application/json
- Answers: 200 `Envelope_EquipmentCategoryResource`, 201 `Envelope_EquipmentCategoryResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `GET /v1/workspace/{workspace}/farm/equipment/{equipment}`

Get a machine

- Operation: `farm_equipment_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `equipment`
- Answers: 200 `Envelope_EquipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `PATCH /v1/workspace/{workspace}/farm/equipment/{equipment}`

Edit, retire or restore a equipment listing Ops or admin.

- Operation: `farm_equipment_update`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `equipment`
- Body: `EquipmentUpdate` as application/json
- Answers: 200 `Envelope_EquipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `GET /v1/workspace/{workspace}/farm/equipment/{equipment}/history`

List changes to a equipment listing Ops or admin.

- Operation: `farm_equipment_history`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `equipment`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CatalogueHistoryEntry`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-loans

### `GET /v1/workspace/{workspace}/farm/loan-products`

List loan listings Every farm member.

- Operation: `farm_loans_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `active`
- Answers: 200 `Paginated_LoanProductResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `POST /v1/workspace/{workspace}/farm/loan-products`

Add a loan listing ops or admin.

- Operation: `farm_loans_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `LoanProductRequest` as application/json
- Answers: 200 `Envelope_LoanProductResource`, 201 `Envelope_LoanProductResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-catalogue.md](farm-catalogue.md)

### `PATCH /v1/workspace/{workspace}/farm/loan-products/{loan}`

Edit, retire or restore a loan listing Ops or admin.

- Operation: `farm_loans_update`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `loan`
- Body: `LoanProductUpdate` as application/json
- Answers: 200 `Envelope_LoanProductResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/loan-products/{loan}/history`

List changes to a loan listing Ops or admin.

- Operation: `farm_loans_history`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `loan`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CatalogueHistoryEntry`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-logins

### `POST /v1/farm/login`

Farmer sign-in by phone Unknown phone and wrong password get the same 401.

- Operation: `farm_logins_login`
- Access: public
- Body: `FarmLoginRequest` as application/json
- Answers: 200 `Envelope_FarmSession`, 401 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md), [demo-seed.md](demo-seed.md)

### `POST /v1/farm/login/google`

Sign in pre-linked Field staff with Google

- Operation: `farm_logins_google_login`
- Access: public
- Body: `GoogleLoginRequest` as application/json
- Answers: 200 `Envelope_FarmSession`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `POST /v1/farm/login/google/challenge`

Start Google sign-in for Field staff

- Operation: `farm_logins_google_challenge`
- Access: public
- Answers: 200 `Envelope_GoogleChallenge`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `POST /v1/farm/login/otp`

Request a farmer sign-in code by SMS

- Operation: `farm_logins_request_otp`
- Access: public
- Body: `OtpRequest` as application/json
- Answers: 204, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `POST /v1/farm/login/otp/verify`

Exchange a one-time farmer sign-in code

- Operation: `farm_logins_verify_otp`
- Access: public
- Body: `OtpVerify` as application/json
- Answers: 200 `Envelope_FarmSession`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `GET /v1/farm/me`

The signed-in account and its farm roles For phone (farmer) and email (staff) accounts alike: name, contact, language, whether a temporary password must be replaced, and every live farm role with its workspace, village and person.

- Operation: `farm_logins_me`
- Access: user token
- Answers: 200 `Envelope_FarmMe`, 400 `MessageBody`, 401 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md), [assistant.md](assistant.md)

### `PATCH /v1/farm/me`

Save my language

- Operation: `farm_logins_update_me`
- Access: user token
- Body: `MePatch` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md), [assistant.md](assistant.md)

### `POST /v1/farm/password`

Choose your own password Phone accounts may change their password.

- Operation: `farm_logins_change_password`
- Access: user token
- Body: `ChangePasswordRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `POST /v1/workspace/{workspace}/farm/persons/{person}/login`

Issue or reset a farmer login Field staff of the person's village.

- Operation: `farm_logins_issue`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: Single-use activation PIN expires after ten minutes
- Path: `person`
- Answers: 201 `Envelope_IssuedLogin`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

### `GET /v1/workspace/{workspace}/farm/persons/{person}/login-history`

A person's login history Field staff of the person's village.

- Operation: `farm_logins_history`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `person`
- Answers: 200 `Envelope_Vec_LoginIssue`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-logins.md](farm-logins.md)

## farm-market

### `GET /v1/workspace/{workspace}/farm/buyer-demands`

List buyer demand ops or admin.

- Operation: `farm_market_demands_list`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Query: `page`, `page_size`, `status`
- Answers: 200 `Paginated_BuyerDemandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/buyer-demands`

Record a buyer demand

- Operation: `farm_market_demands_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `BuyerDemandRequest` as application/json
- Answers: 200 `Envelope_BuyerDemandResource`, 201 `Envelope_BuyerDemandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/buyer-demands/{demand}`

Get a buyer demand

- Operation: `farm_market_demands_get`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `demand`
- Answers: 200 `Envelope_BuyerDemandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/farm/buyer-demands/{demand}`

Edit, fill or cancel open demand

- Operation: `farm_market_demands_change`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace
- Path: `demand`
- Body: `DemandChange` as application/json
- Answers: 200 `Envelope_BuyerDemandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/buyer-demands/{demand}/matches`

Villages that could cover a demand ops or admin.

- Operation: `farm_market_demand_matches`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `demand`
- Answers: 200 `Envelope_Vec_DemandMatchResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/buyer-demands/{demand}/opportunities`

Propose a village ops or admin (`only project ops or admin may write opportunities`, 403).

- Operation: `farm_market_opportunities_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `demand`
- Body: `OpportunityRequest` as application/json
- Answers: 200 `Envelope_OpportunityResource`, 201 `Envelope_OpportunityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/buyer-demands/{demand}/photos`

Read the demand's private photos

- Operation: `farm_market_demand_photos`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `demand`
- Answers: 200 `Envelope_DemandPhotos`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-market.md](farm-market.md)

### `POST /v1/workspace/{workspace}/farm/buyer-demands/{demand}/photos`

Add a captioned JPEG to an open demand

- Operation: `farm_market_demand_add_photo`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `demand`
- Body: `AddDemandPhoto` as application/json
- Answers: 200 `Envelope_DemandPhoto`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-market.md](farm-market.md)

### `GET /v1/workspace/{workspace}/farm/buyers`

List buyers ops or admin: the order book is not a farmer or officer surface.

- Operation: `farm_market_buyers_list`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Query: `page`, `page_size`, `active`
- Answers: 200 `Paginated_BuyerResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-market.md](farm-market.md)

### `POST /v1/workspace/{workspace}/farm/buyers`

Add a buyer

- Operation: `farm_market_buyers_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `BuyerRequest` as application/json
- Answers: 200 `Envelope_BuyerResource`, 201 `Envelope_BuyerResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-market.md](farm-market.md)

### `PATCH /v1/workspace/{workspace}/farm/buyers/{buyer}`

Change a buyer ops or admin: rename, change channel, edit or clear contact note, retire (`is_active: false`) or bring back.

- Operation: `farm_market_buyers_update`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `buyer`
- Body: `UpdateBuyerRequest` as application/json
- Answers: 200 `Envelope_BuyerResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/demand-limit`

Demand quantity requiring confirmation

- Operation: `farm_market_demands_limit`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace
- Answers: 200 `Envelope_DemandLimit`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/demand-limit`

Set the demand quantity requiring confirmation

- Operation: `farm_market_demands_set_limit`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm administrator required
- Body: `DemandLimit` as application/json
- Answers: 200 `Envelope_DemandLimit`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/harvest-available`

Harvest available to promise Current expected figures with committed and available kg.

- Operation: `farm_market_harvest_available`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `village_id`, `crop_id`
- Answers: 200 `Paginated_HarvestAvailableResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/opportunities`

List opportunities Staff: the opportunities of their villages (ops and admin: all), newest first.

- Operation: `farm_market_opportunities_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `village_id`, `buyer_demand_id`, `status`
- Answers: 200 `Paginated_OpportunityResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/opportunities/{opportunity}`

Get an opportunity

- Operation: `farm_market_opportunities_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `opportunity`
- Answers: 200 `Envelope_OpportunityResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/opportunities/{opportunity}/status`

Move an opportunity ops or admin.

- Operation: `farm_market_opportunities_status`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `opportunity`
- Body: `OpportunityStatusRequest` as application/json
- Answers: 200 `Envelope_OpportunityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/opportunities/{opportunity}/supply`

Attach supply to an opportunity ops or admin (`only project ops or admin may attach supply`, 403).

- Operation: `farm_market_supply_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `opportunity`
- Body: `SupplyLineRequest` as application/json
- Answers: 200 `Envelope_OpportunityResource`, 201 `Envelope_OpportunityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/demand-matches`

Open demand a village could cover

- Operation: `farm_market_village_matches`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `village`
- Answers: 200 `Envelope_Vec_DemandMatchResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/supply`

Village supply by crop and month

- Operation: `farm_market_village_supply`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `village`
- Answers: 200 `Envelope_Vec_VillageSupplyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-memberships

### `GET /v1/workspace/{workspace}/farm/memberships`

List farm roles ops, admin and workspace admins see every role in the workspace; others their own.

- Operation: `farm_memberships_list`
- Access: user token
- Rule: may_touch: workspace admin OR farm admin/ops hierarchy; no self-escalation
- Query: `page`, `page_size`
- Answers: 200 `Paginated_MembershipResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `POST /v1/workspace/{workspace}/farm/memberships`

Grant a farm staff role Farm admin grants any staff role, ops grants field officers; nobody grants themselves, except a workspace admin.

- Operation: `farm_memberships_create`
- Access: user token; permission one of `workspace_admin`, `farm:ops`, `farm:admin`
- Rule: Workspace admin may grant/revoke own rows; otherwise farm admin or ops granting farmer/field_officer, other users only
- Body: `GrantRequest` as application/json
- Answers: 200 `Envelope_MembershipResource`, 201 `Envelope_MembershipResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `GET /v1/workspace/{workspace}/farm/memberships/candidates`

List people who can take a staff role Active members of this workspace, by name.

- Operation: `farm_memberships_candidates`
- Access: user token
- Rule: may_touch: workspace admin OR farm admin/ops hierarchy; no self-escalation
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CandidateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `DELETE /v1/workspace/{workspace}/farm/memberships/{membership}`

Revoke a farm role

- Operation: `farm_memberships_revoke`
- Access: user token; permission one of `workspace_admin`, `farm:ops`, `farm:admin`
- Rule: Workspace admin may grant/revoke own rows; otherwise farm admin or ops granting farmer/field_officer, other users only
- Path: `membership`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

## farm-passbook

### `GET /v1/workspace/{workspace}/farm/passbook/balances`

What we owe farmers Staff.

- Operation: `farm_passbook_balances`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `page`, `page_size`
- Answers: 200 `BalancesPage`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

### `GET /v1/workspace/{workspace}/farm/passbook/mine`

My passbook The caller's own passbook lines, newest first, each with the balance in its currency after it.

- Operation: `farm_passbook_mine`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `from`, `to`
- Answers: 200 `PassbookPage`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

### `GET /v1/workspace/{workspace}/farm/persons/{person}/passbook`

A person's passbook Staff of the person's village, or the person.

- Operation: `farm_passbook_person`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Query: `page`, `page_size`, `from`, `to`
- Answers: 200 `PassbookPage`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

### `GET /v1/workspace/{workspace}/farm/persons/{person}/passport-consent`

Read passport consent The person or staff of their village.

- Operation: `farm_passbook_consent`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Answers: 200 `Envelope_ConsentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

### `POST /v1/workspace/{workspace}/farm/persons/{person}/passport-consent`

Record passport consent The person or staff of their village.

- Operation: `farm_passbook_give_consent`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Answers: 200 `Envelope_ConsentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

### `DELETE /v1/workspace/{workspace}/farm/persons/{person}/passport-consent`

Withdraw passport consent

- Operation: `farm_passbook_withdraw_consent`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Answers: 200 `Envelope_ConsentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-passbook.md](farm-passbook.md)

## farm-payouts

### `POST /v1/workspace/{workspace}/farm/cash/movements`

Record cash handed out, back, or counted ops or admin record `float_out` and `float_back`; an officer records their own `count` (ops and admin any).

- Operation: `farm_payouts_cash_movement`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: Non-manager may only count own cash in staffed village
- Body: `CashMovementRequest` as application/json
- Answers: 201 `Envelope_CashMovementResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

### `GET /v1/workspace/{workspace}/farm/cash/reconciliation`

Daily cash reconciliation Per officer and currency for one Tanzania day: opening, floats, payouts, voids, returns, expected, counted and variance.

- Operation: `farm_payouts_reconciliation`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Query: `day` (required), `village_id`
- Answers: 200 `Envelope_Vec_CashDayResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

### `GET /v1/workspace/{workspace}/farm/payouts`

List payouts Newest first.

- Operation: `farm_payouts_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `person_id`, `page`, `page_size`
- Answers: 200 `Paginated_PayoutResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

### `POST /v1/workspace/{workspace}/farm/payouts`

Pay a farmer Staff of the farmer's village.

- Operation: `farm_payouts_create`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Explicit physical name/ID confirmation required; never infer name_confirmed
- Rule: Staff role and applicable village scope required
- Rule: Four-eyes household conflicts; officer payout limit; locked passbook balance
- Body: `CreatePayoutRequest` as application/json
- Answers: 200 `Envelope_PayoutResource`, 201 `Envelope_PayoutResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

### `GET /v1/workspace/{workspace}/farm/payouts/{payout}`

Get a payout Staff of the farmer's village, or the farmer paid.

- Operation: `farm_payouts_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `payout`
- Answers: 200 `Envelope_PayoutResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

### `POST /v1/workspace/{workspace}/farm/payouts/{payout}/void`

Void a payout ops or admin, with a reason.

- Operation: `farm_payouts_void`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `payout`
- Body: `VoidPayoutRequest` as application/json
- Answers: 200 `Envelope_PayoutResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-payouts.md](farm-payouts.md)

## farm-pue

### `GET /v1/workspace/{workspace}/farm/pue-requests`

List PUE requests A farmer's own requests and every request of the caller's staff villages, newest first.

- Operation: `farm_pue_requests_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `village_id`, `status`
- Answers: 200 `Paginated_PueRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `POST /v1/workspace/{workspace}/farm/pue-requests`

Request a machine Refused with `a request may only be created as draft or submitted`, `this equipment is not offered for rent` or `this equipment is not offered for sale`.

- Operation: `farm_pue_requests_create`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Body: `PueRequestCreate` as application/json
- Answers: 200 `Envelope_PueRequestResource`, 201 `Envelope_PueRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `POST /v1/workspace/{workspace}/farm/pue-requests/estimate`

Preview an energy estimate What a request with these inputs would store as its estimate, from the same SQL functions; `data` is null when the machine has no rated power.

- Operation: `farm_pue_requests_estimate`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Body: `PueEstimateRequest` as application/json
- Answers: 200 `Envelope_Option_EnergyEstimatePreview`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `GET /v1/workspace/{workspace}/farm/pue-requests/{request}`

Get a PUE request

- Operation: `farm_pue_requests_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `request`
- Answers: 200 `Envelope_PueRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `POST /v1/workspace/{workspace}/farm/pue-requests/{request}/transitions`

Move a PUE request draft → submitted\|withdrawn, submitted → under_review\|withdrawn, under_review → approved\|rejected; anything else is `illegal transition {from} -> {to}`.

- Operation: `farm_pue_requests_transition`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Applicant or staff of village; review actions require ops/admin
- Path: `request`
- Body: `PueTransitionRequest` as application/json
- Answers: 200 `Envelope_PueRequestResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/energy`

Village energy Staff of the village.

- Operation: `farm_pue_village_energy`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `village`
- Answers: 200 `Envelope_VillageEnergyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/pue-pipeline`

Village PUE pipeline Staff of the village.

- Operation: `farm_pue_village_pipeline`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `village`
- Answers: 200 `Envelope_Vec_PuePipelineResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-pue.md](farm-pue.md)

## farm-records

### `GET /v1/workspace/{workspace}/farm/crop-cycles`

List crop cycles Staff see their villages; a farmer sees what belongs to them and their household.

- Operation: `farm_records_crop_cycles_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `farm_id`, `plot_id`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_CropCycleResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/crop-cycles/{cycle}`

Get a crop cycle

- Operation: `farm_records_crop_cycles_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `cycle`
- Answers: 200 `Envelope_CropCycleResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/crop-cycles/{cycle}`

Correct a crop cycle Field staff of the record's village.

- Operation: `farm_records_crop_cycles_correct`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `cycle`
- Body: `CycleCorrection` as application/json
- Answers: 200 `Envelope_CropCycleResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/crop-cycles/{cycle}/harvest-reports`

List a cycle's harvest figures Newest first, old figures included unless `current=true`.

- Operation: `farm_records_harvest_reports_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `cycle`
- Query: `current`, `page`, `page_size`
- Answers: 200 `Paginated_HarvestReportResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `POST /v1/workspace/{workspace}/farm/crop-cycles/{cycle}/harvest-reports`

Record a new harvest figure Field staff of the cycle's village.

- Operation: `farm_records_harvest_reports_revise`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `cycle`
- Body: `HarvestRevision` as application/json
- Answers: 200 `Envelope_HarvestReportResource`, 201 `Envelope_HarvestReportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `POST /v1/workspace/{workspace}/farm/crop-cycles/{cycle}/verification`

Verify a crop cycle Field staff of the record's village.

- Operation: `farm_records_crop_cycles_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `cycle`
- Answers: 200 `Envelope_CropCycleResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/farms`

List farms Staff see their villages; a farmer sees what belongs to them and their household.

- Operation: `farm_records_farms_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `farm_id`, `plot_id`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_FarmResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/farms/{farm}`

Get a farm

- Operation: `farm_records_farms_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `farm`
- Answers: 200 `Envelope_FarmResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/farms/{farm}`

Correct a farm Field staff of the record's village.

- Operation: `farm_records_farms_correct`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `farm`
- Body: `FarmCorrection` as application/json
- Answers: 200 `Envelope_FarmResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/farms/{farm}/verification`

Verify a farm Field staff of the record's village.

- Operation: `farm_records_farms_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `farm`
- Answers: 200 `Envelope_FarmResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/harvest-reports`

List harvest figures across cycles The verify queue.

- Operation: `farm_records_harvest_reports_all`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `current`, `page`, `page_size`
- Answers: 200 `Paginated_HarvestReportResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `POST /v1/workspace/{workspace}/farm/harvest-reports/{report}/verification`

Verify a harvest figure

- Operation: `farm_records_harvest_reports_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `report`
- Answers: 200 `Envelope_HarvestReportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/households`

List households Staff see their villages; a farmer sees what belongs to them and their household.

- Operation: `farm_records_households_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `farm_id`, `plot_id`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_HouseholdResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/households/{household}`

Get a household

- Operation: `farm_records_households_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `household`
- Answers: 200 `Envelope_HouseholdResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/households/{household}`

Correct a household Field staff of the record's village.

- Operation: `farm_records_households_correct`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `household`
- Body: `HouseholdCorrection` as application/json
- Answers: 200 `Envelope_HouseholdResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/households/{household}/verification`

Verify a household Field staff of the record's village.

- Operation: `farm_records_households_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `household`
- Answers: 200 `Envelope_HouseholdResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/persons`

List persons Staff see their villages; a farmer sees what belongs to them and their household.

- Operation: `farm_records_persons_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `farm_id`, `plot_id`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_PersonResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/persons/{person}`

Get a person

- Operation: `farm_records_persons_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Answers: 200 `Envelope_PersonResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/persons/{person}`

Correct a person Field staff of the record's village.

- Operation: `farm_records_persons_correct`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `person`
- Body: `PersonCorrection` as application/json
- Answers: 200 `Envelope_PersonResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/persons/{person}/holdings`

Everything a person holds, in one read The person's households (members named) and the farms they manage or their household owns, with plots, crop cycles (with crop) and every harvest figure.

- Operation: `farm_records_persons_holdings`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `person`
- Answers: 200 `Envelope_Holdings`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

### `POST /v1/workspace/{workspace}/farm/persons/{person}/verification`

Verify a person Field staff of the record's village.

- Operation: `farm_records_persons_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `person`
- Answers: 200 `Envelope_PersonResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/phone-check`

Check a contact in the caller's staff villages

- Operation: `farm_records_phone_check`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff village scope required
- Body: `ContactCheck` as application/json
- Answers: 200 `Envelope_ContactHint`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/phone-reviews`

Review additional households and audit historical shared numbers

- Operation: `farm_records_phone_reviews`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PhoneReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/phone-reviews/{review}`

Approve or reject an additional household

- Operation: `farm_records_phone_decide`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace excluding the registering officer and members of the household
- Path: `review`
- Body: `PhoneDecision` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/plots`

List plots Staff see their villages; a farmer sees what belongs to them and their household.

- Operation: `farm_records_plots_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `village_id`, `verification`, `farm_id`, `plot_id`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_PlotResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/plots/{plot}`

Get a plot

- Operation: `farm_records_plots_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `plot`
- Answers: 200 `Envelope_PlotResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/plots/{plot}`

Correct a plot Field staff of the record's village.

- Operation: `farm_records_plots_correct`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `plot`
- Body: `PlotCorrection` as application/json
- Answers: 200 `Envelope_PlotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/plots/{plot}/verification`

Verify a plot Field staff of the record's village.

- Operation: `farm_records_plots_verify`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: The person who entered the record cannot verify it
- Path: `plot`
- Answers: 200 `Envelope_PlotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/privacy`

Read the current notice and my own choices

- Operation: `farm_records_privacy`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Current farm member and own consent only
- Answers: 200 `Envelope_PrivacySettings`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/privacy`

Publish a bilingual notice and optional approved pickup reminder

- Operation: `farm_records_privacy_publish`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm admin required
- Body: `PublishPrivacyNotice` as application/json
- Answers: 200 `Envelope_PrivacySettings`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/privacy/choice`

Record or withdraw my own acceptance and optional pickup reminders

- Operation: `farm_records_privacy_choose`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Current farm member and own consent only
- Body: `PrivacyChoice` as application/json
- Answers: 200 `Envelope_PrivacySettings`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/registrations`

Register a farmer Field staff of the village.

- Operation: `farm_records_register`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Body: `RegistrationRequest` as application/json
- Answers: 200 `Envelope_RegistrationResult`, 201 `Envelope_RegistrationResult`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-records.md](farm-records.md)

## farm-supply

### `GET /v1/workspace/{workspace}/farm/dispatch/options`

What a dispatch may send ops or admin.

- Operation: `farm_supply_dispatch_options`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Answers: 200 `Envelope_DispatchOptions`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/quiet-farmers`

Farmers who have not delivered Staff: registered persons in their villages (ops and admin: all) with no kg bought in a supply batch on or after Tanzania day `since` (default 30 days ago), or never.

- Operation: `farm_supply_quiet_farmers`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `since`, `village_id`, `page`, `page_size`
- Answers: 200 `Paginated_QuietFarmer`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/supply-batches`

List supply batches Staff: batches of their villages (ops and admin: all), newest first.

- Operation: `farm_supply_list`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Query: `page`, `page_size`
- Answers: 200 `Paginated_BatchResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/farm/supply-batches`

Buy harvests into a raw lot ops or admin who verified none of the harvests.

- Operation: `farm_supply_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Rule: Buyer must not be harvest verifier; only current verified actual harvest and uncommitted kg
- Body: `CreateBatchRequest` as application/json
- Answers: 200 `Envelope_BatchResource`, 201 `Envelope_BatchResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/supply-batches/options`

What a new batch can buy ops or admin.

- Operation: `farm_supply_options`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Query: `village_id`, `crop_id`
- Answers: 200 `Envelope_OptionsResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/farm/supply-batches/raw-product`

Add a raw product for batches ops or admin, no `product.create` needed.

- Operation: `farm_supply_raw_product`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `RawProductRequest` as application/json
- Answers: 201 `Envelope_RawProductCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/supply-batches/{batch}`

Get a supply batch

- Operation: `farm_supply_get`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `batch`
- Answers: 200 `Envelope_BatchResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/farm/supply-batches/{batch}/corrections`

Request a kg correction of a batch ops or admin.

- Operation: `farm_supply_correction_request`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Rule: Kg only; target kg per share and farmer; refused when raw lot sold out, dispatched cut, short free stock or over-commitment
- Rule: Files a pending request only; a different ops/admin approves in the Office
- Path: `batch`
- Body: `CreateSupplyCorrectionRequest` as application/json
- Answers: 200 `Envelope_SupplyCorrectionResource`, 201 `Envelope_SupplyCorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/supply-corrections`

List supply corrections Staff: corrections of their villages (ops and admin: all), newest first, with each one's lines and money effect.

- Operation: `farm_supply_correction_list`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Query: `status`, `batch_id`, `page`, `page_size`
- Answers: 200 `Paginated_SupplyCorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/farm/supply-corrections/{correction}`

Get a supply correction

- Operation: `farm_supply_correction_get`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `correction`
- Answers: 200 `Envelope_SupplyCorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/farm/supply-corrections/{correction}/approve`

Approve a supply correction ops or admin other than the requester.

- Operation: `farm_supply_correction_approve`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Rule: Four eyes: decider is not the requester (service + DB CHECK)
- Path: `correction`
- Answers: 200 `Envelope_SupplyCorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/farm/supply-corrections/{correction}/reject`

Reject a supply correction ops or admin other than the requester.

- Operation: `farm_supply_correction_reject`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Rule: Four eyes: decider is not the requester (service + DB CHECK)
- Path: `correction`
- Answers: 200 `Envelope_SupplyCorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-surveys

### `GET /v1/workspace/{workspace}/farm/surveys`

List surveys ops and admin see every survey; others see live and closed surveys for every village or one of theirs.

- Operation: `farm_surveys_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`
- Answers: 200 `Paginated_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-surveys.md](farm-surveys.md)

### `POST /v1/workspace/{workspace}/farm/surveys`

Author a survey (draft) Farm admin only.

- Operation: `farm_surveys_create`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Body: `SurveyRequest` as application/json
- Answers: 200 `Envelope_SurveyResource`, 201 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-surveys.md](farm-surveys.md)

### `GET /v1/workspace/{workspace}/farm/surveys/eligibility`

Surveys my household may answer Every live or closed survey the caller sees, with `eligible` and, when not, the reason as written.

- Operation: `farm_surveys_eligibility`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`, `assisted_person_id`
- Answers: 200 `Paginated_Eligibility`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/surveys/incentive-caps/{currency}`

Set the maximum survey reward per household in this workspace currency

- Operation: `farm_surveys_set_incentive_cap`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm administrator required
- Path: `currency`
- Body: `IncentiveCapRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/surveys/{survey}`

Get a survey with its questions

- Operation: `farm_surveys_get`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `survey`
- Answers: 200 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/farm/surveys/{survey}`

Change a draft survey

- Operation: `farm_surveys_update`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`
- Query: `revision` (required)
- Body: `SurveyRequest` as application/json
- Answers: 200 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/farm/surveys/{survey}`

Delete an unpublished draft survey

- Operation: `farm_surveys_delete`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm administrator required
- Path: `survey`
- Query: `revision` (required)
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/close`

Close a live survey

- Operation: `farm_surveys_close`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`
- Query: `revision` (required)
- Answers: 200 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/copy`

Copy a survey into a new draft without responses or a closing date

- Operation: `farm_surveys_copy`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm administrator required
- Path: `survey`
- Query: `revision` (required)
- Answers: 201 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/surveys/{survey}/corrections`

List survey correction requests for ops or admin

- Operation: `farm_surveys_corrections`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace
- Path: `survey`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_SurveyCorrection`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/publish`

Publish a draft (draft -> live) Farm admin.

- Operation: `farm_surveys_publish`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`
- Query: `revision` (required)
- Answers: 200 `Envelope_SurveyResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/questions`

Add a question to a draft

- Operation: `farm_surveys_add_question`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`
- Query: `revision` (required)
- Body: `QuestionRequest` as application/json
- Answers: 201 `Envelope_QuestionCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/farm/surveys/{survey}/questions/{question}`

Replace a question of a draft

- Operation: `farm_surveys_replace_question`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`, `question`
- Query: `revision` (required)
- Body: `QuestionRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/farm/surveys/{survey}/questions/{question}`

Remove a question from a draft

- Operation: `farm_surveys_remove_question`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::is_admin required
- Path: `survey`, `question`
- Query: `revision` (required)
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/responses`

Answer a survey (once per household) The household's answers in one go.

- Operation: `farm_surveys_answer`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `survey`
- Body: `ResponseRequest` as application/json
- Answers: 200 `Envelope_Submitted`, 201 `Envelope_Submitted`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/surveys/{survey}/responses/{response}`

Review my submitted answers

- Operation: `farm_surveys_submission`
- Access: user token; permission farm role `farmer`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Linked respondent may access only their own submission
- Path: `survey`, `response`
- Answers: 200 `Envelope_SurveySubmission`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/responses/{response}/correction`

Request a correction to my submitted answers

- Operation: `farm_surveys_request_correction`
- Access: user token; permission farm role `farmer`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Linked respondent may access only their own submission
- Path: `survey`, `response`
- Body: `SurveyCorrectionRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/surveys/{survey}/results`

Survey answers and voucher totals

- Operation: `farm_surveys_results`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `survey`
- Answers: 200 `Envelope_SurveyResults`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/surveys/{survey}/swap-questions`

Exchange two draft question positions atomically

- Operation: `farm_surveys_swap_questions`
- Access: user token; permission farm role `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Farm administrator required
- Path: `survey`
- Query: `revision` (required)
- Body: `SwapQuestionsRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/surveys/{survey}/vouchers`

A survey's vouchers (no codes)

- Operation: `farm_surveys_vouchers`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `survey`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_SurveyVoucher`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## farm-tower

### `GET /v1/workspace/{workspace}/farm/verify-queue/summary`

Records to verify Per kind and in total, the records the caller's verify lists hold (`?verification=unverified,pending`): ops and admin the workspace, field officers their villages, a farmer their own records.

- Operation: `farm_tower_verify_summary`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Answers: 200 `Envelope_VerifyQueueSummary`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tower.md](farm-tower.md)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/data-quality`

Village data quality

- Operation: `farm_tower_data_quality`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `village`
- Answers: 200 `Envelope_VillageDataQualityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tower.md](farm-tower.md)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/production`

Village production Staff of the village.

- Operation: `farm_tower_production`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Path: `village`
- Answers: 200 `Envelope_Vec_VillageProductionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tower.md](farm-tower.md)

## farm-villages

### `GET /v1/workspace/{workspace}/farm/villages`

List villages

- Operation: `farm_villages_list`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`
- Answers: 200 `Paginated_VillageResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `POST /v1/workspace/{workspace}/farm/villages`

Create a village ops or admin.

- Operation: `farm_villages_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Body: `CreateVillageRequest` as application/json
- Answers: 200 `Envelope_VillageResource`, 201 `Envelope_VillageResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `PATCH /v1/workspace/{workspace}/farm/villages/{village}`

Change a village

- Operation: `farm_villages_update`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `village`
- Body: `UpdateVillageRequest` as application/json
- Answers: 200 `Envelope_VillageResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `GET /v1/workspace/{workspace}/farm/villages/{village}/capacity`

Capacity history and scheduled changes

- Operation: `farm_villages_capacity_history`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Operations or admin in this workspace
- Path: `village`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CapacityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

### `POST /v1/workspace/{workspace}/farm/villages/{village}/capacity`

Record a new village capacity ops or admin.

- Operation: `farm_villages_capacity_create`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `village`
- Body: `CapacityRequest` as application/json
- Answers: 200 `Envelope_CapacityResource`, 201 `Envelope_CapacityResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [farm-tenancy.md](farm-tenancy.md)

## farm-vouchers

### `GET /v1/workspace/{workspace}/farm/redemptions`

Redemption log for cash reconciliation

- Operation: `farm_vouchers_redemptions`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Query: `from` (required), `to` (required), `page`, `page_size`
- Answers: 200 `Paginated_Redemption`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/redemptions/totals`

Redemptions per officer per day

- Operation: `farm_vouchers_redemption_totals`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Query: `from` (required), `to` (required), `page`, `page_size`
- Answers: 200 `Envelope_Vec_RedemptionTotal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/vouchers/find`

Find recent vouchers by respondent, outstanding first Staff only.

- Operation: `farm_vouchers_find`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Body: `VoucherSearchRequest` as application/json
- Answers: 200 `Envelope_Vec_LookupResult`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/vouchers/lookup`

Scan a voucher code Field staff.

- Operation: `farm_vouchers_lookup`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Body: `LookupRequest` as application/json
- Answers: 200 `Envelope_LookupResult`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/vouchers/mine`

My household's vouchers, with codes

- Operation: `farm_vouchers_mine`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Query: `page`, `page_size`
- Answers: 200 `Paginated_MyVoucher`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/vouchers/redeem`

Redeem a voucher face to face Field staff of the voucher's village who neither registered nor verified the household and are not in it; a held voucher needs ops or admin.

- Operation: `farm_vouchers_redeem`
- Access: user token; permission farm role `field_officer` or `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: Staff role and applicable village scope required
- Rule: Physical ID/name check; independent third staff member, audit hold and redemption status checks
- Body: `RedeemRequest` as application/json
- Answers: 200 `Envelope_Redeemed`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/farm/vouchers/{voucher}/timeline`

A voucher's trail Filtered by who asks: the household sees issued, answered, redeemed and voided; field staff of the village also see registration, verification, publication and scans; ops and admin see everything, refused scans and login

- Operation: `farm_vouchers_timeline`
- Access: user token
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Path: `voucher`
- Answers: 200 `Envelope_Vec_TrailEntry`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/farm/vouchers/{voucher}/void`

Void an unredeemed voucher

- Operation: `farm_vouchers_void`
- Access: user token; permission farm role `ops` or `admin`
- Rule: FarmAccess live roles, village/person scope; service checks authoritative
- Rule: FarmAccess::manages required; resource-specific checks still apply
- Path: `voucher`
- Body: `VoidRequest` as application/json
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## files

### `GET /v1/workspace/{workspace}/files`

List files

- Operation: `files_list`
- Access: user token; permission `file.list`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_FileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [files.md](files.md)

### `POST /v1/workspace/{workspace}/files`

Upload a file (multipart form or base64 JSON)

- Operation: `files_create`
- Access: user token; permission `file.create`
- Body: `UploadRequest` as application/json, `UploadForm` as multipart/form-data
- Answers: 201 `Envelope_FileCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [files.md](files.md)

### `GET /v1/workspace/{workspace}/files/{file}`

Get a file and a fresh download URL

- Operation: `files_get`
- Access: user token; permission `file.get`
- Path: `file`
- Answers: 200 `Envelope_FileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [files.md](files.md), [analytics.md](analytics.md)

### `DELETE /v1/workspace/{workspace}/files/{file}`

Delete a file

- Operation: `files_delete`
- Access: user token; permission `file.delete`
- Path: `file`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [files.md](files.md), [analytics.md](analytics.md)

## flow-scenes

### `GET /v1/workspace/{workspace}/flow/scenes`

My Flow scenes (Your Flow layout: which cards and charts, order, hidden) The caller's own Flow scenes here: built-in defaults merged with what the caller saved, sorted by position then key.

- Operation: `flow_scenes_list`
- Access: user token
- Rule: Caller's own rows only (workspace_id and user_id); another workspace is 404
- Answers: 200 `Envelope_Vec_FlowScene`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [flow-scenes.md](flow-scenes.md)

### `POST /v1/workspace/{workspace}/flow/scenes/reset`

Reset my Flow to the defaults Drops every scene setting the caller saved in this workspace.

- Operation: `flow_scenes_reset`
- Access: user token
- Rule: Caller's own rows only (workspace_id and user_id); another workspace is 404
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [flow-scenes.md](flow-scenes.md)

### `PUT /v1/workspace/{workspace}/flow/scenes/{scene}`

Change one of my Flow scenes (reorder, hide, pick cards and charts) Saves the caller's settings for one scene.

- Operation: `flow_scenes_update`
- Access: user token
- Rule: Caller's own rows only (workspace_id and user_id); another workspace is 404
- Rule: Adding a component needs that component's read permission (order.list, invoice.list, stock.list)
- Path: `scene`
- Body: `UpdateFlowSceneRequest` as application/json
- Answers: 200 `Envelope_FlowScene`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [flow-scenes.md](flow-scenes.md)

### `DELETE /v1/workspace/{workspace}/flow/scenes/{scene}`

Restore one of my Flow scenes to its default (or remove a custom scene) Drops the caller's saved settings for one scene: a built-in goes back to its default, a custom scene disappears.

- Operation: `flow_scenes_delete`
- Access: user token
- Rule: Caller's own rows only (workspace_id and user_id); another workspace is 404
- Path: `scene`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [flow-scenes.md](flow-scenes.md)

## group

### `GET /v1/workspace/{workspace}/group/access-rights`

Which ERP groups give which right, and which rights one person must not hold together

- Operation: `group_access_rights_get`
- Access: user token; permission `integration.manage`
- Rule: Internal: rights and conflict rules are set on the Office access review screen; native Office use only
- Answers: 200 `Envelope_AccessRights`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md)

### `POST /v1/workspace/{workspace}/group/access-rights`

Replace the rights and conflict rules Full replace.

- Operation: `group_access_rights_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: rights and conflict rules are set on the Office access review screen; native Office use only
- Body: `AccessRightsInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md)

### `GET /v1/workspace/{workspace}/group/accounts`

The group chart of accounts

- Operation: `group_accounts_get`
- Access: user token; permission `integration.view`
- Rule: Internal: group chart setup is not an assistant tool; native Office use only
- Answers: 200 `Envelope_Vec_GroupAccount`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `POST /v1/workspace/{workspace}/group/accounts`

Replace the group chart of accounts

- Operation: `group_accounts_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: group chart setup is not an assistant tool; native Office use only
- Body: `GroupAccountsInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `GET /v1/workspace/{workspace}/group/entities`

List the group's legal entities

- Operation: `group_entities_list`
- Access: user token; permission `integration.view`
- Answers: 200 `Envelope_Vec_Entity`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [intercompany.md](intercompany.md)

### `POST /v1/workspace/{workspace}/group/entities`

Replace the group's legal entities

- Operation: `group_entities_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: group registry setup is not an assistant tool; native Office use only
- Body: `EntitiesInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [intercompany.md](intercompany.md)

### `GET /v1/workspace/{workspace}/group/entities/{entity}/account-map`

Which group account each of this entity's accounts rolls into

- Operation: `group_account_map_get`
- Access: user token; permission `integration.view`
- Rule: Internal: group chart setup is not an assistant tool; native Office use only
- Path: `entity`
- Answers: 200 `Envelope_Vec_AccountMap`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `POST /v1/workspace/{workspace}/group/entities/{entity}/account-map`

Replace this entity's account map

- Operation: `group_account_map_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: group chart setup is not an assistant tool; native Office use only
- Path: `entity`
- Body: `AccountMapsInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `GET /v1/workspace/{workspace}/group/entities/{entity}/counterparties`

How other entities appear in this entity's books

- Operation: `group_counterparties_get`
- Access: user token; permission `integration.view`
- Rule: Internal: group registry setup is not an assistant tool; native Office use only
- Path: `entity`
- Answers: 200 `Envelope_Vec_Counterparty`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md), [intercompany.md](intercompany.md)

### `POST /v1/workspace/{workspace}/group/entities/{entity}/counterparties`

Replace this entity's counterparties

- Operation: `group_counterparties_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: group registry setup is not an assistant tool; native Office use only
- Path: `entity`
- Body: `CounterpartiesInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md), [intercompany.md](intercompany.md)

### `GET /v1/workspace/{workspace}/group/entities/{entity}/item-template`

An entity's item defaults

- Operation: `group_item_template_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-15 new item onboarding templates are not assistant tools; native Office use only
- Path: `entity`
- Answers: 200 `Envelope_ItemTemplate`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [item-onboarding.md](item-onboarding.md)

### `POST /v1/workspace/{workspace}/group/entities/{entity}/item-template`

Replace an entity's item defaults `code_rule` (with `{code}`), `uom`, `category`, `tax`, as that ERP takes them.

- Operation: `group_item_template_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-15 new item onboarding templates are not assistant tools; native Office use only
- Path: `entity`
- Body: `ItemTemplateInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [item-onboarding.md](item-onboarding.md)

### `GET /v1/workspace/{workspace}/group/fx-tolerances`

How far our entities' exchange rates may differ, per currency pair

- Operation: `group_fx_tolerances_get`
- Access: user token; permission `integration.view`
- Rule: Internal: tolerances are set on the Office exchange rates screen; native Office use only
- Answers: 200 `Envelope_Vec_FxTolerance`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [fx-rates.md](fx-rates.md)

### `POST /v1/workspace/{workspace}/group/fx-tolerances`

Replace the exchange-rate tolerances Full replace by pair; pairs left out are removed.

- Operation: `group_fx_tolerances_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: tolerances are set on the Office exchange rates screen; native Office use only
- Body: `FxTolerancesInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [fx-rates.md](fx-rates.md)

### `GET /v1/workspace/{workspace}/group/in-transit-rules`

Which entity ships to which, and how the receipt names the shipment

- Operation: `group_in_transit_rules_get`
- Access: user token; permission `integration.view`
- Rule: Internal: in-transit rules are set on the Office in-transit screen; native Office use only
- Answers: 200 `Envelope_Vec_InTransitRule`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md)

### `POST /v1/workspace/{workspace}/group/in-transit-rules`

Replace the in-transit rules Full replace by direction (shipping entity, receiving entity); directions left out are removed with their past lines.

- Operation: `group_in_transit_rules_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: in-transit rules are set on the Office in-transit screen; native Office use only
- Body: `InTransitRulesInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md)

### `GET /v1/workspace/{workspace}/group/parties`

Find group customers, vendors, items or people Each party lists its ERP records per entity: suggested (from equal tax id or e-mail domain and name), confirmed by a person, or rejected.

- Operation: `group_parties_search`
- Access: user token; permission `integration.view`
- Query: `kind`, `q`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_Party`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md), [customer-view.md](customer-view.md)

### `POST /v1/workspace/{workspace}/group/parties`

Create a group party with confirmed links

- Operation: `group_parties_create`
- Access: user token; permission `integration.reconcile`
- Rule: Internal: manual parties are made on the Office screen
- Body: `PartyInput` as application/json
- Answers: 201 `Envelope_PartyCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md), [customer-view.md](customer-view.md)

### `POST /v1/workspace/{workspace}/group/parties/scan`

Read customer or vendor masters and suggest links now

- Operation: `group_parties_scan`
- Access: user token; permission `integration.reconcile`
- Rule: Internal: nightly job; Office button only
- Body: `ScanInput` as application/json
- Answers: 202 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-view.md](customer-view.md), [vendor-dedupe.md](vendor-dedupe.md)

### `GET /v1/workspace/{workspace}/group/parties/{party}/credit-limits`

A group customer's credit limits per currency Limits live in Sayla only; nothing is pushed into an ERP.

- Operation: `group_credit_limits_get`
- Access: user token; permission `integration.view`
- Rule: Internal: group credit limits are set on the Office credit screen; native Office use only
- Path: `party`
- Answers: 200 `Envelope_Vec_CreditLimit`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [credit-exposure.md](credit-exposure.md)

### `POST /v1/workspace/{workspace}/group/parties/{party}/credit-limits`

Replace a group customer's credit limits Full replace by currency; currencies left out are removed.

- Operation: `group_credit_limits_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: group credit limits are set on the Office credit screen; native Office use only
- Path: `party`
- Body: `CreditLimitsInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [credit-exposure.md](credit-exposure.md)

### `POST /v1/workspace/{workspace}/group/parties/{party}/links`

Link an ERP record to a party (confirmed)

- Operation: `group_party_links_create`
- Access: user token; permission `integration.reconcile`
- Rule: Internal: manual links are made on the Office screen
- Path: `party`
- Body: `LinkInput` as application/json
- Answers: 201 `Envelope_LinkCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-view.md](customer-view.md)

### `POST /v1/workspace/{workspace}/group/parties/{party}/links/{link}/decide`

Confirm or reject a suggested link `ext_id` must repeat the link's record id.

- Operation: `group_party_links_decide`
- Access: user token; permission `integration.reconcile`
- Rule: integration.reconcile; 409 party_link_taken when the record is confirmed elsewhere; 409 when already decided; reason required to reject
- Path: `party`, `link`
- Headers: `Idempotency-Key`
- Body: `DecideInput` as application/json
- Answers: 200 `Envelope_Party`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md), [customer-view.md](customer-view.md)

## hourly-rates

### `GET /v1/workspace/{workspace}/hourly-rates`

List hourly rates

- Operation: `hourly_rates_list`
- Access: user token; permission `hourlyrate.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_HourlyRateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/hourly-rates`

Create an hourly rate

- Operation: `hourly_rates_create`
- Access: user token; permission `hourlyrate.create`
- Body: `CreateHourlyRateRequest` as application/json
- Answers: 201 `Envelope_HourlyRateCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/hourly-rates/{hourly_rate}`

Get an hourly rate

- Operation: `hourly_rates_get`
- Access: user token; permission `hourlyrate.get`
- Path: `hourly_rate`
- Answers: 200 `Envelope_HourlyRateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/hourly-rates/{hourly_rate}`

Update an hourly rate (both prices always required)

- Operation: `hourly_rates_update`
- Access: user token; permission `hourlyrate.update`
- Path: `hourly_rate`
- Body: `UpdateHourlyRateRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/hourly-rates/{hourly_rate}`

Delete an hourly rate

- Operation: `hourly_rates_delete`
- Access: user token; permission `hourlyrate.delete`
- Path: `hourly_rate`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## imports

### `GET /v1/workspace/{workspace}/imports`

imports_list: List import batches, newest first.

- Operation: `imports_list`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`, `status`, `profile`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [imports.md](imports.md), [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/imports`

imports_create: Start an import batch (products or relations).

- Operation: `imports_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_ImportCreatePayload` as application/json
- Answers: 201 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [imports.md](imports.md), [accounting.md](accounting.md)

### `GET /v1/workspace/{workspace}/imports/{import}`

imports_get: One batch with row counts and allowed actions.

- Operation: `imports_get`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `import`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/imports/{import}/apply`

imports_apply: Queue the valid rows for native writes (202); invalid rows never apply.

- Operation: `imports_apply`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `import`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ImportApplyPayload` as application/json
- Answers: 202 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/imports/{import}/chunks/{index}`

imports_upload: Upload one chunk (≤ 20 rows, ≤ 60 KiB); same rows replay, other rows 409.

- Operation: `imports_upload`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `import`, `index`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ImportChunkPayload` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/imports/{import}/rows`

imports_rows: Rows of the current revision (review before apply, results after).

- Operation: `imports_rows`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `import`
- Query: `page`, `page_size`, `status`, `profile`
- Answers: 200 `Paginated_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/imports/{import}/validate`

imports_validate: Validate the complete revision; returns the validation fingerprint.

- Operation: `imports_validate`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `import`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ImportValidatePayload` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## integrations

### `GET /v1/workspace/{workspace}/integrations/connections`

List connections

- Operation: `integrations_connections_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_ConnectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/connections`

Create a connection (draft)

- Operation: `integrations_connections_create`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Body: `ConnectionInput` as application/json
- Answers: 201 `Envelope_ConnectionCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/integrations/connections/{connection}`

Get a connection

- Operation: `integrations_connections_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `connection`
- Answers: 200 `Envelope_ConnectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/connections/{connection}`

Update a connection (send only changed fields)

- Operation: `integrations_connections_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `connection`
- Body: `ConnectionInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/connections/{connection}/disconnect`

Disconnect and drop the stored secret

- Operation: `integrations_connections_disconnect`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `connection`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/connections/{connection}/test`

Probe a connection and update its status

- Operation: `integrations_connections_test`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `connection`
- Answers: 200 `Envelope_ConnectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/integrations/pairs`

List pairs

- Operation: `integrations_pairs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PairResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md), [stock-checks.md](stock-checks.md)

### `POST /v1/workspace/{workspace}/integrations/pairs`

Create a pair (draft)

- Operation: `integrations_pairs_create`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Body: `PairInput` as application/json
- Answers: 201 `Envelope_PairCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md), [stock-checks.md](stock-checks.md)

### `GET /v1/workspace/{workspace}/integrations/pairs/{pair}`

Get a pair

- Operation: `integrations_pairs_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Answers: 200 `Envelope_PairResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}`

Update a pair's config

- Operation: `integrations_pairs_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Body: `PairInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/activate`

Activate a pair

- Operation: `integrations_pairs_activate`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Answers: 200 `Envelope_PairResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/integrations/pairs/{pair}/join-rules/{rule}`

Get a report pair's join rule WF-05 report pairs only; `rule` is `so_external_id_template`.

- Operation: `integrations_join_rules_get`
- Access: user token; permission `integration.view`
- Rule: Internal: integration setup routes are not assistant tools; native Office use only
- Path: `pair`, `rule`
- Answers: 200 `Envelope_JoinRuleResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/join-rules/{rule}`

Save a report pair's join rule Insert or replace (K9: POST, no PUT).

- Operation: `integrations_join_rules_save`
- Access: user token; permission `integration.manage`
- Rule: Internal: integration setup routes are not assistant tools; native Office use only
- Path: `pair`, `rule`
- Body: `JoinRuleInput` as application/json
- Answers: 200 `Envelope_JoinRuleResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/integrations/pairs/{pair}/mappings`

List a pair's mappings

- Operation: `integrations_mappings_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Query: `entity`, `page`, `page_size`
- Answers: 200 `Paginated_MappingResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/mappings`

Create or replace a mapping

- Operation: `integrations_mappings_upsert`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Body: `MappingInput` as application/json
- Answers: 201 `Envelope_MappingCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/integrations/pairs/{pair}/mappings/{mapping}`

Delete a mapping

- Operation: `integrations_mappings_delete`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`, `mapping`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/pause`

Pause a pair

- Operation: `integrations_pairs_pause`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `pair`
- Answers: 200 `Envelope_PairResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes`

Get a stock pair's location scopes

- Operation: `integrations_stock_scopes_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-04 routes are not assistant tools; native Office use only
- Path: `pair`
- Answers: 200 `Envelope_Vec_StockScope`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock-checks.md](stock-checks.md)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes`

Save a stock pair's location scopes Upsert by `netsuite_location_id`; scopes not sent are deleted.

- Operation: `integrations_stock_scopes_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-04 routes are not assistant tools; native Office use only
- Path: `pair`
- Body: `StockScopesRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock-checks.md](stock-checks.md)

### `GET /v1/workspace/{workspace}/integrations/pairs/{pair}/tolerances`

Get a matching pair's tolerances

- Operation: `integrations_tolerances_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-02 routes are not assistant tools; native Office use only
- Path: `pair`
- Answers: 200 `Envelope_Vec_Tolerance`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [matching.md](matching.md)

### `POST /v1/workspace/{workspace}/integrations/pairs/{pair}/tolerances`

Replace a matching pair's tolerances

- Operation: `integrations_tolerances_update`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-02 routes are not assistant tools; native Office use only
- Path: `pair`
- Body: `TolerancesRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [matching.md](matching.md)

## invites

### `POST /v1/invites`

Accept or decline an invite

- Operation: `invites_answer`
- Access: user token
- Body: `AnswerRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md), [auth.md](auth.md)

### `GET /v1/invites/get-invite-status/{code}`

Look up an invite link

- Operation: `invites_status`
- Access: public
- Path: `code`
- Answers: 200 `Envelope_InviteStatusResponse`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md)

### `POST /v1/register`

Create an account through an invite

- Operation: `invites_register`
- Access: public
- Body: `RegisterRequest` as application/json
- Answers: 201 `Envelope_TokenResponse`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md), [auth.md](auth.md)

### `GET /v1/workspace/{workspace}/invites`

List sent invites

- Operation: `invites_list`
- Access: user token; permission `invite.list`
- Query: `filter[invite_status]`, `page`, `page_size`
- Answers: 200 `Paginated_InviteResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md), [auth.md](auth.md)

### `POST /v1/workspace/{workspace}/invites`

Invite someone by email, optionally into a team (role) such as Managers that sets their permissions Pass `team_id` (from `teams_list`) to give the person that team's role and permissions when they accept.

- Operation: `invites_send`
- Access: user token; permission `invite.create`
- Body: `SendInviteRequest` as application/json
- Answers: 201 `Envelope_InviteCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md), [auth.md](auth.md)

### `DELETE /v1/workspace/{workspace}/invites/{invite}`

Withdraw an invite

- Operation: `invites_delete`
- Access: user token; permission `invite.delete`
- Path: `invite`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invites.md](invites.md)

## invoice-payments

### `POST /v1/workspace/{workspace}/invoices/{invoice}/mark-as-credited`

Mark a pending credit note as paid out

- Operation: `invoice_payments_mark_as_credited`
- Access: user token; permission `invoice.credit`
- Path: `invoice`
- Headers: `Idempotency-Key`
- Body: `MarkCreditedRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/payments`

Record a payment on an invoice

- Operation: `invoice_payments_create`
- Access: user token; permission `invoicepayment.create`
- Path: `invoice`
- Headers: `Idempotency-Key`
- Body: `CreatePaymentRequest` as application/json
- Answers: 201 `Envelope_PaymentCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/invoices/{invoice}/payments/{payment}`

Void a payment

- Operation: `invoice_payments_void`
- Access: user token; permission `invoicepayment.delete`
- Path: `invoice`, `payment`
- Headers: `Idempotency-Key`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## invoices

### `GET /v1/invoices/fetch-from-hashed/{token}`

Public payment page of a sent invoice (no login)

- Operation: `invoices_public`
- Access: public
- Path: `token`
- Answers: 200 `Envelope_PublicInvoice`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `GET /v1/invoices/fetch-from-hashed/{token}/payment`

Read an invoice payment status

- Operation: `invoices_gateway_status`
- Access: public
- Path: `token`
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

### `POST /v1/invoices/fetch-from-hashed/{token}/payment`

Start or resume an invoice payment

- Operation: `invoices_gateway_create`
- Access: public
- Path: `token`
- Body: `InvoiceGatewayCollectionRequest` as application/json
- Answers: 200 `Envelope_Value`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

### `GET /v1/invoices/fetch-from-hashed/{token}/payment/qr`

Read an invoice payment QR image

- Operation: `invoices_gateway_qr`
- Access: public
- Path: `token`
- Answers: 200 `undefined[]`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

### `GET /v1/workspace/{workspace}/invoices`

List invoices (a page, or `limit` rows without `meta`)

- Operation: `invoices_list`
- Access: user token; permission `invoice.list`
- Query: `page`, `page_size`, `relation_id`, `q`, `limit`, `status`, `in_status`, `is_credit`, `on_account`, `sent_before`, `due_before`
- Answers: 200 `InvoiceListPage`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/invoices`

Create a draft invoice

- Operation: `invoices_create`
- Access: user token; permission `invoice.create`
- Body: `CreateInvoiceRequest` as application/json
- Answers: 201 `Envelope_InvoiceCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/invoices-export`

Export invoices for my accountant as a CSV download (export invoices for accountant, bookkeeping) CSV of the numbered invoices (credit notes and cancelled ones too, for a gapless number sequence) dated in `[from, to)`: one row per line with customer, VAT number, VAT rate, line and invoice totals.

- Operation: `invoices_export`
- Access: user token; permission `invoice.list`
- Query: `from` (required), `to` (required)
- Answers: 200 `Envelope_InvoiceExport`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [analytics.md](analytics.md)

### `GET /v1/workspace/{workspace}/invoices/send-tasks/active`

Pending or uncertain invoice deliveries

- Operation: `invoices_send_tasks`
- Access: user token; permission `invoice.list`
- Answers: 200 `SendTasks`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `GET /v1/workspace/{workspace}/invoices/{invoice}`

Get an invoice with lines, totals and payments

- Operation: `invoices_get`
- Access: user token; permission `invoice.view`
- Path: `invoice`
- Answers: 200 `Envelope_InvoiceResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [invoice-payments.md](invoice-payments.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}`

Update a draft invoice and the lines sent

- Operation: `invoices_update`
- Access: user token; permission `invoice.update`
- Path: `invoice`
- Body: `UpdateInvoiceRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [invoice-payments.md](invoice-payments.md)

### `DELETE /v1/workspace/{workspace}/invoices/{invoice}`

Cancel a draft invoice

- Operation: `invoices_delete`
- Access: user token; permission `invoice.delete`
- Path: `invoice`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [invoice-payments.md](invoice-payments.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/credit`

Create a credit note for an invoice

- Operation: `invoices_credit`
- Access: user token; permission `invoice.credit` and `invoice.create`
- Path: `invoice`
- Body: `CreditInvoiceRequest` as application/json
- Answers: 201 `Envelope_InvoiceCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/duplicate`

Copy an invoice as a new draft

- Operation: `invoices_duplicate`
- Access: user token; permission `invoice.create`
- Path: `invoice`
- Answers: 201 `Envelope_InvoiceCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `GET /v1/workspace/{workspace}/invoices/{invoice}/gateway`

Inspect invoice payments and refunds

- Operation: `invoices_gateway_inspect`
- Access: user token; permission `invoice.view`
- Rule: Invoice and operation ownership must match the active workspace.
- Path: `invoice`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/issue`

Issue a reviewed draft invoice

- Operation: `invoices_issue`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `invoice`
- Headers: `Idempotency-Key` (required)
- Body: `Action_IssuePayload` as application/json
- Answers: 200 `Envelope_Issued`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/issue/review`

Preview issuing a draft invoice

- Operation: `invoices_issue_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `invoice`
- Body: `IssueReviewBody` as application/json
- Answers: 200 `Envelope_IssueReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `GET /v1/workspace/{workspace}/invoices/{invoice}/preview`

Render the invoice as a PDF

- Operation: `invoices_preview`
- Access: user token; permission `invoice.view`
- Path: `invoice`
- Query: `pdf_template_id`
- Answers: 200 `Envelope_FileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/refunds`

Refund a credit note through its source payment

- Operation: `invoices_gateway_refund`
- Access: user token; permission `invoice.credit`
- Rule: Source-linked pending credit note, exact decimal balance and Idempotency-Key required; native UI only.
- Path: `invoice`
- Headers: `Idempotency-Key` (required)
- Body: `InvoiceGatewayRefundRequest` as application/json
- Answers: 201 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/resend`

Email a sent invoice again

- Operation: `invoices_resend`
- Access: user token; permission `invoice.send` and `workspace.send-message`
- Path: `invoice`
- Body: `SendMessageRequest` as application/json
- Answers: 200 `InvoiceDeliveryReply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md)

### `POST /v1/workspace/{workspace}/invoices/{invoice}/send`

Number, render and email an invoice

- Operation: `invoices_send`
- Access: user token; permission `invoice.send` and `workspace.send-message`
- Path: `invoice`
- Body: `SendMessageRequest` as application/json
- Answers: 200 `InvoiceDeliveryReply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [shipments.md](shipments.md)

## legacy-return-costs

### `POST /v1/workspace/{workspace}/legacy-return-costs`

Record a reviewed legacy return cost

- Operation: `legacy_return_costs_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_LegacyCostPayload` as application/json
- Answers: 201 `Envelope_LegacyCostResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

## lots

### `GET /v1/public/lots/{code}`

Public page of a lot

- Operation: `lots_public_get`
- Access: public
- Path: `code`
- Answers: 200 `Envelope_PublicLot`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots`

List lots

- Operation: `lots_list`
- Access: user token
- Query: `product_id`, `status`, `q`, `page`, `page_size`
- Answers: 200 `Paginated_LotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `POST /v1/workspace/{workspace}/lots`

Create a lot

- Operation: `lots_create`
- Access: user token; permission `product.update`
- Body: `CreateLotRequest` as application/json
- Answers: 201 `Envelope_LotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots/{lot}`

Get a lot

- Operation: `lots_get`
- Access: user token
- Path: `lot`
- Answers: 200 `Envelope_LotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `PATCH /v1/workspace/{workspace}/lots/{lot}`

Update a lot

- Operation: `lots_update`
- Access: user token; permission `product.update`
- Path: `lot`
- Body: `UpdateLotRequest` as application/json
- Answers: 200 `Envelope_LotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots/{lot}/events`

List a lot's trail

- Operation: `lots_events`
- Access: user token
- Path: `lot`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_LotEventResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots/{lot}/farmer-credits`

Sales and returns of a lot that credited its farmers

- Operation: `lots_farmer_credits`
- Access: user token
- Path: `lot`
- Query: `page`, `page_size`
- Answers: 200 `FarmerCreditsPage`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots/{lot}/holds`

Orders still holding a lot Orders whose hold could not move off this lot when it went into quarantine or was recalled (no other sellable lot of the product at that warehouse had room for the whole hold).

- Operation: `lots_holds`
- Access: user token
- Path: `lot`
- Answers: 200 `Envelope_Vec_LotHold`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md), [attention.md](attention.md)

### `GET /v1/workspace/{workspace}/lots/{lot}/passport`

Get a lot's passport

- Operation: `lots_passport_get`
- Access: user token
- Path: `lot`
- Answers: 200 `Envelope_PassportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `PUT /v1/workspace/{workspace}/lots/{lot}/passport`

Replace a lot's passport draft

- Operation: `lots_passport_save`
- Access: user token; permission `product.update`
- Rule: Referenced files require file.get; workspace ownership and image/PDF checks
- Path: `lot`
- Body: `Passport` as application/json
- Answers: 200 `Envelope_PassportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `POST /v1/workspace/{workspace}/lots/{lot}/passport/publish`

Publish a lot's passport draft

- Operation: `lots_passport_publish`
- Access: user token; permission `product.update`
- Path: `lot`
- Answers: 200 `Envelope_PassportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `DELETE /v1/workspace/{workspace}/lots/{lot}/passport/publish`

Unpublish a lot's passport

- Operation: `lots_passport_unpublish`
- Access: user token; permission `product.update`
- Path: `lot`
- Answers: 200 `Envelope_PassportResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/lots/{lot}/stock`

A lot's free stock per warehouse One row per warehouse holding the lot, by warehouse name: `level`, `reserved` (held by orders) and `available`, as 2-decimal text.

- Operation: `lots_stock`
- Access: user token
- Path: `lot`
- Answers: 200 `Envelope_Vec_LotFreeStock`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md)

### `POST /v1/workspace/{workspace}/lots/{lot}/stock-mutations`

Put stock into or take it out of a lot

- Operation: `lots_stock_mutate`
- Access: user token; permission `product.update`
- Path: `lot`
- Headers: `Idempotency-Key`
- Body: `StockMutationRequest` as application/json
- Answers: 200 `Envelope_LotStockLevel`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [lots.md](lots.md), [farm-supply.md](farm-supply.md)

## messages

### `GET /v1/workspace/{workspace}/email-profiles/{profile}/test-connection`

Send a test email to the caller through a profile

- Operation: `messages_profile_test`
- Access: user token; permission `emailprofile.update`
- Path: `profile`
- Answers: 200 `Envelope_ProfileTestResult`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [messages.md](messages.md)

### `POST /v1/workspace/{workspace}/send-message`

Send an email (or log a manual send)

- Operation: `messages_send`
- Access: user token; permission `workspace.send-message`
- Body: `SendMessageRequest` as application/json
- Answers: 200 `SendMessageReply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [messages.md](messages.md), [invoices.md](invoices.md)

### `GET /v1/workspace/{workspace}/settings/email-logs`

List sent emails, newest first

- Operation: `messages_logs`
- Access: user token; permission `setting.get`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_EmailLog`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [messages.md](messages.md)

### `POST /v1/workspace/{workspace}/settings/office365/test-connection`

Test Microsoft Graph credentials and mailbox access

- Operation: `messages_office365_connection`
- Access: user token; permission `setting.update`
- Body: `Office365Request` as application/json
- Answers: 200 `Office365Reply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [messages.md](messages.md)

### `POST /v1/workspace/{workspace}/settings/office365/test-send`

Send a test email through Microsoft Graph

- Operation: `messages_office365_send`
- Access: user token; permission `setting.update`
- Body: `Office365Request` as application/json
- Answers: 200 `Office365Reply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [messages.md](messages.md)

## nav-prefs

### `GET /v1/workspace/{workspace}/me/nav`

My sidebar: pinned pages and recent pages in this workspace The caller's own pins (max 3, their order) and recent pages (max 8, newest first).

- Operation: `nav_prefs_get`
- Access: user token
- Rule: Any active workspace member; reads and writes only their own row
- Answers: 200 `Envelope_NavPrefs`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [nav-prefs.md](nav-prefs.md)

### `PUT /v1/workspace/{workspace}/me/nav/pins`

Set my pinned sidebar pages (pin, unpin, reorder) Replaces the caller's pins with 0-3 distinct app paths (`^/[a-z0-9/_-]{0,80}$`, no leading `//`).

- Operation: `nav_prefs_pins_set`
- Access: user token
- Rule: Any active workspace member; reads and writes only their own row
- Body: `PinsBody` as application/json
- Answers: 200 `Envelope_NavPrefs`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [nav-prefs.md](nav-prefs.md)

### `POST /v1/workspace/{workspace}/me/nav/visits`

Record a page I opened (recent pages) Puts `href` first in the caller's recent pages, drops its older copy, keeps the 8 newest.

- Operation: `nav_prefs_visits_record`
- Access: user token
- Rule: Any active workspace member; reads and writes only their own row
- Body: `VisitBody` as application/json
- Answers: 200 `Envelope_NavPrefs`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [nav-prefs.md](nav-prefs.md)

## orders

### `GET /v1/workspace/{workspace}/orders`

List orders

- Operation: `orders_list`
- Access: user token; permission `order.list`
- Query: `page`, `page_size`, `status`, `relation_id`, `created_from`, `created_to`
- Answers: 200 `Paginated_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [assistant.md](assistant.md)

### `POST /v1/workspace/{workspace}/orders`

Create a draft order

- Operation: `orders_create`
- Access: user token; permission `order.create`
- Headers: `Idempotency-Key`
- Body: `CreateOrderRequest` as application/json
- Answers: 201 `Envelope_OrderCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [assistant.md](assistant.md)

### `GET /v1/workspace/{workspace}/orders/{order}`

Get an order

- Operation: `orders_get`
- Access: user token; permission `order.view`
- Path: `order`
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [mcp.md](mcp.md)

### `PATCH /v1/workspace/{workspace}/orders/{order}`

Change an order

- Operation: `orders_update`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Body: `UpdateOrderRequest` as application/json
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [mcp.md](mcp.md)

### `DELETE /v1/workspace/{workspace}/orders/{order}`

Delete a draft order

- Operation: `orders_delete`
- Access: user token; permission `order.delete`
- Path: `order`
- Headers: `Idempotency-Key`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/orders/{order}/cancel`

Cancel an order

- Operation: `orders_cancel`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/complete`

Complete an open order

- Operation: `orders_complete`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/confirm`

Confirm a draft

- Operation: `orders_confirm`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md)

### `GET /v1/workspace/{workspace}/orders/{order}/events`

List an order's events Who did what to the order, newest first.

- Operation: `orders_events`
- Access: user token; permission `order.view`
- Path: `order`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_OrderEventResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md)

### `POST /v1/workspace/{workspace}/orders/{order}/invoice`

Make the order's invoice

- Operation: `orders_invoice`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [invoices.md](invoices.md)

### `POST /v1/workspace/{workspace}/orders/{order}/pick`

Record picked quantities

- Operation: `orders_pick`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Body: `LinesQuantityRequest` as application/json
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md)

### `POST /v1/workspace/{workspace}/orders/{order}/refunds`

Refund part of an online (card or web) payment Only an order paid online.

- Operation: `orders_refund`
- Access: user token; permission `order.delete`
- Rule: Globadyme refunds reject assistant execution at runtime; only legacy-provider refunds retain approved assistant review.
- Path: `order`
- Headers: `Idempotency-Key`
- Body: `RefundRequest` as application/json
- Answers: 201 `Envelope_RefundCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [payments.md](payments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/returns`

Take back returned quantities

- Operation: `orders_returns`
- Access: user token; permission `order.update`
- Path: `order`
- Headers: `Idempotency-Key`
- Body: `LinesQuantityRequest` as application/json
- Answers: 200 `Envelope_OrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [invoices.md](invoices.md)

### `GET /v1/workspace/{workspace}/sales-summary`

Sales (revenue) in a time range per currency, incl and excl VAT Orders now `open`, `completed`, `partially_returned` or `returned`, counted at the time they were confirmed (else paid, completed or created).

- Operation: `orders_sales_summary`
- Access: user token; permission `order.list`
- Query: `from` (required), `to` (required), `source`
- Answers: 200 `Envelope_SalesSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [analytics.md](analytics.md)

### `GET /v1/workspace/{workspace}/sales/compare`

Compare sales of two periods (compare periods, this vs last, change %) Sales of `[from, to)` against `[compare_from, compare_to)` per currency sold in either: both totals, `gross_difference`, `orders_difference` and `gross_change_bp` (signed basis points, 10000 = +100 %, absent when the bas

- Operation: `orders_sales_compare`
- Access: user token; permission `order.list`
- Query: `from` (required), `to` (required), `compare_from` (required), `compare_to` (required), `source`
- Answers: 200 `Envelope_SalesCompare`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [analytics.md](analytics.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/sales/daily`

Sales per day for a chart (daily sales, revenue trend, per day) Gross (incl VAT), net and order count per local day in `[from, to)`, read in the workspace time zone (`time_zone`), same sold rule as `orders_sales_summary`.

- Operation: `orders_sales_daily`
- Access: user token; permission `order.list`
- Query: `from` (required), `to` (required), `source`
- Answers: 200 `Envelope_SalesDaily`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [analytics.md](analytics.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/sales/top-customers`

Top customers by sales in a period, optionally of one product (best customers, who buys the most of a product) Customers ranked per currency by the totals incl VAT of their orders sold in `[from, to)` (same sold rule as `orders_sales_summary`).

- Operation: `orders_top_customers`
- Access: user token; permission `order.list` and `relation.list`
- Query: `from` (required), `to` (required), `source`, `limit`, `by`, `product_id`, `variant_id`
- Answers: 200 `Envelope_TopCustomers`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [analytics.md](analytics.md), [mcp.md](mcp.md)

## payments

### `GET /v1/payments/fake/{id}`

The test provider's pay page Dev and staging only: exists while `PAYMENTS_PROVIDER=fake`, which a release build refuses.

- Operation: `payments_fake_page`
- Access: public
- Path: `id`
- Answers: 200, 404, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payments.md](payments.md)

### `POST /v1/payments/fake/{id}`

Pay or cancel on the test provider's page Dev and staging only.

- Operation: `payments_fake_decide`
- Access: public
- Path: `id`
- Body: `PayChoice` as application/x-www-form-urlencoded
- Answers: 303, 404, 408 `MessageBody`, 413 `MessageBody`, 422, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payments.md](payments.md)

### `POST /v1/payments/webhooks/globadyme/{workspace}/{environment}`

Signed Globadyme status callback

- Operation: `payments_globadyme_webhook`
- Access: public
- Path: `environment`
- Body: inline as application/json
- Answers: 200, 401 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/payments/webhooks/{provider}`

Payment provider event, one endpoint for every workspace For providers that hold one fixed endpoint (Stripe: `https://<api>/v1/payments/webhooks/stripe`).

- Operation: `payments_webhook_any`
- Access: public
- Path: `provider`
- Body: inline as application/json
- Answers: 200, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payments.md](payments.md)

### `POST /v1/payments/webhooks/{provider}/{workspace}`

Payment provider status-changed call The body names a payment or refund id in the provider's format (the in-process test provider: `id=<id>`, form encoded; Stripe: a signed event, `Stripe-Signature` checked first).

- Operation: `payments_webhook`
- Access: public
- Path: `provider`
- Body: inline as application/x-www-form-urlencoded
- Answers: 200, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payments.md](payments.md)

### `GET /v1/workspace/{workspace}/payments`

List bound payment operations

- Operation: `payments_gateway_list`
- Access: user token; permission one of `invoice.list`, `order.list`
- Rule: Server returns only invoice-owned operations with invoice.list or order-owned operations with order.list; no cross-owner access.
- Query: `page`, `per_page`
- Answers: 200, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payments.md](payments.md), [invoice-payments.md](invoice-payments.md)

### `POST /v1/workspace/{workspace}/payments/globadyme/{environment}/callback-secret/retire`

Retire previous callback secret with audit evidence

- Operation: `payments_globadyme_callback_retire`
- Access: user token; permission `workspace_admin`
- Rule: Explicit audited retirement of the previous environment callback secret.
- Path: `environment`
- Body: `Resolution` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

### `GET /v1/workspace/{workspace}/payments/{payment}`

Inspect owned transaction and chargeback evidence

- Operation: `payments_gateway_get`
- Access: user token; permission one of `invoice.view`, `order.view`
- Rule: Server checks invoice.view for invoice-owned operations and order.view for order-owned operations, in the current workspace.
- Path: `payment`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoice-payments.md](invoice-payments.md)

### `POST /v1/workspace/{workspace}/payments/{payment}/refresh`

Refresh authoritative payment evidence

- Operation: `payments_gateway_refresh`
- Access: user token; permission one of `invoice.view`, `order.view`
- Rule: Server checks invoice.view for invoice-owned operations and order.view for order-owned operations, in the current workspace.
- Rule: Reconciliation may apply provider financial receipts; never an autonomous assistant capability.
- Path: `payment`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/payments/{payment}/resolve`

Record audited provider-confirmed resolution

- Operation: `payments_gateway_resolve`
- Access: user token; permission `workspace_admin`
- Rule: Unknown gateway submissions or open collections with affirmative closed/no-charge evidence, or a paid captured source with a refund-observation warning and verified refund reconciliation; audited reason and provider evid
- Path: `payment`
- Body: `Resolution` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [globadyme.md](globadyme.md)

## pdf-templates

### `GET /v1/workspace/{workspace}/settings/pdf-templates`

List PDF templates

- Operation: `pdf_templates_list`
- Access: user token; permission `pdftemplate.list` and `pdftemplate.view`
- Query: `page`, `page_size`, `domain`, `q`, `relation_type`, `language`, `relation_custom_type_id`
- Answers: 200 `Paginated_PdfTemplateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [pdf-templates.md](pdf-templates.md)

### `POST /v1/workspace/{workspace}/settings/pdf-templates`

Create a PDF template

- Operation: `pdf_templates_create`
- Access: user token; permission `pdftemplate.create`
- Body: `CreatePdfTemplateRequest` as application/json
- Answers: 200 `Envelope_PdfTemplateCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [pdf-templates.md](pdf-templates.md)

### `GET /v1/workspace/{workspace}/settings/pdf-templates/available-fields/{domain}`

Fields and variables a template of a domain may use

- Operation: `pdf_templates_available_fields`
- Access: user token; permission `pdftemplate.view`
- Path: `domain`
- Answers: 200 `Envelope_AvailableFields`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/settings/pdf-templates/{template}`

Get a PDF template

- Operation: `pdf_templates_get`
- Access: user token; permission `pdftemplate.view`
- Path: `template`
- Answers: 200 `Envelope_PdfTemplateResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/settings/pdf-templates/{template}`

Update a PDF template

- Operation: `pdf_templates_update`
- Access: user token; permission `pdftemplate.update`
- Path: `template`
- Body: `UpdatePdfTemplateRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/settings/pdf-templates/{template}`

Delete a PDF template

- Operation: `pdf_templates_delete`
- Access: user token; permission `pdftemplate.delete`
- Path: `template`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/settings/pdf-templates/{template}/preview`

Render a sample PDF of the template

- Operation: `pdf_templates_preview`
- Access: user token; permission `pdftemplate.view`
- Path: `template`
- Answers: 200 `Envelope_FileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## permissions

### `GET /v1/workspace/{workspace}/permissions`

List every permission name

- Operation: `permissions_catalog`
- Access: user token
- Answers: 200 `Envelope_CatalogResponse`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [permissions.md](permissions.md)

## price-corrections

### `GET /v1/workspace/{workspace}/products/price-corrections`

List price corrections

- Operation: `price_corrections_list`
- Access: user token; permission `pricecorrection.list`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [price-corrections.md](price-corrections.md)

### `POST /v1/workspace/{workspace}/products/price-corrections`

Create a price correction

- Operation: `price_corrections_create`
- Access: user token; permission `pricecorrection.create`
- Body: `PriceCorrectionRequest` as application/json
- Answers: 201 `Envelope_CorrectionCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [price-corrections.md](price-corrections.md)

### `GET /v1/workspace/{workspace}/products/price-corrections/{correction}`

Get a price correction

- Operation: `price_corrections_get`
- Access: user token; permission `pricecorrection.view`
- Path: `correction`
- Answers: 200 `Envelope_CorrectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/price-corrections/{correction}`

Update a price correction (send only changed fields)

- Operation: `price_corrections_update`
- Access: user token; permission `pricecorrection.update`
- Path: `correction`
- Body: `PriceCorrectionRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/products/price-corrections/{correction}`

Delete a price correction

- Operation: `price_corrections_delete`
- Access: user token; permission `pricecorrection.delete`
- Path: `correction`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## pricing

### `POST /v1/workspace/{workspace}/calculate-items`

Price item lines (totals, VAT, discounts)

- Operation: `pricing_calculate_items`
- Access: user token
- Body: `CalculateRequest` as application/json
- Answers: 200 `Envelope_SummaryResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [pricing.md](pricing.md), [tax-profiles.md](tax-profiles.md)

### `POST /v1/workspace/{workspace}/calculate-marge`

Margin of item lines

- Operation: `pricing_calculate_marge`
- Access: user token; permission `accounting.read`
- Body: `CalculateRequest` as application/json
- Answers: 200 `Envelope_MarginResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [pricing.md](pricing.md)

## product-brands

### `GET /v1/workspace/{workspace}/erp/product-brands`

List brands

- Operation: `product_brands_list`
- Access: user token; permission `productbrand.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_BrandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `POST /v1/workspace/{workspace}/erp/product-brands`

Create a brand

- Operation: `product_brands_create`
- Access: user token; permission `productbrand.create`
- Body: `ProductBrandRequest` as application/json
- Answers: 201 `Envelope_BrandCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `GET /v1/workspace/{workspace}/erp/product-brands/{brand}`

Get a brand

- Operation: `product_brands_get`
- Access: user token; permission `productbrand.get`
- Path: `brand`
- Answers: 200 `Envelope_BrandResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/erp/product-brands/{brand}`

Update a brand (send only changed fields)

- Operation: `product_brands_update`
- Access: user token; permission `productbrand.update`
- Path: `brand`
- Body: `ProductBrandRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/product-brands/{brand}`

Delete a brand

- Operation: `product_brands_delete`
- Access: user token; permission `productbrand.delete`
- Path: `brand`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## product-bulk

### `GET /v1/workspace/{workspace}/product-bulk-runs`



- Operation: `product_bulk_runs_list`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Query: `after`, `page_size`, `status`, `q`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [product-bulk-runs.md](product-bulk-runs.md)

### `POST /v1/workspace/{workspace}/product-bulk-runs`



- Operation: `product_bulk_runs_create`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Body: `ProductBulkCreateInput` as application/json
- Answers: 201 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [product-bulk-runs.md](product-bulk-runs.md)

### `GET /v1/workspace/{workspace}/product-bulk-runs/mappings`



- Operation: `product_bulk_mappings_get`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/mappings`



- Operation: `product_bulk_mappings_save`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Body: `ProductBulkSavedMappingInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/settings`



- Operation: `product_bulk_settings_get`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/settings`



- Operation: `product_bulk_settings_set`
- Access: user token; permission `workspace_admin`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Body: `ProductBulkSettingsInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/template`



- Operation: `product_bulk_template`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/{run}`



- Operation: `product_bulk_runs_get`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/approve`



- Operation: `product_bulk_runs_approve`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkApproveInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/cancel`



- Operation: `product_bulk_runs_cancel`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/product-bulk-runs/{run}/mapping`



- Operation: `product_bulk_runs_mapping`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkMappingInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/remainder`



- Operation: `product_bulk_runs_remainder`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/{run}/report`



- Operation: `product_bulk_report`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Answers: 200, 400 `MessageBody`, 401 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/resume`



- Operation: `product_bulk_runs_resume`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkResumeInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/reviews`



- Operation: `product_bulk_runs_review`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkReviewInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/{run}/rows`



- Operation: `product_bulk_runs_rows`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Query: `after`, `page_size`, `status`, `q`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/product-bulk-runs/{run}/rows/{row}`



- Operation: `product_bulk_runs_row`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`, `row`
- Body: `ProductBulkRowInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/product-bulk-runs/{run}/rows/{row}/raw`



- Operation: `product_bulk_runs_raw`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`, `row`
- Query: `after`, `page_size`, `status`, `q`
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/sources`



- Operation: `product_bulk_runs_source`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkSourceUpload` as multipart/form-data
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/product-bulk-runs/{run}/stage`



- Operation: `product_bulk_runs_stage`
- Access: user token; permission `product.list` and `product.view`
- Rule: Run creator or workspace administrator; live product grants checked for each approved operation; AI cannot approve run scopes
- Path: `run`
- Body: `ProductBulkStageInput` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## product-categories

### `GET /v1/workspace/{workspace}/erp/product-categories`

List categories

- Operation: `product_categories_list`
- Access: user token; permission `productcategory.list`
- Query: `q`, `page`, `page_size`, `parent_id`, `root_only`
- Answers: 200 `Paginated_CategoryResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [products.md](products.md)

### `POST /v1/workspace/{workspace}/erp/product-categories`

Create a category

- Operation: `product_categories_create`
- Access: user token; permission `productcategory.create`
- Body: `ProductCategoryRequest` as application/json
- Answers: 201 `Envelope_CategoryCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [products.md](products.md)

### `GET /v1/workspace/{workspace}/erp/product-categories/{category}`

Get a category

- Operation: `product_categories_get`
- Access: user token; permission `productcategory.get`
- Path: `category`
- Answers: 200 `Envelope_CategoryResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/erp/product-categories/{category}`

Update a category (send only changed fields)

- Operation: `product_categories_update`
- Access: user token; permission `productcategory.update`
- Path: `category`
- Body: `ProductCategoryRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/product-categories/{category}`

Delete a category

- Operation: `product_categories_delete`
- Access: user token; permission `productcategory.delete`
- Path: `category`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## product-fields

### `GET /v1/workspace/{workspace}/product-fields`



- Operation: `product_fields_list`
- Access: user token; permission one of `product.list`, `product.view`
- Query: `status`
- Answers: 200 `Envelope_Vec_FieldDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [product-fields.md](product-fields.md)

### `POST /v1/workspace/{workspace}/product-fields`



- Operation: `product_fields_create`
- Access: user token; permission `workspace_admin`
- Body: `DefinitionRequest` as application/json
- Answers: 201 `Envelope_FieldDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [product-fields.md](product-fields.md)

### `GET /v1/workspace/{workspace}/product-fields/{field}`



- Operation: `product_fields_get`
- Access: user token; permission one of `product.list`, `product.view`
- Path: `field`
- Answers: 200 `Envelope_FieldDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PATCH /v1/workspace/{workspace}/product-fields/{field}`



- Operation: `product_fields_update`
- Access: user token; permission `workspace_admin`
- Path: `field`
- Body: `DefinitionRequest` as application/json
- Answers: 200 `Envelope_FieldDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/product-fields/{field}`



- Operation: `product_fields_archive`
- Access: user token; permission `workspace_admin`
- Path: `field`
- Answers: 200 `Envelope_FieldDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## product-variants

### `GET /v1/workspace/{workspace}/products/{product}/variants`

List a product's variants

- Operation: `product_variants_list`
- Access: user token; permission `product.view`
- Path: `product`
- Answers: 200 `VariantList`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `POST /v1/workspace/{workspace}/products/{product}/variants`

Create a variant

- Operation: `product_variants_create`
- Access: user token; permission `product.create`
- Path: `product`
- Body: `ProductVariantRequest` as application/json
- Answers: 201 `Envelope_VariantCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `POST /v1/workspace/{workspace}/products/{product}/variants/generate`

Generate variants from option types

- Operation: `product_variants_generate`
- Access: user token; permission `product.create`
- Path: `product`
- Body: `GenerateVariantsRequest` as application/json
- Answers: 201 `GeneratedVariants`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/{product}/variants/{variant}`

Get a variant

- Operation: `product_variants_get`
- Access: user token; permission `product.view`
- Path: `product`, `variant`
- Answers: 200 `Envelope_ProductVariantResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/products/{product}/variants/{variant}`

Update a variant (send only changed fields)

- Operation: `product_variants_update`
- Access: user token; permission `product.update`
- Path: `product`, `variant`
- Body: `UpdateProductVariantRequest` as application/json
- Answers: 200 `Envelope_ProductVariantResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/products/{product}/variants/{variant}`

Delete a variant

- Operation: `product_variants_delete`
- Access: user token; permission `product.delete`
- Path: `product`, `variant`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## products

### `GET /v1/workspace/{workspace}/products`

List products

- Operation: `products_list`
- Access: user token; permission `product.list`
- Query: `custom_filters`, `q`, `search`, `status`, `page`, `page_size`, `per_page`, `limit`, `supplier_id`, `supplier_relation_id`, `category_id`, `ean13`, `exclude_ids`, `warehouse_id`, `available_lte`
- Answers: 200 `Paginated_ProductResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md), [discounts.md](discounts.md)

### `POST /v1/workspace/{workspace}/products`

Create a product

- Operation: `products_create`
- Access: user token; permission `product.create`
- Body: `ProductRequest` as application/json
- Answers: 201 `Envelope_ProductCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md), [discounts.md](discounts.md)

### `POST /v1/workspace/{workspace}/products/search`

Find one product by barcode, EAN or id

- Operation: `products_search`
- Access: user token; permission `product.list`
- Body: `ProductSearchRequest` as application/json
- Answers: 200 `Envelope_ProductResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/{product}`

Get a product

- Operation: `products_get`
- Access: user token; permission `product.view`
- Path: `product`
- Query: `warehouse_id`
- Answers: 200 `Envelope_ProductResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/products/{product}`

Update a product (send only changed fields)

- Operation: `products_update`
- Access: user token; permission `product.update`
- Path: `product`
- Body: `ProductRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [mcp.md](mcp.md)

### `DELETE /v1/workspace/{workspace}/products/{product}`

Delete a product

- Operation: `products_delete`
- Access: user token; permission `product.delete`
- Path: `product`
- Answers: 200 `Envelope_MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [invoices.md](invoices.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/products/{product}/duplicate`

Copy a product An exact copy; takes no changes.

- Operation: `products_duplicate`
- Access: user token; permission `product.duplicate`
- Path: `product`
- Answers: 201 `Envelope_ProductCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/{product}/images`

A product's images, in order

- Operation: `products_images_list`
- Access: user token
- Path: `product`
- Answers: 200 `Envelope_Vec_ProductImageResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `PUT /v1/workspace/{workspace}/products/{product}/images`

Replace a product's images

- Operation: `products_images_replace`
- Access: user token; permission `product.update`
- Rule: Nonempty images additionally require file.get; product/variant/file workspace checks
- Path: `product`
- Body: `ReplaceImagesRequest` as application/json
- Answers: 200 `Envelope_Vec_ProductImageResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [products.md](products.md)

### `GET /v1/workspace/{workspace}/products/{product}/linked-products`

List linked products

- Operation: `products_linked_products`
- Access: user token; permission `product.view`
- Path: `product`
- Answers: 200 `Envelope_LinkedProducts`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/{product}/price-history`

List a product's price changes

- Operation: `products_price_history`
- Access: user token; permission `product.view`
- Path: `product`
- Query: `page`, `per_page`
- Answers: 200 `Paginated_ProductPriceHistoryRow`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/products/{product}/sale-statics`

Get a product's sales figures

- Operation: `products_sale_statics`
- Access: user token; permission `product.view`
- Path: `product`
- Answers: 200 `Envelope_SaleStatics`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/products/{product}/sync-product-stock-locations-from-external-service`

Sync stock locations from an external service (no-op)

- Operation: `products_sync_external`
- Access: user token; permission `product.view`
- Path: `product`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/sales/top-products`

Best-selling products in a period (best sellers, top products) Products ranked per currency by the line totals incl VAT of orders sold in `[from, to)` (same sold rule as `orders_sales_summary`), with units, lines and orders.

- Operation: `products_top_sellers`
- Access: user token; permission `order.list`
- Query: `from` (required), `to` (required), `source`, `limit`, `by`, `product_id`, `variant_id`
- Answers: 200 `Envelope_TopProducts`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [analytics.md](analytics.md), [mcp.md](mcp.md)

## purchase-cost-adjustments

### `GET /v1/workspace/{workspace}/purchase-cost-adjustments`

List purchase cost adjustments

- Operation: `purchase_cost_adjustments_list`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`, `supplier_id`, `bill_id`
- Answers: 200 `Paginated_CostAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/purchase-cost-adjustments`

Draft a split of a bill's pending purchase cost variance

- Operation: `purchase_cost_adjustments_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_CostAdjustmentPayload` as application/json
- Answers: 201 `Envelope_CostAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/purchase-cost-adjustments/{adjustment}`

Read a purchase cost adjustment

- Operation: `purchase_cost_adjustments_get`
- Access: user token; permission `accounting.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `adjustment`
- Answers: 200 `Envelope_CostAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/purchase-cost-adjustments/{adjustment}/post`

Post a reviewed cost adjustment

- Operation: `purchase_cost_adjustments_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `adjustment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReviewedPayload` as application/json
- Answers: 200 `Envelope_CostAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/purchase-cost-adjustments/{adjustment}/post/review`

Preview posting a cost adjustment (no writes)

- Operation: `purchase_cost_adjustments_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `adjustment`
- Answers: 200 `Envelope_CostAdjustmentReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/purchase-cost-adjustments/{adjustment}/reverse`

Reverse a cost adjustment nothing depends on

- Operation: `purchase_cost_adjustments_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `adjustment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_PayablesReversePayload` as application/json
- Answers: 200 `Envelope_CostAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/purchase-cost-adjustments/{adjustment}/reverse/review`

Preview reversing a cost adjustment (no writes)

- Operation: `purchase_cost_adjustments_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `adjustment`
- Body: `ReverseBody` as application/json
- Answers: 200 `Envelope_ReverseReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## purchase-orders

### `GET /v1/workspace/{workspace}/purchase-orders`

List purchase orders

- Operation: `purchase_orders_list`
- Access: user token; permission `purchaseorder.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `state`, `supplier_id`, `page`, `page_size`
- Answers: 200 `Paginated_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders`

Create a draft purchase order

- Operation: `purchase_orders_create`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.create`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_OrderPayload` as application/json
- Answers: 201 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [purchasing.md](purchasing.md)

### `GET /v1/workspace/{workspace}/purchase-orders/{order}`

Read a purchase order

- Operation: `purchase_orders_get`
- Access: user token; permission `purchaseorder.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Answers: 200 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [purchasing.md](purchasing.md)

### `PATCH /v1/workspace/{workspace}/purchase-orders/{order}`

Replace a draft's fields and lines

- Operation: `purchase_orders_update`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.update`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Action_OrderPayload` as application/json
- Answers: 200 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [mcp.md](mcp.md), [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/cancel`

Cancel an order nothing was received on

- Operation: `purchase_orders_cancel`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.cancel`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CancelPayload` as application/json
- Answers: 200 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/close-lines`

Close open remainders

- Operation: `purchase_orders_close_lines`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.close`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CloseLinesPayload` as application/json
- Answers: 200 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/confirm`

Confirm a reviewed draft

- Operation: `purchase_orders_confirm`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.confirm`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ConfirmPayload` as application/json
- Answers: 200 `Envelope_PurchaseOrderResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/confirm/review`

Preview confirming a draft (no writes)

- Operation: `purchase_orders_confirm_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Answers: 200 `Envelope_ConfirmReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `GET /v1/workspace/{workspace}/purchase-orders/{order}/events`

An order's history, newest first

- Operation: `purchase_orders_events`
- Access: user token; permission `purchaseorder.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Answers: 200 `Envelope_Vec_PurchaseOrderEvent`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

## purchase-receipts

### `GET /v1/workspace/{workspace}/purchase-orders/{order}/receipts`

List an order's receipts

- Operation: `purchase_receipts_list`
- Access: user token; permission `purchaseorder.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_PurchaseReceiptResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/receipts`

Accept goods against open order lines (no stock yet)

- Operation: `purchase_receipts_create`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.receive`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Create_ReceiptPayload` as application/json
- Answers: 201 `Envelope_PurchaseReceiptResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `GET /v1/workspace/{workspace}/purchase-orders/{order}/receipts/{receipt}`

Read a receipt

- Operation: `purchase_receipts_get`
- Access: user token; permission `purchaseorder.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `receipt`
- Answers: 200 `Envelope_PurchaseReceiptResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/receipts/{receipt}/book`

Book receipt lines into valued stock

- Operation: `purchase_receipts_book`
- Access: user token; permission `purchaseorder.list` and `purchaseorder.book`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `order`, `receipt`
- Headers: `Idempotency-Key` (required)
- Body: `Action_BookPayload` as application/json
- Answers: 200 `Envelope_PurchaseReceiptResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

### `POST /v1/workspace/{workspace}/purchase-orders/{order}/receipts/{receipt}/book/review`

Preview booking receipt lines (no writes)

- Operation: `purchase_receipts_book_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `receipt`
- Body: `BookReviewBody` as application/json
- Answers: 200 `Envelope_BookReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchasing.md](purchasing.md)

## purchase-returns

### `GET /v1/workspace/{workspace}/purchase-returns`

List purchase returns

- Operation: `purchase_returns_list`
- Access: user token; permission `purchasereturn.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`, `supplier_id`
- Answers: 200 `Paginated_PurchaseReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/purchase-returns`

Create a draft purchase return

- Operation: `purchase_returns_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_ReturnPayload` as application/json
- Answers: 201 `Envelope_PurchaseReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/purchase-returns/candidates`

Returnable quantities of one booked receipt

- Operation: `purchase_returns_candidates`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `receipt_id` (required)
- Answers: 200 `Envelope_ReturnCandidates`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/purchase-returns/{return}`

Read a purchase return

- Operation: `purchase_returns_get`
- Access: user token; permission `purchasereturn.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Answers: 200 `Envelope_PurchaseReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/purchase-returns/{return}/post`

Post a reviewed return (goods out at current average)

- Operation: `purchase_returns_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReviewedPayload` as application/json
- Answers: 200 `Envelope_PurchaseReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/purchase-returns/{return}/post/review`

Preview posting a draft return (no writes)

- Operation: `purchase_returns_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Answers: 200 `Envelope_ReturnPostReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/purchase-returns/{return}/reverse`

Reverse a posted return (goods back, credit closed)

- Operation: `purchase_returns_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReturnReverseBody` as application/json
- Answers: 200 `Envelope_PurchaseReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/purchase-returns/{return}/reverse/review`

Preview reversing a posted return (no writes)

- Operation: `purchase_returns_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Body: `ReturnReverseBody` as application/json
- Answers: 200 `Envelope_ReverseReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## purchase-units

### `GET /v1/workspace/{workspace}/products/{product}/purchase-units`

List a product's purchase units Supplier units with their exact ratio to the product's unit, ordered by code (at most 50).

- Operation: `purchase_units_list`
- Access: user token; permission `product.view`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `product`
- Answers: 200 `Envelope_Vec_PurchaseUnitResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchase-units.md](purchase-units.md)

### `POST /v1/workspace/{workspace}/products/{product}/purchase-units`

Add a purchase unit Requires `Idempotency-Key`.

- Operation: `purchase_units_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `product`
- Body: `CreatePurchaseUnitRequest` as application/json
- Answers: 200 `Envelope_PurchaseUnitResource`, 201 `Envelope_PurchaseUnitResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [purchase-units.md](purchase-units.md)

### `PATCH /v1/workspace/{workspace}/products/{product}/purchase-units/{unit}`

Turn a purchase unit on or off Requires `Idempotency-Key`.

- Operation: `purchase_units_update`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `product`, `unit`
- Body: `UpdatePurchaseUnitRequest` as application/json
- Answers: 200 `Envelope_PurchaseUnitResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## relations

### `GET /v1/workspace/{workspace}/relations`

List relations

- Operation: `relations_list`
- Access: user token; permission `relation.list`
- Query: `q`, `page`, `limit`, `suppliers`, `include_advice`, `last_name`, `zipcode`, `company_name`
- Answers: 200 `Paginated_RelationIndexResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/relations`

Create a relation

- Operation: `relations_create`
- Access: user token; permission `relation.create`
- Body: `RelationInput` as application/json
- Answers: 201 `Envelope_RelationCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/relations/{relation}`

Get a relation

- Operation: `relations_get`
- Access: user token
- Path: `relation`
- Query: `slim`, `include_unpaid_invoices`
- Answers: 200 `Envelope_RelationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md), [invoices.md](invoices.md)

### `POST /v1/workspace/{workspace}/relations/{relation}`

Update a relation (`type` and `relation_type_id` always required)

- Operation: `relations_update`
- Access: user token; permission `relation.update`
- Path: `relation`
- Body: `RelationPatchInput` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md), [invoices.md](invoices.md)

### `DELETE /v1/workspace/{workspace}/relations/{relation}`

Delete a relation

- Operation: `relations_delete`
- Access: user token; permission `relation.delete`
- Path: `relation`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md), [invoices.md](invoices.md)

### `GET /v1/workspace/{workspace}/relations/{relation}/financial-summary`

Get a relation's financial summary

- Operation: `relations_financial_summary`
- Access: user token
- Path: `relation`
- Query: `lite`
- Answers: 200 `Envelope_FinancialSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [relations.md](relations.md)

## reports-cross

### `GET /v1/workspace/{workspace}/reports/cross/definitions`

List cross-ERP report definitions

- Operation: `reports_cross_definitions_list`
- Access: user token; permission `integration.view`
- Rule: Internal: list of report definitions; native Office use only
- Answers: 200 `Envelope_Vec_ReportDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md)

### `POST /v1/workspace/{workspace}/reports/cross/definitions`

Save a cross-ERP report definition

- Operation: `reports_cross_definitions_create`
- Access: user token; permission `integration.view`
- Body: `DefinitionCreateRequest` as application/json
- Answers: 201 `Envelope_DefinitionCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md)

### `POST /v1/workspace/{workspace}/reports/cross/runs`

Start a cross-ERP report run Queues one read of Odoo and NetSuite and a join; read-only on both sides.

- Operation: `reports_cross_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `RunCreateRequest` as application/json
- Answers: 202 `Envelope_RunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md)

### `GET /v1/workspace/{workspace}/reports/cross/runs/{run}`

Get a cross-ERP report run Totals are summed per currency and match state at read time.

- Operation: `reports_cross_runs_get`
- Access: user token; permission `integration.view`
- Path: `run`
- Query: `match_state`, `page`, `page_size`
- Answers: 200 `Envelope_ReportRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md)

### `GET /v1/workspace/{workspace}/reports/cross/templates`

List cross-ERP report templates

- Operation: `reports_cross_templates_list`
- Access: user token; permission `integration.view`
- Answers: 200 `Envelope_Vec_ReportTemplate`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [cross_reports.md](cross_reports.md)

## review-cases

### `GET /v1/workspace/{workspace}/review-cases`

List review cases Access review cases (`wf19_access_review`) show only to callers with `integration.manage`.

- Operation: `review_cases_list`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Query: `workflow_key`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_ReviewCase`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [bank-changes.md](bank-changes.md), [intercompany.md](intercompany.md)

### `GET /v1/workspace/{workspace}/review-cases/{case}`

Get one review case

- Operation: `review_cases_get`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Path: `case`
- Answers: 200 `Envelope_ReviewCase`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [bank-changes.md](bank-changes.md), [matching.md](matching.md)

### `POST /v1/workspace/{workspace}/review-cases/{case}/callbacks`

Record a call-back on a bank-detail change case WF-18 cases only.

- Operation: `review_cases_callbacks_create`
- Access: user token; permission `integration.reconcile`
- Rule: Internal: Office bank-change screen; WF-18 cases only, open only, append-only
- Path: `case`
- Headers: `Idempotency-Key`
- Body: `CallbackInput` as application/json
- Answers: 201 `Envelope_CallbackCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [bank-changes.md](bank-changes.md)

### `POST /v1/workspace/{workspace}/review-cases/{case}/decide`

Accept a variance or request a correction Refused with `snapshot_stale` when the source record changed after the check the person saw, or cannot be read now.

- Operation: `review_cases_decide`
- Access: user token; permission `integration.reconcile`
- Rule: integration.reconcile; 409 snapshot_stale when the source changed after the check the person saw; 409 when already decided
- Path: `case`
- Headers: `Idempotency-Key`
- Body: `CaseDecideRequest` as application/json
- Answers: 200 `Envelope_ReviewCase`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [bank-changes.md](bank-changes.md), [matching.md](matching.md)

## sales-groups

### `GET /v1/workspace/{workspace}/settings/sales-groups`

List sales groups

- Operation: `sales_groups_list`
- Access: user token; permission `salesgroup.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_SalesGroupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/settings/sales-groups`

Create a sales group

- Operation: `sales_groups_create`
- Access: user token; permission `salesgroup.create`
- Body: `CreateSalesGroupRequest` as application/json
- Answers: 201 `Envelope_SalesGroupCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/settings/sales-groups/{sales_group}`

Get a sales group

- Operation: `sales_groups_get`
- Access: user token; permission `salesgroup.get`
- Path: `sales_group`
- Answers: 200 `Envelope_SalesGroupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/settings/sales-groups/{sales_group}`

Update a sales group (`name` always required)

- Operation: `sales_groups_update`
- Access: user token; permission `salesgroup.update`
- Path: `sales_group`
- Body: `UpdateSalesGroupRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/settings/sales-groups/{sales_group}`

Delete a sales group

- Operation: `sales_groups_delete`
- Access: user token; permission `salesgroup.delete`
- Path: `sales_group`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## sales-return-restocks

### `POST /v1/workspace/{workspace}/sales-returns/{return}/restocks/{restock}/reverse`

Undo a restock (physical only)

- Operation: `sales_return_restocks_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`, `restock`
- Headers: `Idempotency-Key` (required)
- Body: `Action_RestockReversePayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/restocks/{restock}/reverse/review`

Preview undoing a restock (no writes)

- Operation: `sales_return_restocks_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`, `restock`
- Answers: 200 `Envelope_ActionReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

## sales-returns

### `GET /v1/workspace/{workspace}/sales-returns`

List customer returns

- Operation: `sales_returns_list`
- Access: user token; permission `salesreturn.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/sales-returns`

Draft a customer credit (reserves capacity only)

- Operation: `sales_returns_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_ReturnCreatePayload` as application/json
- Answers: 201 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/sales-returns/candidates`

Creditable quantities of one order's recognised sales

- Operation: `sales_returns_candidates`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `order_id` (required)
- Answers: 200 `Envelope_SalesReturnCandidates`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `GET /v1/workspace/{workspace}/sales-returns/{return}`

Read a customer return

- Operation: `sales_returns_get`
- Access: user token; permission `salesreturn.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md), [mcp.md](mcp.md)

### `PATCH /v1/workspace/{workspace}/sales-returns/{return}`

Replace a draft's date, reason and lines

- Operation: `sales_returns_update`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReturnUpdatePayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/cancel`

Cancel a draft

- Operation: `sales_returns_cancel`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CancelPayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/post`

Post a reviewed draft credit

- Operation: `sales_returns_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_FingerprintPayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/post/review`

Preview posting a draft credit (no writes)

- Operation: `sales_returns_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Answers: 200 `Envelope_SalesReturnPostReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/restock`

Put credited goods back on stock (separate effect)

- Operation: `sales_returns_restock`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_RestockPayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/restock/review`

Preview a restock (no writes)

- Operation: `sales_returns_restock_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Body: `RestockReviewBody` as application/json
- Answers: 200 `Envelope_ActionReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/reverse`

Reverse a posted credit (financial only)

- Operation: `sales_returns_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Headers: `Idempotency-Key` (required)
- Body: `Action_SalesReturnReversePayload` as application/json
- Answers: 200 `Envelope_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

### `POST /v1/workspace/{workspace}/sales-returns/{return}/reverse/review`

Preview reversing a credit (no writes)

- Operation: `sales_returns_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `return`
- Body: `SalesReturnReverseReviewBody` as application/json
- Answers: 200 `Envelope_ActionReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [sales-returns.md](sales-returns.md)

## scheduled-reports

### `POST /v1/scheduled-reports/unsubscribe`

Stop a scheduled report from its mail link Pauses the one schedule whose mail carried `token` (`paused_reason` `unsubscribed`; a schedule already paused keeps its reason).

- Operation: `scheduled_reports_unsubscribe`
- Access: public
- Body: `UnsubscribeRequest` as application/json
- Answers: 200 `Envelope_Unsubscribed`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [scheduled_reports.md](scheduled_reports.md)

### `GET /v1/workspace/{workspace}/scheduled-reports`

My scheduled reports (recurring emails, schedules, weekly summaries; geplande rapporten; ripoti zilizopangwa) The caller's own scheduled reports in this workspace (at most 10), oldest first, with the next run, the last outcome and why one is paused.

- Operation: `scheduled_reports_list`
- Access: user token
- Rule: Caller's own schedules only (workspace_id and user_id); another member's or workspace's is 404
- Rule: Report permission (order.list, invoice.list, stock.list) checked on create and resume, and again on every run
- Answers: 200 `Envelope_Vec_ScheduledReport`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [scheduled_reports.md](scheduled_reports.md)

### `POST /v1/workspace/{workspace}/scheduled-reports`

Email me a report on a schedule (every day / Monday / month: sales summary, to-do, overdue invoices, low stock; elke maandag, wekelijks; kila Jumatatu, kila wiki) Mails one read-only report to the caller's own login email, around `hour` local time (workspace `general.timezone`, UTC when unset), every day, one ISO weekday (1 = Monday) or one day of the month (1-28).

- Operation: `scheduled_reports_create`
- Access: user token
- Rule: Caller's own schedules only (workspace_id and user_id); another member's or workspace's is 404
- Rule: Report permission (order.list, invoice.list, stock.list) checked on create and resume, and again on every run
- Body: `CreateScheduledReportRequest` as application/json
- Answers: 201 `Envelope_ScheduledReport`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [scheduled_reports.md](scheduled_reports.md)

### `POST /v1/workspace/{workspace}/scheduled-reports/{schedule}`

Pause or resume one of my scheduled reports (stop / restart the emails) `active: false` pauses (`paused_reason` `user`); `active: true` resumes from the next slot after now and rechecks the report's permission.

- Operation: `scheduled_reports_update`
- Access: user token
- Rule: Caller's own schedules only (workspace_id and user_id); another member's or workspace's is 404
- Rule: Report permission (order.list, invoice.list, stock.list) checked on create and resume, and again on every run
- Path: `schedule`
- Body: `UpdateScheduledReportRequest` as application/json
- Answers: 200 `Envelope_ScheduledReport`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [scheduled_reports.md](scheduled_reports.md)

### `DELETE /v1/workspace/{workspace}/scheduled-reports/{schedule}`

Delete one of my scheduled reports

- Operation: `scheduled_reports_delete`
- Access: user token
- Rule: Caller's own schedules only (workspace_id and user_id); another member's or workspace's is 404
- Rule: Report permission (order.list, invoice.list, stock.list) checked on create and resume, and again on every run
- Path: `schedule`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [scheduled_reports.md](scheduled_reports.md)

## search

### `GET /v1/workspace/{workspace}/quick-search`

Search products, orders, invoices, lots and relations at once Contains-match on `q` (any case; `%` and `_` literal): products by name, number, EAN-13 or barcode; orders by number or reference; lots by code or public code; relations by company name, alias or a contact's first or las

- Operation: `search_quick`
- Access: user token; permission `workspace.global-search`
- Query: `q` (required), `limit`
- Answers: 200 `Envelope_QuickResults`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [quick-search.md](quick-search.md)

### `GET /v1/workspace/{workspace}/searches`

Search one domain

- Operation: `search_search`
- Access: user token; permission `workspace.global-search`
- Query: `domain`, `q`, `page`, `page_size`, `can_be_selected`, `is_supplier`, `warehouse_id`
- Answers: 200 `Paginated_SearchRow`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [conventions.md](conventions.md), [products.md](products.md)

## settings

### `GET /v1/workspace/{workspace}/settings`

Read workspace settings (all, one section or one path)

- Operation: `settings_get`
- Access: user token; permission `setting.get`
- Query: `type`
- Answers: 200 `SettingsData`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [settings.md](settings.md), [globadyme.md](globadyme.md)

### `POST /v1/workspace/{workspace}/settings`

Save settings sections

- Operation: `settings_update`
- Access: user token; permission `setting.update`
- Body: `UpdateSettingsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [settings.md](settings.md), [globadyme.md](globadyme.md)

## shipment-methods

### `GET /v1/workspace/{workspace}/shipment-methods`

List shipment methods

- Operation: `shipment_methods_list`
- Access: user token; permission `shipmentmethod.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_ShipmentMethodResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/shipment-methods`

Create a shipment method

- Operation: `shipment_methods_create`
- Access: user token; permission `shipmentmethod.create`
- Body: `CreateShipmentMethodRequest` as application/json
- Answers: 201 `Envelope_ShipmentMethodCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/shipment-methods/{shipment_method}`

Get a shipment method

- Operation: `shipment_methods_get`
- Access: user token; permission `shipmentmethod.get`
- Path: `shipment_method`
- Answers: 200 `Envelope_ShipmentMethodResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/shipment-methods/{shipment_method}`

Update a shipment method

- Operation: `shipment_methods_update`
- Access: user token; permission `shipmentmethod.update`
- Path: `shipment_method`
- Body: `UpdateShipmentMethodRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/shipment-methods/{shipment_method}`

Delete a shipment method

- Operation: `shipment_methods_delete`
- Access: user token; permission `shipmentmethod.delete`
- Path: `shipment_method`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## shipments

### `GET /v1/workspace/{workspace}/orders/{order}/shipments`

List an order's shipments

- Operation: `shipments_list`
- Access: user token; permission `shipment.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments`

Plan a draft shipment (no stock moves)

- Operation: `shipments_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Create_ShipmentPayload` as application/json
- Answers: 201 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}`

Read a shipment

- Operation: `shipments_get`
- Access: user token; permission `shipment.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `PATCH /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}`

Replace a draft's lines and note

- Operation: `shipments_update`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ShipmentPayload` as application/json
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/cancel`

Cancel a draft

- Operation: `shipments_cancel`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CancelPayload` as application/json
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/invoice`

Draft an invoice billing a posted shipment

- Operation: `shipments_invoice`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ShipmentInvoicePayload` as application/json
- Answers: 201 `Envelope_ShipmentInvoiced`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/label`

Buy the label and post the shipment Buys once (never retried automatically).

- Operation: `shipments_buy_label`
- Access: user token; permission `shipment.post`
- Rule: Backend rechecks review_fingerprint and the shipment state; a stale quote is refused
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ShipmentLabelPayload` as application/json
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/label/void`

Void the label (refund the postage)

- Operation: `shipments_void_label`
- Access: user token; permission `shipment.cancel`
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CancelPayload` as application/json
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/post`

Post a reviewed draft

- Operation: `shipments_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ShipmentPostPayload` as application/json
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/post/review`

Preview posting a draft (no writes)

- Operation: `shipments_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `shipment`
- Body: `ShipmentPostReviewBody` as application/json
- Answers: 200 `Envelope_ShipmentPostReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipments.md](shipments.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipments/{shipment}/tracking/refresh`

Re-fetch a shipment's tracking now

- Operation: `shipments_refresh_tracking`
- Access: user token; permission `shipment.get`
- Path: `order`, `shipment`
- Answers: 200 `Envelope_ShipmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

## shipping

### `POST /v1/shipping/webhooks/{provider}/{workspace}`

Carrier tracking event EasyPost signs with `X-Hmac-Signature` (HMAC-SHA256 of the raw body, workspace webhook secret); the v2 headers are checked when present.

- Operation: `shipping_webhook`
- Access: public
- Path: `provider`
- Body: inline as application/json
- Answers: 200, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

### `POST /v1/workspace/{workspace}/orders/{order}/shipping/quote`

Quote carrier rates for an order's draft shipment

- Operation: `shipping_quote`
- Access: user token; permission `shipment.create`
- Rule: Plans a draft shipment and stores rates only; the buy is a separate reviewed call
- Path: `order`
- Body: `ShippingQuotePayload` as application/json
- Answers: 200 `Envelope_ShippingQuote`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

## special-offers

### `GET /v1/workspace/{workspace}/erp/products/{product}/special-offers`

List special offers of a product

- Operation: `special_offers_list`
- Access: user token; permission `specialoffer.list`
- Path: `product`
- Query: `page`, `page_size`, `discount_rule_type`
- Answers: 200 `Paginated_SpecialOfferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [special-offers.md](special-offers.md)

### `POST /v1/workspace/{workspace}/erp/products/{product}/special-offers`

Create a special offer

- Operation: `special_offers_create`
- Access: user token; permission `specialoffer.create`
- Path: `product`
- Body: `SpecialOfferRequest` as application/json
- Answers: 201 `Envelope_OfferCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [special-offers.md](special-offers.md)

### `GET /v1/workspace/{workspace}/erp/products/{product}/special-offers/{offer}`

Get a special offer

- Operation: `special_offers_get`
- Access: user token; permission `specialoffer.view`
- Path: `product`, `offer`
- Answers: 200 `Envelope_SpecialOfferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/erp/products/{product}/special-offers/{offer}`

Update a special offer (send only changed fields)

- Operation: `special_offers_update`
- Access: user token; permission `specialoffer.update`
- Path: `product`, `offer`
- Body: `SpecialOfferRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/products/{product}/special-offers/{offer}`

Delete a special offer

- Operation: `special_offers_delete`
- Access: user token; permission `specialoffer.delete`
- Path: `product`, `offer`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/erp/special-offers`

List every special offer

- Operation: `special_offers_list_all`
- Access: user token; permission `specialoffer.list`
- Query: `page`, `page_size`, `discount_rule_type`
- Answers: 200 `Paginated_SpecialOfferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [special-offers.md](special-offers.md)

### `POST /v1/workspace/{workspace}/erp/special-offers`

Create a special offer (rule or product)

- Operation: `special_offers_create_all`
- Access: user token; permission `specialoffer.create`
- Body: `SpecialOfferRequest` as application/json
- Answers: 201 `Envelope_OfferCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [special-offers.md](special-offers.md)

### `GET /v1/workspace/{workspace}/erp/special-offers/{offer}`

Get a special offer

- Operation: `special_offers_get_all`
- Access: user token; permission `specialoffer.view`
- Path: `offer`
- Answers: 200 `Envelope_SpecialOfferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/erp/special-offers/{offer}`

Update a special offer (send only changed fields)

- Operation: `special_offers_update_all`
- Access: user token; permission `specialoffer.update`
- Path: `offer`
- Body: `SpecialOfferRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/special-offers/{offer}`

Delete a special offer

- Operation: `special_offers_delete_all`
- Access: user token; permission `specialoffer.delete`
- Path: `offer`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## stock

### `GET /v1/workspace/{workspace}/products/stocks`

List stock rows

- Operation: `stock_list`
- Access: user token; permission `stock.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_StockResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md), [lots.md](lots.md)

### `GET /v1/workspace/{workspace}/products/stocks/negative`

List store stock below zero

- Operation: `stock_negative`
- Access: user token; permission `stock.list`
- Query: `q`, `page`, `page_size`
- Answers: 200 `Paginated_StockResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/products/{product}/configured-bins`

List bins holding the product, by warehouse

- Operation: `stock_configured_bins`
- Access: user token; permission `stock.list`
- Path: `product`
- Answers: 200 `Envelope_Vec_ConfiguredBins`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `POST /v1/workspace/{workspace}/products/{product}/move-stock-between-bins`

Move stock between bins

- Operation: `stock_move_between_bins`
- Access: user token; permission `stock.move`
- Path: `product`
- Body: `MoveStockRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `POST /v1/workspace/{workspace}/products/{product}/set-stock-levels`

Set stock levels per warehouse

- Operation: `stock_set_levels`
- Access: user token; permission `stock.set_stock_levels`
- Path: `product`
- Body: `SetStockLevelsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `POST /v1/workspace/{workspace}/products/{product}/set-stock-requirements`

Set minimum and maximum stock per warehouse

- Operation: `stock_set_requirements`
- Access: user token; permission `stock.set_stock_requirements`
- Path: `product`
- Body: `SetStockRequirementsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `GET /v1/workspace/{workspace}/products/{product}/stock-movements`

List a product's stock movements

- Operation: `stock_movements`
- Access: user token; permission `stock.list`
- Path: `product`
- Query: `warehouse_id`, `shelf_id`, `bin_id`, `type`, `page`, `per_page`
- Answers: 200 `Paginated_StockMovement`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md), [mcp.md](mcp.md)

### `GET /v1/workspace/{workspace}/products/{product}/stock-with-bins`

List a product's stock with bin paths

- Operation: `stock_with_bins`
- Access: user token; permission `stock.list`
- Path: `product`
- Answers: 200 `Envelope_Vec_StockWithBins`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md), [mcp.md](mcp.md)

### `POST /v1/workspace/{workspace}/products/{product}/stocks`

Add to or take from stock

- Operation: `stock_mutate`
- Access: user token; permission `stock.mutate`
- Path: `product`
- Headers: `Idempotency-Key`
- Body: `MutateStockRequest` as application/json
- Answers: 200 `StockMutated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `DELETE /v1/workspace/{workspace}/products/{product}/stocks`

Delete an empty stock row

- Operation: `stock_delete`
- Access: user token; permission `stock.set_stock_levels`
- Path: `product`
- Query: `warehouse_id` (required), `bin_id`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `POST /v1/workspace/{workspace}/products/{product}/transfer-stock`

Move stock from one warehouse to another Takes the quantity from one warehouse and adds it to another warehouse of the same workspace in one transaction, keeping the lot.

- Operation: `stock_transfer`
- Access: user token; permission `stock.move`
- Path: `product`
- Headers: `Idempotency-Key`
- Body: `TransferStockRequest` as application/json
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

## stocktakes

### `GET /v1/workspace/{workspace}/stocktakes`

List stocktakes

- Operation: `stocktakes_list`
- Access: user token; permission `stocktake.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `POST /v1/workspace/{workspace}/stocktakes`

Create a draft stocktake for a warehouse

- Operation: `stocktakes_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_CreatePayload` as application/json
- Answers: 201 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `GET /v1/workspace/{workspace}/stocktakes/{stocktake}`

Read a stocktake with its lines

- Operation: `stocktakes_get`
- Access: user token; permission `stocktake.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Answers: 200 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `POST /v1/workspace/{workspace}/stocktakes/{stocktake}/cancel`

Cancel; keep the count and end the pause

- Operation: `stocktakes_cancel`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Headers: `Idempotency-Key` (required)
- Body: `Action_StocktakeCancelPayload` as application/json
- Answers: 200 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `PUT /v1/workspace/{workspace}/stocktakes/{stocktake}/counts`

Store counted quantities

- Operation: `stocktakes_count`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Headers: `Idempotency-Key` (required)
- Body: `Action_CountPayload` as application/json
- Answers: 200 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `POST /v1/workspace/{workspace}/stocktakes/{stocktake}/post`

Book the reviewed count and end the pause

- Operation: `stocktakes_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Headers: `Idempotency-Key` (required)
- Body: `Action_StocktakePostPayload` as application/json
- Answers: 200 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `POST /v1/workspace/{workspace}/stocktakes/{stocktake}/post/review`

Preview posting the count (no writes)

- Operation: `stocktakes_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Body: `PostReviewBody` as application/json
- Answers: 200 `Envelope_PostReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

### `POST /v1/workspace/{workspace}/stocktakes/{stocktake}/start`

Pause the warehouse and freeze its stock

- Operation: `stocktakes_start`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `stocktake`
- Headers: `Idempotency-Key` (required)
- Body: `Action_StartPayload` as application/json
- Answers: 200 `Envelope_StocktakeResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stocktakes.md](stocktakes.md)

## storage-locations

### `POST /v1/workspace/{workspace}/erp/storage-locations`

Attach a storage location to a record

- Operation: `storage_locations_create`
- Access: user token; permission `warehouse.update`
- Body: `StorageLocationRequest` as application/json
- Answers: 201 `Envelope_PlaceCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock.md](stock.md)

### `GET /v1/workspace/{workspace}/erp/storage-locations/{domain}/{parent}`

List a record's storage locations

- Operation: `storage_locations_list`
- Access: user token; permission `warehouse.get`
- Path: `domain`, `parent`
- Answers: 200 `PlaceList`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/storage-locations/{id}`

Delete a storage location

- Operation: `storage_locations_delete`
- Access: user token; permission `warehouse.update`
- Path: `id`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## storefront

### `GET /v1/storefront/categories`

List categories with sellable products

- Operation: `storefront_categories_list`
- Access: app key
- Rule: AppKey::require catalog:read; categories and sellable products scoped to key.workspace_id
- Answers: 200 `Envelope_Vec_StorefrontCategory`, 401 `MessageBody`, 403 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront.md](storefront.md)

### `GET /v1/storefront/lots/{code}`

Public page of a lot

- Operation: `storefront_lots_get`
- Access: app key
- Path: `code`
- Answers: 200 `Envelope_PublicLot`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront.md](storefront.md), [lots.md](lots.md)

### `POST /v1/storefront/orders`

Place a web order 429 also when the workspace has `CHECKOUT_HOLD_MAX` web orders awaiting payment.

- Operation: `storefront_orders_create`
- Access: app key
- Headers: `Idempotency-Key`
- Body: `CheckoutRequest` as application/json
- Answers: 201 `Envelope_StorefrontOrder`, 401 `MessageBody`, 403 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront.md](storefront.md), [orders.md](orders.md)

### `GET /v1/storefront/orders/{order}`

Get a web order

- Operation: `storefront_orders_get`
- Access: app key
- Path: `order`
- Answers: 200 `Envelope_StorefrontOrder`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [payments.md](payments.md)

### `POST /v1/storefront/orders/{order}/payment`

Start or resume the payment 503 with code `payment_setup_required` when merchant setup is incomplete or new collections are disabled; retrying cannot complete setup.

- Operation: `storefront_orders_payment`
- Access: app key
- Path: `order`
- Body: `PaymentRequest` as application/json
- Answers: 200 `Envelope_PaymentIntentResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orders.md](orders.md), [payments.md](payments.md)

### `GET /v1/storefront/products`

List sellable products

- Operation: `storefront_products_list`
- Access: app key
- Query: `page`, `page_size`, `category`
- Answers: 200 `Paginated_StorefrontProduct`, 401 `MessageBody`, 403 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront.md](storefront.md), [storefront-design.md](storefront-design.md)

### `GET /v1/storefront/products/{product}`

Get a sellable product

- Operation: `storefront_products_get`
- Access: app key
- Path: `product`
- Answers: 200 `Envelope_StorefrontProduct`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront.md](storefront.md)

### `GET /v1/storefront/shipping-options`

Delivery speeds for a country

- Operation: `storefront_shipping_options`
- Access: app key
- Query: `country`
- Answers: 200 `Envelope_Vec_StorefrontShippingOption`, 401 `MessageBody`, 403 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [shipping.md](shipping.md)

### `GET /v1/storefront/shops/{connection}`



- Operation: `storefront_shop_get`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`
- Answers: 200 `Envelope_StorefrontConnection`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/categories`



- Operation: `storefront_shop_categories`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`
- Answers: 200 `Envelope_Vec_StorefrontCategory`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/lots/{code}`



- Operation: `storefront_shop_lots_get`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`, `code`
- Answers: 200 `Envelope_PublicLot`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/storefront/shops/{connection}/orders`



- Operation: `storefront_shop_orders_create`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`
- Headers: `Idempotency-Key`
- Body: `CheckoutRequest` as application/json
- Answers: 201 `Envelope_StorefrontOrder`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/orders/{order}`



- Operation: `storefront_shop_orders_get`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`, `order`
- Answers: 200 `Envelope_StorefrontOrder`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/storefront/shops/{connection}/orders/{order}/payment`



- Operation: `storefront_shop_orders_payment`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`, `order`
- Body: `PaymentRequest` as application/json
- Answers: 200 `Envelope_PaymentIntentResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/pages/home`



- Operation: `storefront_shop_design`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`
- Answers: 200 `Envelope_Option_StorefrontPublishedDesign`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/products`



- Operation: `storefront_shop_products_list`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`
- Query: `page`, `page_size`, `category`
- Answers: 200 `Paginated_StorefrontProduct`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/storefront/shops/{connection}/products/{product}`



- Operation: `storefront_shop_products_get`
- Access: public
- Rule: Connection-scoped managed Shop identity; active connection or matching historical order
- Path: `connection`, `product`
- Answers: 200 `Envelope_StorefrontProduct`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## storefront-connection

### `GET /v1/workspace/{workspace}/storefront/connection`

Read this workspace's public Shop connection

- Operation: `storefront_connection_get`
- Access: user token
- Rule: Active membership in the requested workspace
- Answers: 200 `Envelope_StorefrontConnection`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `PUT /v1/workspace/{workspace}/storefront/connection`

Connect or disconnect this workspace's Shop

- Operation: `storefront_connection_update`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active workspace membership
- Body: `ConnectionRequest` as application/json
- Answers: 200 `Envelope_StorefrontConnection`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## storefront-design

### `GET /v1/storefront/pages/home`

Public design retrieval can follow published pointer only.

- Operation: `storefront_design_published`
- Access: app key; permission `catalog:read`
- Rule: AppKey workspace is authoritative; published pointer only
- Answers: 200 `Envelope_Option_StorefrontPublishedDesign`, 401 `MessageBody`, 403 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `POST /v1/storefront/preview`

Shop server resolves preview token for its own workspace; any dead or foreign token is 404.

- Operation: `storefront_design_preview_resolve`
- Access: app key; permission `catalog:read`
- Rule: AppKey workspace must own the link; unrevoked, unexpired, current unpublished draft only
- Body: `StorefrontPreviewResolve` as application/json
- Answers: 200 `Envelope_StorefrontPreviewDesign`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `GET /v1/workspace/{workspace}/storefront/design-capabilities`

Introspect only reviewed component capabilities and Rust-generated document schema.

- Operation: `storefront_design_capabilities`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Answers: 200 `Envelope_Value`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `GET /v1/workspace/{workspace}/storefront/pages/home`

Read current draft state; ownership remains relational.

- Operation: `storefront_design_get`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Answers: 200 `Envelope_StorefrontDesignState`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `POST /v1/workspace/{workspace}/storefront/pages/home/edits`

Targeted changes to current draft saved as new draft; no whole-document writes.

- Operation: `storefront_design_edit`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Headers: `Idempotency-Key` (required)
- Body: `StorefrontDesignEdit` as application/json
- Answers: 201 `Envelope_StorefrontDesignState`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/storefront/pages/home/edits/preview`

Dry run of targeted edit with live collections and review rows; stores nothing.

- Operation: `storefront_design_edit_preview`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Body: `StorefrontDesignEdit` as application/json
- Answers: 200 `Envelope_StorefrontDesignEditPreview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/storefront/pages/home/preview`

Materialize owned revision using same authoritative catalog as public Shop.

- Operation: `storefront_design_preview`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Query: `revision_id` (required)
- Answers: 200 `Envelope_StorefrontDesignPreview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/storefront/pages/home/preview-links`

Newest 50 preview links of one revision with status; never tokens.

- Operation: `storefront_design_preview_links`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped links
- Query: `revision_id` (required)
- Answers: 200 `Envelope_Vec_StorefrontPreviewLink`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `POST /v1/workspace/{workspace}/storefront/pages/home/preview-links`

Issue expiring full-page preview link for current unpublished draft; token shown once.

- Operation: `storefront_design_preview_link_create`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped links
- Headers: `Idempotency-Key` (required)
- Body: `StorefrontPreviewLinkCreate` as application/json
- Answers: 201 `Envelope_StorefrontPreviewLinkIssued`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [storefront-design.md](storefront-design.md)

### `DELETE /v1/workspace/{workspace}/storefront/pages/home/preview-links/{link}`

Revoke preview link now; repeat answers same row.

- Operation: `storefront_design_preview_link_revoke`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped links
- Path: `link`
- Answers: 200 `Envelope_StorefrontPreviewLink`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/storefront/pages/home/publish`

Publish exactly current reviewed draft; atomically move pointer and append audit.

- Operation: `storefront_design_publish`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Headers: `Idempotency-Key` (required)
- Body: `StorefrontDesignSelect` as application/json
- Answers: 200 `Envelope_StorefrontDesignState`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/storefront/pages/home/restore`

Copy history into new draft; no implicit publication.

- Operation: `storefront_design_restore`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Headers: `Idempotency-Key` (required)
- Body: `StorefrontDesignSelect` as application/json
- Answers: 201 `Envelope_StorefrontDesignState`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/storefront/pages/home/revisions`

Read bounded metadata without exposing document copies in history rows.

- Operation: `storefront_design_revisions`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Query: `page`, `page_size`
- Answers: 200 `Paginated_StorefrontDesignRevisionSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/storefront/pages/home/revisions`

Save new immutable revision; keyed retries replay original answer.

- Operation: `storefront_design_save`
- Access: user token; permission `workspace_admin`
- Rule: Owner or workspace_admin; active membership and workspace-scoped revisions
- Headers: `Idempotency-Key` (required)
- Body: `StorefrontDesignSave` as application/json
- Answers: 201 `Envelope_StorefrontDesignState`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## supplier-bills

### `GET /v1/workspace/{workspace}/supplier-bills`

List supplier bills

- Operation: `supplier_bills_list`
- Access: user token; permission `supplierbill.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`, `supplier_id`
- Answers: 200 `Paginated_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-bills`

Create a draft supplier bill

- Operation: `supplier_bills_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_BillPayload` as application/json
- Answers: 201 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/supplier-bills/landed-candidates`

Booked landed components a bill line may clear

- Operation: `supplier_bills_landed_candidates`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `currency_id` (required), `bill_id`
- Answers: 200 `Envelope_BillLandedCandidates`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/supplier-bills/{bill}`

Read a supplier bill

- Operation: `supplier_bills_get`
- Access: user token; permission `supplierbill.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Answers: 200 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `PATCH /v1/workspace/{workspace}/supplier-bills/{bill}`

Replace a draft bill's fields and lines

- Operation: `supplier_bills_update`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Headers: `Idempotency-Key` (required)
- Body: `Action_BillPayload` as application/json
- Answers: 200 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-bills/{bill}/match`

Reserve booked receipt lines for a draft bill's goods lines

- Operation: `supplier_bills_match`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Headers: `Idempotency-Key` (required)
- Body: `Action_MatchPayload` as application/json
- Answers: 200 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `GET /v1/workspace/{workspace}/supplier-bills/{bill}/match-candidates`

Booked receipt lines a draft bill's goods lines may match

- Operation: `supplier_bills_match_candidates`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Answers: 200 `Envelope_BillMatchCandidates`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-bills/{bill}/post`

Post a reviewed draft bill

- Operation: `supplier_bills_post`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Headers: `Idempotency-Key` (required)
- Body: `Action_ReviewedPayload` as application/json
- Answers: 200 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-bills/{bill}/post/review`

Preview posting a draft bill (no writes)

- Operation: `supplier_bills_post_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Answers: 200 `Envelope_BillPostReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/supplier-bills/{bill}/reverse`

Reverse a posted bill (typed correction)

- Operation: `supplier_bills_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Headers: `Idempotency-Key` (required)
- Body: `Action_PayablesReversePayload` as application/json
- Answers: 200 `Envelope_SupplierBillResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-bills/{bill}/reverse/review`

Preview reversing a posted bill (no writes)

- Operation: `supplier_bills_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `bill`
- Body: `ReverseBody` as application/json
- Answers: 200 `Envelope_ReverseReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## supplier-payments

### `GET /v1/workspace/{workspace}/supplier-payments`

List supplier payments and refunds received

- Operation: `supplier_payments_list`
- Access: user token; permission `supplierpayment.list`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `page`, `page_size`, `supplier_id`
- Answers: 200 `Paginated_SupplierPaymentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-payments`

Record a reviewed supplier payment or refund received

- Operation: `supplier_payments_create`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_PaymentPayload` as application/json
- Answers: 201 `Envelope_SupplierPaymentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-payments/review`

Preview a supplier payment or refund received (no writes)

- Operation: `supplier_payments_create_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `PaymentPayload` as application/json
- Answers: 200 `Envelope_PaymentReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/supplier-payments/{payment}`

Read a supplier payment

- Operation: `supplier_payments_get`
- Access: user token; permission `supplierpayment.get`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Answers: 200 `Envelope_SupplierPaymentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-payments/{payment}/allocate`

Apply a payment to a bill (or a refund to a credit)

- Operation: `supplier_payments_allocate`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_AllocatePayload` as application/json
- Answers: 200 `Envelope_SupplierPaymentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-payments/{payment}/allocate/review`

Preview applying a payment (no writes)

- Operation: `supplier_payments_allocate_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Body: `AllocatePayload` as application/json
- Answers: 200 `Envelope_AllocateReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/supplier-payments/{payment}/reverse`

Reverse an erroneous, unapplied payment record

- Operation: `supplier_payments_reverse`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Headers: `Idempotency-Key` (required)
- Body: `Action_PayablesReversePayload` as application/json
- Answers: 200 `Envelope_SupplierPaymentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

### `POST /v1/workspace/{workspace}/supplier-payments/{payment}/reverse/review`

Preview reversing an unapplied payment (no writes)

- Operation: `supplier_payments_reverse_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Body: `ReverseBody` as application/json
- Answers: 200 `Envelope_ReverseReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/supplier-payments/{payment}/targets`

Open items a supplier payment or refund may be allocated to

- Operation: `supplier_payments_targets`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `payment`
- Query: `page`, `page_size`, `supplier_id`
- Answers: 200 `Paginated_PaymentTarget`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [payables.md](payables.md)

## supply-chain

### `POST /v1/workspace/{workspace}/lots/{lot}/packings`

Pack a supply lot into jars Makes a child lot of the jar product with `parent_lot_id`, and the kg used and units made as two exact numbers.

- Operation: `supply_chain_pack`
- Access: user token; permission `product.update`
- Path: `lot`
- Headers: `Idempotency-Key`
- Body: `PackingRequest` as application/json
- Answers: 201 `Envelope_PackedLotResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-chain.md](supply-chain.md)

### `POST /v1/workspace/{workspace}/lots/{lot}/transfers`

Send lot stock over a supply link Over a live link this workspace granted.

- Operation: `supply_chain_dispatch`
- Access: user token; permission one of `product.update`, `farm:ops`, `farm:admin`
- Rule: Shipper: active workspace member; product.update OR live farm ops/admin
- Path: `lot`
- Headers: `Idempotency-Key`
- Body: `DispatchRequest` as application/json
- Answers: 201 `Envelope_SupplyTransferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-chain.md](supply-chain.md), [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/supply-transfers`

List supply transfers Transfers this workspace sent (`outgoing`) or is sent (`incoming`), newest first.

- Operation: `supply_chain_list`
- Access: user token
- Query: `status`, `direction`, `page`, `page_size`
- Answers: 200 `Paginated_SupplyTransferResource`, 400 `MessageBody`, 401 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-chain.md](supply-chain.md), [lots.md](lots.md)

### `POST /v1/workspace/{workspace}/supply-transfers/{transfer}/receive`

Receive a supply transfer The receiving workspace, while the link is live, once.

- Operation: `supply_chain_receive`
- Access: user token; permission `product.update`
- Path: `transfer`
- Body: `ReceiveRequest` as application/json
- Answers: 201 `Envelope_SupplyTransferResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-chain.md](supply-chain.md)

## supply-links

### `GET /v1/workspace/{workspace}/supply-links`

List supply links Links this workspace granted (`outgoing`) or received (`incoming`), newest first.

- Operation: `supply_links_list`
- Access: user token; permission `workspace_admin`
- Query: `status`, `direction`, `page`, `page_size`
- Answers: 200 `Paginated_LinkResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-links.md](supply-links.md)

### `POST /v1/workspace/{workspace}/supply-links`

Grant a supply link From this (farm) workspace to a shop workspace, with the public farmer fields it may show.

- Operation: `supply_links_grant`
- Access: user token; permission `workspace_admin`
- Headers: `Idempotency-Key`
- Body: `GrantLinkRequest` as application/json
- Answers: 201 `Envelope_LinkResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-links.md](supply-links.md)

### `GET /v1/workspace/{workspace}/supply-links/partner`

Name the shop before granting The slug and display name of the workspace a grant would go to, so a mistyped id is caught before farmer data is shared.

- Operation: `supply_links_partner`
- Access: user token; permission `workspace_admin`
- Query: `to_workspace_id` (required)
- Answers: 200 `Envelope_Partner`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-links.md](supply-links.md)

### `DELETE /v1/workspace/{workspace}/supply-links/{link}`

Revoke a supply link Either side's admin.

- Operation: `supply_links_revoke`
- Access: user token; permission `workspace_admin`
- Path: `link`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-links.md](supply-links.md)

### `POST /v1/workspace/{workspace}/supply-links/{link}/accept`

Accept a supply link The receiving workspace's admin accepts a pending link; it is then live.

- Operation: `supply_links_accept`
- Access: user token; permission `workspace_admin`
- Path: `link`
- Answers: 200 `Envelope_LinkResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [supply-links.md](supply-links.md)

## tax-profiles

### `GET /v1/workspace/{workspace}/tax-profiles`

List tax profiles

- Operation: `tax_profiles_list`
- Access: user token; permission `taxprofile.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `country`, `state`, `page`, `page_size`
- Answers: 200 `Paginated_TaxProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

### `POST /v1/workspace/{workspace}/tax-profiles`

Create a draft tax profile, or a correction of a verified one

- Operation: `tax_profiles_create`
- Access: user token; permission `taxprofile.read` and `taxprofile.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Headers: `Idempotency-Key` (required)
- Body: `Create_TaxProfileCreate` as application/json
- Answers: 201 `Envelope_TaxProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

### `GET /v1/workspace/{workspace}/tax-profiles/{tax_profile}`

Get a tax profile

- Operation: `tax_profiles_get`
- Access: user token; permission `taxprofile.read`
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `tax_profile`
- Answers: 200 `Envelope_TaxProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

### `PATCH /v1/workspace/{workspace}/tax-profiles/{tax_profile}`

Change a draft tax profile

- Operation: `tax_profiles_update`
- Access: user token; permission `taxprofile.read` and `taxprofile.configure`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `tax_profile`
- Headers: `Idempotency-Key` (required)
- Body: `Action_TaxProfilePatch` as application/json
- Answers: 200 `Envelope_TaxProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

### `POST /v1/workspace/{workspace}/tax-profiles/{tax_profile}/verify`

Verify a reviewed draft; it never changes afterwards

- Operation: `tax_profiles_verify`
- Access: user token; permission `taxprofile.read` and `taxprofile.verify`
- Rule: Native Office form validates the target, current access and all required approvals.
- Path: `tax_profile`
- Headers: `Idempotency-Key` (required)
- Body: `Action_TaxProfileVerify` as application/json
- Answers: 200 `Envelope_TaxProfileResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

### `POST /v1/workspace/{workspace}/tax-profiles/{tax_profile}/verify/review`

Review a draft before verifying it

- Operation: `tax_profiles_verify_review`
- Access: user token
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `tax_profile`
- Answers: 200 `Envelope_TaxProfileReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [tax-profiles.md](tax-profiles.md)

## teams

### `GET /v1/workspace/{workspace}/users/teams`

List teams (roles such as Managers) and the permissions each grants

- Operation: `teams_list`
- Access: user token; permission `team.list`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Query: `q`, `sort`, `page`, `page_size`
- Answers: 200 `Paginated_TeamResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [teams.md](teams.md)

### `POST /v1/workspace/{workspace}/users/teams`

Create a team

- Operation: `teams_create`
- Access: user token; permission `team.create`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Body: `CreateTeamRequest` as application/json
- Answers: 201 `Envelope_TeamCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [teams.md](teams.md)

### `GET /v1/workspace/{workspace}/users/teams/{team}`

Get a team

- Operation: `teams_get`
- Access: user token; permission `team.get`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Answers: 200 `Envelope_TeamResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/users/teams/{team}`

Update a team (send only changed fields)

- Operation: `teams_update`
- Access: user token; permission `team.update`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Body: `UpdateTeamRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/users/teams/{team}`

Delete a team

- Operation: `teams_delete`
- Access: user token; permission `team.delete`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/users/teams/{team}/add-users`

Add members to a team

- Operation: `teams_add_users`
- Access: user token; permission `team.invite`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Body: `UserIdsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/users/teams/{team}/permissions`

Grant or revoke team permissions

- Operation: `teams_set_permissions`
- Access: user token; permission `team.permissions`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Body: `PermissionsRequest` as application/json
- Answers: 200 `PermissionChangeReply`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/users/teams/{team}/remove-users`

Remove members from a team

- Operation: `teams_remove_users`
- Access: user token; permission `team.invite`
- Rule: Team service: only owner grants workspace_admin; admin required to alter protected team
- Path: `team`
- Body: `UserIdsRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## till

### `POST /v1/till/pair`

Pair a till with shop name and code No token.

- Operation: `till_pair`
- Access: public
- Body: `PairRequest` as application/json
- Answers: 200 `Envelope_PairedResource`, 401 `MessageBody`, 408 `MessageBody`, 410 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/cash-adjustments`

Post a reviewed drawer adjustment Member bearer + `X-Till-Session` (D14): a till PIN or member link never counts.

- Operation: `till_cash_adjustments_create`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Headers: `Idempotency-Key` (required)
- Body: `Create_TillAdjustPayload` as application/json
- Answers: 201 `Envelope_CashAdjustmentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md), [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/till/cash-adjustments/review`

Preview a drawer adjustment (no writes) Member bearer + `X-Till-Session`.

- Operation: `till_cash_adjustments_create_review`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Body: `TillReviewRequest` as application/json
- Answers: 200 `Envelope_AdjustReviewResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/catalog`

What this register sells (paged, delta sync, barcode lookup)

- Operation: `till_catalog`
- Access: till session
- Query: `page`, `page_size`, `updated_since`, `code`
- Answers: 200 `TillCatalogPage`, 401 `MessageBody`, 404 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/login`

Log a till user in on this register Sent with the register's device key.

- Operation: `till_login`
- Access: app key
- Body: `TillLoginRequest` as application/json
- Answers: 200 `Envelope_TillLoginResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md), [demo-seed.md](demo-seed.md)

### `GET /v1/workspace/{workspace}/till/login/users`

Till users who can log in

- Operation: `till_login_users`
- Access: app key
- Answers: 200 `Envelope_Vec_TillUserBrief`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/logout`

End the till session

- Operation: `till_logout`
- Access: till session
- Answers: 204, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/me`

The till session

- Operation: `till_me`
- Access: till session
- Answers: 200 `Envelope_SessionResource`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/privileged-session`

Confirm a privileged Till approval login Member bearer in `Authorization` plus the live till token in `X-Till-Session`, both secrets.

- Operation: `till_privileged_session`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Answers: 200 `Envelope_PrivilegedSessionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/registers`

List till registers

- Operation: `till_registers_list`
- Access: user token; permission `cashregister.list`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_RegisterResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/registers`

Add a till register

- Operation: `till_registers_create`
- Access: user token; permission `cashregister.create`
- Body: `CreateRegisterRequest` as application/json
- Answers: 201 `Envelope_RegisterKeyed`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/registers/{register}/key`

Issue a new device key Revokes the register's device key and issues a new one.

- Operation: `till_registers_rotate_key`
- Access: user token; permission `cashregister.update`
- Path: `register`
- Answers: 200 `Envelope_KeyRotated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/registers/{register}/pairing`

Make a one-time pairing code Valid 10 minutes, single use.

- Operation: `till_registers_pairing`
- Access: user token; permission `cashregister.update`
- Path: `register`
- Answers: 201 `Envelope_PairingCode`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/sales`

List till sales

- Operation: `till_sales_list`
- Access: user token; permission `cashregister.list`
- Query: `mismatch`, `register_id`, `from`, `to`, `page`, `page_size`
- Answers: 200 `Paginated_SaleResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales`

Book a till sale (or replay it) Lines carry the unit price the till charged; the order holds those amounts.

- Operation: `till_sales_create`
- Access: till session
- Body: `SaleRequest` as application/json
- Answers: 200 `Envelope_SaleResource`, 201 `Envelope_SaleResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/sales/lookup`

Find a till sale by receipt number (privileged) Member bearer + `X-Till-Session`.

- Operation: `till_sales_lookup`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Query: `number`
- Answers: 200 `Envelope_TillSaleLookup`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales/quote`

Price a till basket as a sale would (writes nothing) Same lines and payment as `POST /till/sales`, priced and rounded by the same code.

- Operation: `till_sales_quote`
- Access: till session
- Body: `QuoteRequest` as application/json
- Answers: 200 `Envelope_QuoteResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/sales/{client_ref}`

A sale of this register by client_ref For the offline queue: check whether a queued sale already landed before replaying it.

- Operation: `till_sales_get`
- Access: till session
- Path: `client_ref`
- Answers: 200 `Envelope_SaleResource`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/sales/{order}/refunds`

List a till sale's refunds

- Operation: `till_refunds_list`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_TillRefundResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales/{order}/refunds`

Refund a customer credit at the till Member bearer + `X-Till-Session` (D14).

- Operation: `till_refunds_create`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Create_RefundPayload` as application/json
- Answers: 201 `Envelope_TillRefundResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales/{order}/refunds/review`

Preview a till refund (no writes) Member bearer + `X-Till-Session`.

- Operation: `till_refunds_create_review`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Body: `RefundReviewRequest` as application/json
- Answers: 200 `Envelope_RefundReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/sales/{order}/refunds/{refund}`

Get a till refund

- Operation: `till_refunds_get`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`, `refund`
- Answers: 200 `Envelope_TillRefundResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales/{order}/returns`

Return till sale lines as a customer credit Member bearer + `X-Till-Session` (D14).

- Operation: `till_sales_return`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Headers: `Idempotency-Key` (required)
- Body: `Create_TillReturnPayload` as application/json
- Answers: 201 `Envelope_Vec_SalesReturnResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/sales/{order}/returns/review`

Preview a till return (no writes) Member bearer + `X-Till-Session`.

- Operation: `till_sales_return_review`
- Access: user token + till privileged
- Rule: Internal until ERP M7 assistant review; native Office/Till use only
- Path: `order`
- Body: `ReturnReviewRequest` as application/json
- Answers: 200 `Envelope_ReturnReview`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/shift`

The register's open shift

- Operation: `till_shift_current`
- Access: till session
- Answers: 200 `Envelope_Option_ShiftResource`, 401 `MessageBody`, 404 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/shift/close`

Close the drawer with a count

- Operation: `till_shift_close`
- Access: till session
- Body: `CountRequest` as application/json
- Answers: 200 `Envelope_ShiftResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/shift/count-quote`

Total a count and compare it with the drawer The till's live figures while the cashier counts: the count's total and, with a shift open, the expected cash and the difference, in minor units.

- Operation: `till_shift_count_quote`
- Access: till session
- Body: `CountRequest` as application/json
- Answers: 200 `Envelope_CountQuote`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/shift/open`

Open the drawer with a counted float

- Operation: `till_shift_open`
- Access: till session
- Body: `CountRequest` as application/json
- Answers: 201 `Envelope_ShiftResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/shifts`

List drawer shifts

- Operation: `till_shifts_list`
- Access: user token; permission `cashregister.list`
- Query: `open`, `register_id`, `from`, `to`, `page`, `page_size`
- Answers: 200 `Paginated_ShiftResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md), [attention.md](attention.md)

### `POST /v1/workspace/{workspace}/till/sso`

Sign in the linked cashier on a paired register A locked register or cashier receives 429 until the lock expires.

- Operation: `till_sso`
- Access: app key
- Body: `TillSsoRequest` as application/json
- Answers: 200 `Envelope_TillLoginResource`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/till/transfers`

Move cash between drawer and vault

- Operation: `till_transfers_create`
- Access: till session
- Body: `TransferRequest` as application/json
- Answers: 201 `Envelope_TransferResource`, 401 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/users`

List till users

- Operation: `till_users_list`
- Access: user token; permission `cashregister.list`
- Answers: 200 `Envelope_Vec_TillUserResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `POST /v1/workspace/{workspace}/till/users`

Add a till user

- Operation: `till_users_create`
- Access: user token; permission `cashregister.create`
- Body: `CreateTillUserRequest` as application/json
- Answers: 201 `Envelope_TillUserResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `PATCH /v1/workspace/{workspace}/till/users/{user}`

Change a till user

- Operation: `till_users_update`
- Access: user token; permission `cashregister.update`
- Path: `user`
- Body: `UpdateTillUserRequest` as application/json
- Answers: 200 `Envelope_TillUserResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md)

### `GET /v1/workspace/{workspace}/till/vaults`

List vaults with balances

- Operation: `till_vaults_list`
- Access: user token; permission `cashregister.list`
- Answers: 200 `Envelope_Vec_VaultResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md), [accounting.md](accounting.md)

### `POST /v1/workspace/{workspace}/till/vaults`

Add a vault

- Operation: `till_vaults_create`
- Access: user token; permission `cashregister.create`
- Body: `CreateVaultRequest` as application/json
- Answers: 201 `Envelope_VaultResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [till.md](till.md), [accounting.md](accounting.md)

## users

### `GET /v1/me`

Get the logged-in user

- Operation: `users_me`
- Access: user token
- Answers: 200 `Envelope_MeResponse`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [users.md](users.md), [me.md](me.md)

### `GET /v1/me/workspaces`

List the logged-in user's workspaces

- Operation: `users_workspaces`
- Access: user token
- Answers: 200 `Envelope_Vec_WorkspaceResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [me.md](me.md), [workspaces.md](workspaces.md)

### `GET /v1/workspace/{workspace}/users`

List workspace members

- Operation: `users_list`
- Access: user token; permission `workspace.list`
- Query: `q`, `team_id`, `has_pin_code`, `page`, `page_size`
- Answers: 200 `Paginated_MemberResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [users.md](users.md), [access-review.md](access-review.md)

### `GET /v1/workspace/{workspace}/users/{user}`

Get a member: their teams (roles) and effective permissions, i.e.

- Operation: `users_get`
- Access: user token; permission `user.get`
- Path: `user`
- Answers: 200 `Envelope_UserDetail`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [users.md](users.md)

### `DELETE /v1/workspace/{workspace}/users/{user}`

Remove a member's access to this workspace (offboard someone who left; keeps their history) Owner or `workspace_admin` only.

- Operation: `users_remove`
- Access: user token; permission `workspace_admin`
- Path: `user`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [users.md](users.md)

## vat-groups

### `GET /v1/workspace/{workspace}/settings/vat-groups`

List VAT groups

- Operation: `vat_groups_list`
- Access: user token; permission `vatgroup.list`
- Query: `q`, `country`, `page`, `page_size`
- Answers: 200 `Paginated_VatGroupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `POST /v1/workspace/{workspace}/settings/vat-groups`

Create a VAT group

- Operation: `vat_groups_create`
- Access: user token; permission `vatgroup.create`
- Body: `CreateVatGroupRequest` as application/json
- Answers: 201 `Envelope_VatGroupCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [reference-data.md](reference-data.md)

### `GET /v1/workspace/{workspace}/settings/vat-groups/{vat_group}`

Get a VAT group

- Operation: `vat_groups_get`
- Access: user token; permission `vatgroup.get`
- Path: `vat_group`
- Answers: 200 `Envelope_VatGroupResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/settings/vat-groups/{vat_group}`

Update a VAT group (`name` and `vat_amount` always required)

- Operation: `vat_groups_update`
- Access: user token; permission `vatgroup.update`
- Path: `vat_group`
- Body: `UpdateVatGroupRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/settings/vat-groups/{vat_group}`

Delete a VAT group

- Operation: `vat_groups_delete`
- Access: user token; permission `vatgroup.delete`
- Path: `vat_group`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouse-bins

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/bins`

List every bin of a warehouse

- Operation: `warehouse_bins_by_warehouse`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`
- Answers: 200 `WarehouseBins`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}/bins`

List bins

- Operation: `warehouse_bins_list`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`, `row`, `shelf`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_BinResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}/bins`

Create a bin

- Operation: `warehouse_bins_create`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`, `shelf`
- Body: `WarehouseBinRequest` as application/json
- Answers: 201 `Envelope_BinCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}/bins/{bin}`

Get a bin

- Operation: `warehouse_bins_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`, `row`, `shelf`, `bin`
- Answers: 200 `Envelope_BinResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}/bins/{bin}`

Update a bin

- Operation: `warehouse_bins_update`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`, `shelf`, `bin`
- Body: `WarehouseBinRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}/bins/{bin}`

Delete a bin

- Operation: `warehouse_bins_delete`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`, `shelf`, `bin`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouse-locations

### `GET /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations`

List a warehouse's scan labels

- Operation: `warehouse_locations_list`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`
- Query: `q`, `page`, `limit`
- Answers: 200 `Paginated_LocationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `POST /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations`

Create a scan label

- Operation: `warehouse_locations_create`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`
- Body: `WarehouseLocationRequest` as application/json
- Answers: 201 `Envelope_LocationCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `DELETE /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations`

Delete several scan labels

- Operation: `warehouse_locations_delete_many`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`
- Query: `locations` (required)
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations/{location}`

Get a scan label

- Operation: `warehouse_locations_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `location`
- Answers: 200 `Envelope_LocationResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations/{location}`

Update a scan label

- Operation: `warehouse_locations_update`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `location`
- Body: `WarehouseLocationRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/erp/warehouses/{warehouse}/locations/{location}`

Delete a scan label

- Operation: `warehouse_locations_delete`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `location`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouse-rows

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows`

List rows of a section

- Operation: `warehouse_rows_list`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_RowResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows`

Create a row

- Operation: `warehouse_rows_create`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`
- Body: `WarehouseRowRequest` as application/json
- Answers: 201 `Envelope_RowCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}`

Get a row

- Operation: `warehouse_rows_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`, `row`
- Answers: 200 `Envelope_RowResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}`

Update a row

- Operation: `warehouse_rows_update`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`
- Body: `WarehouseRowRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}`

Delete a row

- Operation: `warehouse_rows_delete`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouse-sections

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections`

List sections of a warehouse

- Operation: `warehouse_sections_list`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`
- Query: `page`, `per_page`, `category`, `zone`, `priority_level`, `restricted_access`, `search`
- Answers: 200 `Paginated_SectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections`

Create a section (and its row/shelf/bin grid)

- Operation: `warehouse_sections_create`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`
- Body: `WarehouseSectionRequest` as application/json
- Answers: 201 `Envelope_SectionCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}`

Get a section

- Operation: `warehouse_sections_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`
- Answers: 200 `Envelope_SectionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}`

Update a section

- Operation: `warehouse_sections_update`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`
- Body: `WarehouseSectionRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}`

Delete a section

- Operation: `warehouse_sections_delete`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouse-shelves

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves`

List shelfs

- Operation: `warehouse_shelves_list`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`, `row`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_ShelfResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves`

Create a shelf

- Operation: `warehouse_shelves_create`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`
- Body: `WarehouseShelfRequest` as application/json
- Answers: 201 `Envelope_ShelfCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}`

Get a shelf

- Operation: `warehouse_shelves_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`, `section`, `row`, `shelf`
- Answers: 200 `Envelope_ShelfResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}`

Update a shelf

- Operation: `warehouse_shelves_update`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`, `shelf`
- Body: `WarehouseShelfRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/warehouses/{warehouse}/sections/{section}/rows/{row}/shelves/{shelf}`

Delete a shelf

- Operation: `warehouse_shelves_delete`
- Access: user token; permission `warehouse.update`
- Path: `warehouse`, `section`, `row`, `shelf`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

## warehouses

### `GET /v1/workspace/{workspace}/warehouses`

List warehouses

- Operation: `warehouses_list`
- Access: user token; permission `warehouse.list`
- Query: `q`, `page`, `page_size`, `parent_id`, `pickup_enabled`, `roots_only`
- Answers: 200 `Paginated_WarehouseResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md), [farm-supply.md](farm-supply.md)

### `POST /v1/workspace/{workspace}/warehouses`

Create a warehouse

- Operation: `warehouses_create`
- Access: user token; permission `warehouse.create`
- Rule: Changing default warehouse additionally requires warehouse.set_default
- Body: `WarehouseRequest` as application/json
- Answers: 201 `Envelope_WarehouseCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md), [farm-supply.md](farm-supply.md)

### `GET /v1/workspace/{workspace}/warehouses/{warehouse}`

Get a warehouse

- Operation: `warehouses_get`
- Access: user token; permission `warehouse.get`
- Path: `warehouse`
- Answers: 200 `Envelope_WarehouseResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}`

Update a warehouse

- Operation: `warehouses_update`
- Access: user token; permission `warehouse.update`
- Rule: Changing default warehouse additionally requires warehouse.set_default
- Path: `warehouse`
- Body: `WarehouseRequest` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `DELETE /v1/workspace/{workspace}/warehouses/{warehouse}`

Delete a warehouse

- Operation: `warehouses_delete`
- Access: user token; permission `warehouse.delete`
- Path: `warehouse`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/warehouses/{warehouse}/default`

Make a warehouse the default

- Operation: `warehouses_set_default`
- Access: user token; permission `warehouse.set_default`
- Path: `warehouse`
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [warehouses.md](warehouses.md)

## webhooks

### `GET /v1/workspace/{workspace}/webhook-endpoints`

List webhook endpoints

- Operation: `webhooks_list`
- Access: user token; permission `workspace_admin`
- Query: `page`, `page_size`
- Answers: 200 `Paginated_WebhookEndpointResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

### `POST /v1/workspace/{workspace}/webhook-endpoints`

Register a webhook endpoint

- Operation: `webhooks_create`
- Access: user token; permission `workspace_admin`
- Body: `CreateEndpointRequest` as application/json
- Answers: 201 `Envelope_WebhookEndpointCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

### `GET /v1/workspace/{workspace}/webhook-endpoints/{endpoint}`

Get a webhook endpoint

- Operation: `webhooks_get`
- Access: user token; permission `workspace_admin`
- Path: `endpoint`
- Answers: 200 `Envelope_WebhookEndpointResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

### `PATCH /v1/workspace/{workspace}/webhook-endpoints/{endpoint}`

Update a webhook endpoint

- Operation: `webhooks_update`
- Access: user token; permission `workspace_admin`
- Path: `endpoint`
- Body: `UpdateEndpointRequest` as application/json
- Answers: 200 `Envelope_WebhookEndpointResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

### `DELETE /v1/workspace/{workspace}/webhook-endpoints/{endpoint}`

Delete a webhook endpoint

- Operation: `webhooks_delete`
- Access: user token; permission `workspace_admin`
- Path: `endpoint`
- Answers: 204, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

### `GET /v1/workspace/{workspace}/webhook-endpoints/{endpoint}/deliveries`

List a webhook endpoint's deliveries: why a webhook failed (status, attempts, last error)

- Operation: `webhooks_deliveries`
- Access: user token; permission `workspace_admin`
- Path: `endpoint`
- Query: `page`, `page_size`, `status`
- Answers: 200 `Paginated_WebhookDeliveryResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [webhooks.md](webhooks.md)

## workflows

### `GET /v1/workspace/{workspace}/workflows/access-review/runs`

Access reviews, newest first

- Operation: `workflows_access_review_runs_list`
- Access: user token; permission `integration.manage`
- Rule: Internal: Office history panel
- Query: `page`, `page_size`
- Answers: 200 `Paginated_AccessReviewRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md)

### `POST /v1/workspace/{workspace}/workflows/access-review/runs`

Who holds rights that must not go together? Reads every entity's users and their groups or roles (reads only, one read per entity).

- Operation: `workflows_access_review_runs_create`
- Access: user token; permission `integration.manage`
- Headers: `Idempotency-Key`
- Body: `AccessReviewRunRequest` as application/json
- Answers: 202 `Envelope_AccessReviewRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md)

### `GET /v1/workspace/{workspace}/workflows/access-review/runs/{group_run}`

One access review: each entity's data age, people to link, conflicting rights

- Operation: `workflows_access_review_runs_get`
- Access: user token; permission `integration.manage`
- Path: `group_run`
- Answers: 200 `Envelope_AccessReviewRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [access-review.md](access-review.md)

### `POST /v1/workspace/{workspace}/workflows/close-packs`

Is the group pack ready for a period end? Reads every active entity's posted ledger up to the period end (reads only, one read per entity) and builds a management pack: each entity's trial balance, unmapped accounts, a group trial balance per group account and c

- Operation: `workflows_close_packs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `ClosePackRequest` as application/json
- Answers: 202 `Envelope_ClosePackCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `GET /v1/workspace/{workspace}/workflows/close-packs/{close_pack}`

One group close pack: each entity's data age, unmapped accounts, group totals per currency

- Operation: `workflows_close_packs_get`
- Access: user token; permission `integration.view`
- Path: `close_pack`
- Answers: 200 `Envelope_ClosePack`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `GET /v1/workspace/{workspace}/workflows/close-packs/{close_pack}/csv`

The pack's group trial balance as CSV (the screen's rows)

- Operation: `workflows_close_packs_csv`
- Access: user token; permission `integration.view`
- Rule: Internal: file download is not an assistant tool; native Office use only
- Path: `close_pack`
- Answers: 200, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [close-pack.md](close-pack.md)

### `POST /v1/workspace/{workspace}/workflows/credit-exposure/runs`

Can this group customer take more? Reads open invoices and open orders of the customer's confirmed records in every entity (reads only, one read per entity).

- Operation: `workflows_credit_exposure_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `CreditExposureRunInput` as application/json
- Answers: 202 `Envelope_CreditExposureRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [credit-exposure.md](credit-exposure.md)

### `GET /v1/workspace/{workspace}/workflows/credit-exposure/runs/{group_run}`

One credit exposure check: each entity's data age and exposure per currency against the limit

- Operation: `workflows_credit_exposure_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Answers: 200 `Envelope_CreditExposure`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [credit-exposure.md](credit-exposure.md)

### `GET /v1/workspace/{workspace}/workflows/customer-view/runs`

Past customer views

- Operation: `workflows_customer_view_runs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: Office history panel
- Query: `page`, `page_size`
- Answers: 200 `Paginated_CustomerViewRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-view.md](customer-view.md)

### `POST /v1/workspace/{workspace}/workflows/customer-view/runs`

Ask what we shipped and billed to a group customer Reads orders, deliveries and invoices of the customer's confirmed records in every entity (read-only).

- Operation: `workflows_customer_view_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `CustomerViewRunInput` as application/json
- Answers: 202 `Envelope_CustomerViewRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-view.md](customer-view.md)

### `GET /v1/workspace/{workspace}/workflows/customer-view/runs/{group_run}`

One group customer's documents across entities Totals and timeline are computed in SQL from each entity's read; each source says when its data was read.

- Operation: `workflows_customer_view_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Answers: 200 `Envelope_CustomerView`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-view.md](customer-view.md)

### `GET /v1/workspace/{workspace}/workflows/definitions`

List workflows

- Operation: `workflows_definitions_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_WorkflowDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `POST /v1/workspace/{workspace}/workflows/definitions`

Save a workflow draft A new key creates the workflow and version 1; an existing key adds the next draft version.

- Operation: `workflows_definitions_create`
- Access: user token; permission `integration.manage`
- Body: `WorkflowCreateRequest` as application/json
- Answers: 201 `Envelope_WorkflowCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `POST /v1/workspace/{workspace}/workflows/definitions/validate`

Check a workflow draft Read-only.

- Operation: `workflows_definitions_validate`
- Access: user token; permission `integration.manage`
- Body: `WorkflowValidateRequest` as application/json
- Answers: 200 `Envelope_ValidationReport`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `GET /v1/workspace/{workspace}/workflows/definitions/{definition}`

Get a workflow with its versions

- Operation: `workflows_definitions_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `definition`
- Answers: 200 `Envelope_WorkflowDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `POST /v1/workspace/{workspace}/workflows/definitions/{definition}/retire`

Retire a workflow No new runs start; runs in progress finish on their version.

- Operation: `workflows_definitions_retire`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `definition`
- Answers: 200 `Envelope_WorkflowDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/publish`

Publish a workflow version Another person than the author publishes (four eyes).

- Operation: `workflows_definitions_publish`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `definition`, `version`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_WorkflowDefinition`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/test`

Test a workflow version Dry run: reads at most the newest order and its delivery state; never writes to Odoo or NetSuite (`writes` is always 0).

- Operation: `workflows_definitions_test`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `definition`, `version`
- Answers: 200 `Envelope_WorkflowTestRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/dispatch`

List dispatch plans

- Operation: `workflows_dispatch_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-08 plan list is not an assistant tool; native Office use only
- Query: `pair`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_DispatchPlan`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [dispatch.md](dispatch.md)

### `POST /v1/workspace/{workspace}/workflows/dispatch/checks`

Can this order ship? Reads the sales order, its open delivery and free stock from the ERP (reads only) and stores a plan with the options it allows: `ship_all`, `split` (ship what is free now, backorder the rest) or `wait`.

- Operation: `workflows_dispatch_check`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `DispatchCheckRequest` as application/json
- Answers: 201 `Envelope_DispatchPlan`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [dispatch.md](dispatch.md)

### `GET /v1/workspace/{workspace}/workflows/dispatch/{plan}`

Get one dispatch plan

- Operation: `workflows_dispatch_get`
- Access: user token; permission `integration.view`
- Path: `plan`
- Answers: 200 `Envelope_DispatchPlan`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [dispatch.md](dispatch.md)

### `POST /v1/workspace/{workspace}/workflows/dispatch/{plan}/submit`

Choose how to dispatch an order `wait` closes the plan with no ERP change.

- Operation: `workflows_dispatch_submit`
- Access: user token; permission `integration.view`
- Path: `plan`
- Headers: `Idempotency-Key`
- Body: `DispatchSubmitRequest` as application/json
- Answers: 200 `Envelope_DispatchPlan`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [dispatch.md](dispatch.md)

### `GET /v1/workspace/{workspace}/workflows/executions`

List workflow runs

- Operation: `workflows_executions_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Query: `workflow_key`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_ExecutionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/executions/{execution}`

Get a workflow run Adds `attempts`, `events` (readable `summary`) and `resolutions`.

- Operation: `workflows_executions_get`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `execution`
- Answers: 200 `Envelope_ExecutionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/executions/{execution}/resolve`

Resolve a run by hand Not the request's requester.

- Operation: `workflows_executions_resolve`
- Access: user token; permission `integration.reconcile`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `execution`
- Headers: `Idempotency-Key`
- Body: `ResolveRequest` as application/json
- Answers: 200 `Envelope_ExecutionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/executions/{execution}/retry`

Retry a blocked run after a fix `blocked` → `queued`; every check runs again.

- Operation: `workflows_executions_retry`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-01 routes are not assistant tools; native Office use only
- Path: `execution`
- Headers: `Idempotency-Key`
- Body: `RetryRequest` as application/json
- Answers: 200 `Envelope_ExecutionResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/fx-rates/runs`

Exchange-rate checks, newest first

- Operation: `workflows_fx_rates_runs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: Office history panel
- Query: `page`, `page_size`
- Answers: 200 `Paginated_FxRatesRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [fx-rates.md](fx-rates.md)

### `POST /v1/workspace/{workspace}/workflows/fx-rates/runs`

Do our ERPs use the same exchange rates? Reads each entity's exchange rates dated that day (reads only, one read per entity).

- Operation: `workflows_fx_rates_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `FxRatesRunRequest` as application/json
- Answers: 202 `Envelope_FxRatesRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [fx-rates.md](fx-rates.md)

### `GET /v1/workspace/{workspace}/workflows/fx-rates/runs/{group_run}`

One rate check: each entity's data age and its rate per currency pair

- Operation: `workflows_fx_rates_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Answers: 200 `Envelope_FxRatesRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [fx-rates.md](fx-rates.md)

### `POST /v1/workspace/{workspace}/workflows/group-ar/runs`

Did a customer pay one entity for another entity's invoice? Reads open invoices and unapplied customer payments of confirmed group customers in every entity (reads only, one read per entity).

- Operation: `workflows_group_ar_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `GroupArRunRequest` as application/json
- Answers: 202 `Envelope_GroupArRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [group-receivables.md](group-receivables.md)

### `GET /v1/workspace/{workspace}/workflows/group-ar/runs/{group_run}`

One group receivables check: each entity's data age and payments that probably belong to another entity's invoice

- Operation: `workflows_group_ar_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Answers: 200 `Envelope_GroupArRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [group-receivables.md](group-receivables.md)

### `GET /v1/workspace/{workspace}/workflows/group-ar/statements/{party}`

One group customer's statement: open invoices of every entity, aged per currency From the latest finished group receivables run that covers the customer.

- Operation: `workflows_group_ar_statement_get`
- Access: user token; permission `integration.view`
- Path: `party`
- Query: `as_of`
- Answers: 200 `Envelope_GroupArStatement`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [group-receivables.md](group-receivables.md)

### `GET /v1/workspace/{workspace}/workflows/ic-bills`

List intercompany bill proposals One proposal per posted intercompany invoice: the draft bill Sayla would create in the other entity.

- Operation: `workflows_ic_bills_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-13 proposal lists stay on the Office screen (contracts §16.14)
- Query: `status`, `page`, `page_size`
- Answers: 200 `Paginated_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-bills.md](ic-bills.md)

### `POST /v1/workspace/{workspace}/workflows/ic-bills/scan`

Read intercompany invoices now

- Operation: `workflows_ic_bills_scan`
- Access: user token; permission `integration.approve`
- Rule: Internal: WF-13 scans run on schedule or from the Office screen (contracts §16.14)
- Body: `IcBillScanRequest` as application/json
- Answers: 202 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-bills.md](ic-bills.md)

### `GET /v1/workspace/{workspace}/workflows/ic-bills/{proposal}`

One intercompany invoice and the draft bill Sayla proposes for it Lines, mapped ids, the untaxed amount copied exactly, the live gate of the target, and the execution once approved.

- Operation: `workflows_ic_bills_get`
- Access: user token; permission `integration.view`
- Path: `proposal`
- Answers: 200 `Envelope_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-bills.md](ic-bills.md)

### `POST /v1/workspace/{workspace}/workflows/ic-bills/{proposal}/submit`

Ask another person to approve a draft bill in the other entity Repeat the target entity and amount shown.

- Operation: `workflows_ic_bills_submit`
- Access: user token; permission `integration.approve`
- Path: `proposal`
- Headers: `Idempotency-Key`
- Body: `IcBillSubmitRequest` as application/json
- Answers: 200 `Envelope_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-bills.md](ic-bills.md)

### `GET /v1/workspace/{workspace}/workflows/ic-orders`

List intercompany order proposals One proposal per confirmed purchase order to an intercompany vendor: the draft sales order Sayla would create in the seller entity at the purchase order's price.

- Operation: `workflows_ic_orders_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-16 proposal lists stay on the Office screen (contracts §16.14)
- Query: `status`, `page`, `page_size`
- Answers: 200 `Paginated_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-orders.md](ic-orders.md)

### `POST /v1/workspace/{workspace}/workflows/ic-orders/scan`

Read intercompany purchase orders now

- Operation: `workflows_ic_orders_scan`
- Access: user token; permission `integration.approve`
- Rule: Internal: WF-16 scans run on schedule or from the Office screen (contracts §16.14)
- Body: `IcOrderScanRequest` as application/json
- Answers: 202 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-orders.md](ic-orders.md)

### `GET /v1/workspace/{workspace}/workflows/ic-orders/{proposal}`

One intercompany purchase order and the draft sales order Sayla proposes for it Lines, mapped ids, the untaxed amount copied exactly from the purchase order, the live gate of the seller's ERP, and the execution once approved.

- Operation: `workflows_ic_orders_get`
- Access: user token; permission `integration.view`
- Path: `proposal`
- Answers: 200 `Envelope_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-orders.md](ic-orders.md)

### `POST /v1/workspace/{workspace}/workflows/ic-orders/{proposal}/submit`

Ask another person to approve a draft sales order in the seller entity Repeat the target entity and amount shown.

- Operation: `workflows_ic_orders_submit`
- Access: user token; permission `integration.approve`
- Path: `proposal`
- Headers: `Idempotency-Key`
- Body: `IcOrderSubmitRequest` as application/json
- Answers: 200 `Envelope_IcProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [ic-orders.md](ic-orders.md)

### `GET /v1/workspace/{workspace}/workflows/ic-recon/runs`

Intercompany checks, newest first

- Operation: `workflows_ic_recon_runs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-09 run list is not an assistant tool; native Office use only
- Query: `page`, `page_size`
- Answers: 200 `Paginated_IcReconRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [intercompany.md](intercompany.md)

### `POST /v1/workspace/{workspace}/workflows/ic-recon/runs`

Do two entities agree on their intercompany balance? Reads both entities' intercompany ledger lines up to the period end (reads only, one read per entity), matches them and opens a review case per difference.

- Operation: `workflows_ic_recon_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `IcReconRunRequest` as application/json
- Answers: 202 `Envelope_IcReconRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [intercompany.md](intercompany.md)

### `GET /v1/workspace/{workspace}/workflows/ic-recon/runs/{group_run}`

One intercompany check: each entity's data age, net per currency, differences

- Operation: `workflows_ic_recon_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Query: `result`
- Answers: 200 `Envelope_IcReconRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [intercompany.md](intercompany.md)

### `GET /v1/workspace/{workspace}/workflows/in-transit/runs`

In-transit checks, newest first

- Operation: `workflows_in_transit_runs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: Office history panel
- Query: `page`, `page_size`
- Answers: 200 `Paginated_InTransitRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md)

### `POST /v1/workspace/{workspace}/workflows/in-transit/runs`

What is on the way between our entities? Reads each entity's shipments to and receipts from its group partners (reads only, one read per entity).

- Operation: `workflows_in_transit_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `InTransitRunRequest` as application/json
- Answers: 202 `Envelope_InTransitRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md)

### `GET /v1/workspace/{workspace}/workflows/in-transit/runs/{group_run}`

One in-transit check: each entity's data age, shipped, received and open per line

- Operation: `workflows_in_transit_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Query: `state`
- Answers: 200 `Envelope_InTransitRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [in-transit.md](in-transit.md)

### `GET /v1/workspace/{workspace}/workflows/incidents`

List workflow incidents

- Operation: `workflows_incidents_list`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Query: `status`, `kind`, `category`, `page`, `page_size`
- Answers: 200 `Paginated_IncidentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/incidents/{incident}`

Get a workflow incident Adds the watched `expectation` and the run's `timeline` (readable `summary`).

- Operation: `workflows_incidents_get`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Path: `incident`
- Answers: 200 `Envelope_IncidentDetail`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/incidents/{incident}/resolve`

Resolve an incident Not the requester of the linked request.

- Operation: `workflows_incidents_resolve`
- Access: user token; permission `integration.reconcile`
- Rule: integration.reconcile; four-eyes: the requester of the linked approval request gets 403 four_eyes_required; reconciled needs a verified read-back
- Path: `incident`
- Headers: `Idempotency-Key`
- Body: `IncidentResolveRequest` as application/json
- Answers: 200 `Envelope_IncidentResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/incidents/{incident}/verify`

Check the other system now One read-back of the watched record.

- Operation: `workflows_incidents_verify`
- Access: user token; permission `integration.reconcile`
- Rule: integration.reconcile; 409 already resolved; 422 when nothing can be verified
- Path: `incident`
- Headers: `Idempotency-Key`
- Answers: 200 `Envelope_IncidentDetail`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/item-onboarding`

List item onboarding proposals

- Operation: `workflows_item_onboarding_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-15 new item onboarding list is not an assistant tool; native Office use only
- Query: `status`, `page`, `page_size`
- Answers: 200 `Paginated_ItemProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [item-onboarding.md](item-onboarding.md)

### `POST /v1/workspace/{workspace}/workflows/item-onboarding`

Propose one new item for several ERPs Saves a Sayla draft only; nothing is written to an ERP.

- Operation: `workflows_item_onboarding_create`
- Access: user token; permission `integration.approve`
- Headers: `Idempotency-Key`
- Body: `ItemProposalInput` as application/json
- Answers: 201 `Envelope_ItemProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [item-onboarding.md](item-onboarding.md)

### `GET /v1/workspace/{workspace}/workflows/item-onboarding/{proposal}`

One item proposal: each entity's target, gate, execution and record

- Operation: `workflows_item_onboarding_get`
- Access: user token; permission `integration.view`
- Path: `proposal`
- Answers: 200 `Envelope_ItemProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `POST /v1/workspace/{workspace}/workflows/item-onboarding/{proposal}/submit`

Send an item proposal for another person's approval The body repeats the entities the caller saw (every target not blocked).

- Operation: `workflows_item_onboarding_submit`
- Access: user token; permission `integration.approve`
- Path: `proposal`
- Headers: `Idempotency-Key`
- Body: `ItemSubmitInput` as application/json
- Answers: 200 `Envelope_ItemProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: spec only (`openapi.json`)

### `GET /v1/workspace/{workspace}/workflows/matches`

List PO, receipt and bill matches Latest comparison per purchase order; read-only.

- Operation: `workflows_matches_list`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Query: `pair`, `result`, `page`, `page_size`
- Answers: 200 `Paginated_MatchSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [matching.md](matching.md)

### `GET /v1/workspace/{workspace}/workflows/matches/{po_ref}`

Get one PO's match

- Operation: `workflows_matches_get`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Path: `po_ref`
- Answers: 200 `Envelope_MatchDetail`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [matching.md](matching.md)

### `POST /v1/workspace/{workspace}/workflows/matches/{po_ref}/rerun`

Read and compare a PO again

- Operation: `workflows_matches_rerun`
- Access: user token; permission `integration.view`
- Rule: Queues a read job only; backend rechecks integration.view and 404s a PO never matched in this workspace
- Path: `po_ref`
- Answers: 202 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [matching.md](matching.md)

### `GET /v1/workspace/{workspace}/workflows/replenishment`

List replenishment proposals One proposal per Odoo reorder rule that needs stock; the cost is an estimate.

- Operation: `workflows_replenishment_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-06 routes are not assistant tools; native Office use only
- Query: `pair`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_ReplenishProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [replenishment.md](replenishment.md)

### `POST /v1/workspace/{workspace}/workflows/replenishment/scan`

Read Odoo reorder rules now

- Operation: `workflows_replenishment_scan`
- Access: user token; permission `integration.approve`
- Rule: Internal: WF-06 routes are not assistant tools; native Office use only
- Body: `ReplenishScanRequest` as application/json
- Answers: 202 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [replenishment.md](replenishment.md)

### `POST /v1/workspace/{workspace}/workflows/replenishment/{proposal}/acknowledge`

Acknowledge NetSuite stock on order

- Operation: `workflows_replenishment_acknowledge`
- Access: user token; permission `integration.approve`
- Rule: Internal: WF-06 routes are not assistant tools; native Office use only
- Path: `proposal`
- Headers: `Idempotency-Key`
- Body: `AcknowledgeRequest` as application/json
- Answers: 200 `Envelope_ReplenishProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [replenishment.md](replenishment.md)

### `POST /v1/workspace/{workspace}/workflows/replenishment/{proposal}/submit`

Ask for approval of a proposal

- Operation: `workflows_replenishment_submit`
- Access: user token; permission `integration.approve`
- Rule: Internal: WF-06 routes are not assistant tools; native Office use only
- Path: `proposal`
- Headers: `Idempotency-Key`
- Answers: 201 `Envelope_ProposalSubmitted`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [replenishment.md](replenishment.md)

### `GET /v1/workspace/{workspace}/workflows/returns`

List customer return proposals

- Operation: `workflows_returns_list`
- Access: user token; permission `integration.view`
- Rule: Internal: WF-22 customer return list is not an assistant tool; native Office use only
- Query: `status`, `page`, `page_size`
- Answers: 200 `Paginated_ReturnProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-returns.md](customer-returns.md)

### `POST /v1/workspace/{workspace}/workflows/returns`

Propose a customer return: return receipt in the stock ERP, credit note in the selling ERP Saves a Sayla draft only; nothing is written to an ERP.

- Operation: `workflows_returns_create`
- Access: user token; permission `integration.approve`
- Headers: `Idempotency-Key`
- Body: `ReturnProposalInput` as application/json
- Answers: 201 `Envelope_ReturnProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-returns.md](customer-returns.md)

### `GET /v1/workspace/{workspace}/workflows/returns/{proposal}`

One customer return: lines, credit total, and each step's gate, execution and document

- Operation: `workflows_returns_get`
- Access: user token; permission `integration.view`
- Path: `proposal`
- Answers: 200 `Envelope_ReturnProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-returns.md](customer-returns.md)

### `POST /v1/workspace/{workspace}/workflows/returns/{proposal}/submit`

Send a customer return for another person's approval The body repeats the two entities the caller saw.

- Operation: `workflows_returns_submit`
- Access: user token; permission `integration.approve`
- Path: `proposal`
- Headers: `Idempotency-Key`
- Body: `ReturnSubmitInput` as application/json
- Answers: 200 `Envelope_ReturnProposal`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [customer-returns.md](customer-returns.md)

### `GET /v1/workspace/{workspace}/workflows/runs`

List workflow runs `status` takes one status or a comma-separated list.

- Operation: `workflows_runs_list`
- Access: user token; permission `integration.view`
- Query: `definition`, `status`, `page`, `page_size`
- Answers: 200 `Paginated_WorkflowRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `GET /v1/workspace/{workspace}/workflows/runs/{run}`

Get a workflow run with its steps

- Operation: `workflows_runs_get`
- Access: user token; permission `integration.view`
- Path: `run`
- Answers: 200 `Envelope_WorkflowRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `POST /v1/workspace/{workspace}/workflows/runs/{run}/cancel`

Cancel a workflow run Stops the run.

- Operation: `workflows_runs_cancel`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `run`
- Headers: `Idempotency-Key`
- Body: `WorkflowReasonRequest` as application/json
- Answers: 200 `Envelope_WorkflowRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `POST /v1/workspace/{workspace}/workflows/runs/{run}/resume`

Mark a hand-off or a wait done

- Operation: `workflows_runs_resume`
- Access: user token; permission `integration.manage`
- Rule: Internal: WF-07 publish, resume, cancel and admin routes are not assistant tools; native Office use only
- Path: `run`
- Headers: `Idempotency-Key`
- Body: `WorkflowReasonRequest` as application/json
- Answers: 200 `Envelope_WorkflowRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [orchestration.md](orchestration.md)

### `GET /v1/workspace/{workspace}/workflows/stock-checks`

List stock checks

- Operation: `workflows_stock_checks_list`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Query: `pair`, `page`, `page_size`
- Answers: 200 `Paginated_StockCheck`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock-checks.md](stock-checks.md)

### `POST /v1/workspace/{workspace}/workflows/stock-checks`

Run a stock check now Read-only.

- Operation: `workflows_stock_checks_create`
- Access: user token; permission `integration.view`
- Rule: Queues a read job only; backend rechecks integration.view and the pair's workspace
- Headers: `Idempotency-Key`
- Body: `StockCheckRequest` as application/json
- Answers: 202 `Envelope_StockCheckCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock-checks.md](stock-checks.md)

### `GET /v1/workspace/{workspace}/workflows/stock-checks/{stock_check}`

Get one stock check with its lines

- Operation: `workflows_stock_checks_get`
- Access: user token; permission `integration.view`
- Rule: Read-only on this workspace's own check results; backend rechecks integration.view and the workspace
- Path: `stock_check`
- Query: `result`
- Answers: 200 `Envelope_StockCheck`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [stock-checks.md](stock-checks.md)

### `GET /v1/workspace/{workspace}/workflows/vendor-dedupe/runs`

Group vendor checks, newest first

- Operation: `workflows_vendor_dedupe_runs_list`
- Access: user token; permission `integration.view`
- Rule: Internal: Office history panel
- Query: `page`, `page_size`
- Answers: 200 `Paginated_VendorDedupeRunSummary`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [vendor-dedupe.md](vendor-dedupe.md)

### `POST /v1/workspace/{workspace}/workflows/vendor-dedupe/runs`

Is the same supplier bill in two entities? Reads every entity's suppliers, supplier bank records and bills (reads only, one read per entity).

- Operation: `workflows_vendor_dedupe_runs_create`
- Access: user token; permission `integration.view`
- Headers: `Idempotency-Key`
- Body: `VendorDedupeRunRequest` as application/json
- Answers: 202 `Envelope_VendorDedupeRunCreated`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `UnprocessableBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [vendor-dedupe.md](vendor-dedupe.md)

### `GET /v1/workspace/{workspace}/workflows/vendor-dedupe/runs/{group_run}`

One group vendor check: each entity's data age, links to confirm, possible duplicate bills

- Operation: `workflows_vendor_dedupe_runs_get`
- Access: user token; permission `integration.view`
- Path: `group_run`
- Answers: 200 `Envelope_VendorDedupeRun`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [vendor-dedupe.md](vendor-dedupe.md)

## workspaces

### `GET /v1/workspace/{workspace}`

Get the workspace record

- Operation: `workspaces_get`
- Access: user token; permission `workspace.get`
- Answers: 200 `Envelope_WorkspaceRecordResource`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 409 `MessageBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [workspaces.md](workspaces.md), [analytics.md](analytics.md)

### `POST /v1/workspace/{workspace}/update`

Update the company profile (send only changed fields)

- Operation: `workspaces_update`
- Access: user token; permission `workspace.update`
- Body: `WorkspaceProfilePatch` as application/json
- Answers: 200 `MessageBody`, 400 `MessageBody`, 401 `MessageBody`, 403 `MessageBody`, 404 `MessageBody`, 408 `MessageBody`, 409 `MessageBody`, 413 `MessageBody`, 422 `ValidationErrorBody`, 429 `MessageBody`, 500 `MessageBody`, 503 `MessageBody`
- Contract: [workspaces.md](workspaces.md), [product-fields.md](product-fields.md)
