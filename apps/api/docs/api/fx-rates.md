# Exchange-rate consistency across ERPs (WF-21)

Contracts §16.6, §16.7, §16.11. Read-only: Sayla never picks, writes or pushes a rate (D-W19). Rates, spreads and tolerances are compared in SQL `numeric`.

## Tolerances

| Method | Path | Body | Success | Errors |
|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/fx-tolerances` | — | `{"data":[FxTolerance]}` | 403 (`integration.view`), 404 |
| POST | `/v1/workspace/{workspace}/group/fx-tolerances` | `{"tolerances":[{"base_ref","quote_ref","tolerance_pct"}]}` | `{"message":"ok"}` | 403 (`integration.manage`), 404, 422 |

- Full replace by pair; pairs left out are removed. No row for a pair = the entities' rates must be equal.
- `tolerance_pct`: decimal string or number, 0 to 100, at most 8 decimals; default 0. It is the highest spread allowed, `(highest − lowest) / lowest × 100`. A tolerance set for `USD/KES` also applies when `KES/USD` is compared.
- 422: blank code, a code over 64 characters or with `/`, base equal to quote, the same pair twice (either way round), more than 50 tolerances.

```json
{ "base_ref": "USD", "quote_ref": "KES", "tolerance_pct": "0.5" }
```

## Runs

| Method | Path | Body | Success | Errors |
|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/fx-rates/runs` | `{"rate_date","pairs":[{"base_ref","quote_ref"}]?}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 403, 422 |
| GET | `/v1/workspace/{workspace}/workflows/fx-rates/runs/{group_run}` | — | `{"data":FxRatesRun}` | 403, 404 |
| GET | `/v1/workspace/{workspace}/workflows/fx-rates/runs?page=&page_size=` | — | paginated summaries (`differs` = pairs beyond tolerance) | 403 |

- All need `integration.view`. A second POST with the same date and pairs while one runs answers with that run (job `wf21_run`, `group:<workspace>`).
- `rate_date` `YYYY-MM-DD` is required. `pairs` (1..50) is optional; without it the run compares the tolerance pairs plus every other pair an entity has a rate for (base = the code that is no entity's functional currency, else the first alphabetically).
- Each entity is read once (one read run, its `as_of` shown in `sources`): Odoo `res.currency.rate` of the company (and shared rows) named `rate_date`; ERPNext `Currency Exchange` dated `rate_date` (rows for both buying and selling); Zoho `GET /settings/currencies` rows whose `effective_date` is `rate_date` (current rate only; orientation documented contract only); NetSuite `currencyRate` effective on `rate_date` (documented contract only until W2-L2). Office entities are `skipped` / `not_supported`.
- Each rate is stored as read (`currency_rate` record: `item_ref` `<from>/<to>` = "1 from = amount to", G10) and normalised in SQL to "1 base = rate quote": the pair's own orientation first, else `1 / rate` of the inverse record.
- Line state per entity: `missing` (no rate that date), else over the rates present `equal`, `within_tolerance` or `differs`. Pair state: `differs` before `missing` before `within_tolerance` before `equal`. `spread_pct` rounded to 4 places, null with fewer than two rates.
- One review case per pair and date beyond tolerance: `workflow_key` `wf21_fx_rates`, reason `fx_rate_differs`, `subject_ref` `fx:<base>/<quote>:<rate_date>`, on the first differing entity by name; evidence `summary`, `record_ids`, `rates`. Missing rates are listed, never cased. A later fully succeeded run that compares two or more rates of the pair within tolerance moves the case to `resolved_verified`. A partial run leaves cases open.
- Cases show in `review_cases_list` to `integration.view`.

```json
{ "group_run_id": "…", "status": "succeeded", "rate_date": "2026-11-30",
  "sources": [ { "entity_id": "…", "entity_label": "Retail", "status": "succeeded", "reason": null, "as_of": "…" } ],
  "pairs": [ { "base_ref": "EUR", "quote_ref": "KES", "spread_pct": "2.0408", "state": "differs",
               "rates": [ { "entity_id": "…", "rate": "140", "state": "differs" },
                          { "entity_id": "…", "rate": "142.8571428571428571", "state": "differs" } ],
               "case_id": "…" } ] }
```
