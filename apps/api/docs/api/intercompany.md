# Group entities and intercompany reconciliation (WF-09)

Contracts §16.4, §16.6, §16.7, §16.11. Read-only: nothing is written to any ERP. All amounts are decimal strings computed in SQL; nothing is converted between currencies.

## Group entities (Y1)

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/entities` | `integration.view` | — | `{"data":[Entity]}` | 403 |
| POST | `/v1/workspace/{workspace}/group/entities` | `integration.manage` | `{"entities":[EntityInput]}` | `{"message":"ok"}` | 409 `entity_in_use`, 422 |
| GET | `/v1/workspace/{workspace}/group/entities/{entity}/counterparties` | `integration.view` | — | `{"data":[Counterparty]}` | 404 |
| POST | `/v1/workspace/{workspace}/group/entities/{entity}/counterparties` | `integration.manage` | `{"counterparties":[CounterpartyInput]}` | `{"message":"ok"}` | 404, 422 |

- POST entities replaces the whole registry by `(connection_id, scope_ref)`: listed rows are inserted or updated, absent rows are removed. Removing an entity that a group run already used answers 409 `entity_in_use` ("Pause it instead.").
- `scope_ref`: Odoo company id (digits), NetSuite subsidiary id (digits), ERPNext company (equals the connection's `config.company`), Zoho organization (equals the connection's `config.organization_id`), Sayla Office `office`. Errors are on `entities.<i>.scope_ref`.
- A counterparty row says how another entity appears in this entity's books: `partner_ext_id` and the receivable and/or payable account ids. It must be another entity of the same workspace. Sayla never guesses it.

## Intercompany runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/ic-recon/runs` | `integration.view` | `{"entity_id","counterparty_entity_id","period_end"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404, 422 `entity_not_active`, 422 `counterparty_not_set`, 422 fields |
| GET | `/v1/workspace/{workspace}/workflows/ic-recon/runs/{group_run}?result=` | `integration.view` | — | `{"data":IcReconRun}` | 404, 422 `result` |
| GET | `/v1/workspace/{workspace}/workflows/ic-recon/runs?page=&page_size=` | `integration.view` | — | paginated summaries | — |

- A second POST with the same entities and period end while a run is still going answers 202 with that run's id.
- `counterparty_not_set`: both directions must be declared, each with at least one account.
- The job `wf09_run` reads each side once (one `ext_read_runs` row per entity), lines posted on or before `period_end + window_days` (5).
- Matching, in one SQL insert: 1) same currency, amount (side b negated) and normalised reference; 2) same currency and amount, dates within the window. A pair with exactly one line after the period end is `timing`. Leftovers: `unverifiable` when a side is documents only (Zoho), `currency_differs` when the same reference sits on the other side in another currency, else `unmatched`. A line after the period end that matches nothing is dropped.
- `net`: per currency, `side_a`, `side_b` and `difference = side_a + side_b`, over lines dated on or before the period end.
- `sources`: each entity's `status`, `reason` (`entity_paused`, `connection_inactive`, `not_supported`, `row_ceiling`, `page_limit`, `read_failed`) and `as_of` (when its data was read).
- One review case per `unmatched` / `currency_differs` / `unverifiable` line (`ic_unmatched`, `ic_currency_differs`, `ic_unverifiable`), subject `ic:<entity>:<counterparty>:<line ext_id>`, on the entity whose books hold the line. Cases are decided through `/review-cases`; a later fully succeeded run that no longer shows the line closes it as `resolved_verified`.
- Until live gates W2-L1..L3 pass, screens and voice say "checked against documented API".
