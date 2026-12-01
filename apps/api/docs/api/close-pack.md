# Group chart and group close pack (WF-12)

Contracts §16.7, §16.11. Read-only: nothing is written to any ERP. All amounts are decimal strings computed in SQL; nothing is converted between currencies (D-W04, D-W09). The pack is labelled "management pack; not audited consolidation".

## Group chart (Y5)

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/accounts` | `integration.view` | — | `{"data":[GroupAccount]}` | 403 |
| POST | `/v1/workspace/{workspace}/group/accounts` | `integration.manage` | `{"accounts":[{"code","name","class","active"?}]}` | `{"message":"ok"}` | 409 `entity_in_use`, 422 |
| GET | `/v1/workspace/{workspace}/group/entities/{entity}/account-map` | `integration.view` | — | `{"data":[{"account_ext_id","group_account_id"}]}` | 404 |
| POST | `/v1/workspace/{workspace}/group/entities/{entity}/account-map` | `integration.manage` | `{"maps":[{"account_ext_id","group_account_id"}]}` | `{"message":"ok"}` | 404, 422 |

- POST accounts replaces the chart by `code` (1..32 chars, unique); `class` is `asset`, `liability`, `equity`, `income` or `expense`. Removing an account that is mapped or used in a pack answers 409 `entity_in_use`.
- POST account-map replaces one entity's map. `account_ext_id` is the account id as the pack lists it (Odoo account id, ERPNext account name, NetSuite account id, Office account code); each `group_account_id` must be an account of this workspace (422 `maps.<i>.group_account_id`). Sayla never guesses a mapping.

## Close packs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/close-packs` | `integration.view` | `{"period_end"}` + `Idempotency-Key` | 202 `{"data":{"close_pack_id"}}` | 422 `entity_not_active` (no active entity), 422 fields |
| GET | `/v1/workspace/{workspace}/workflows/close-packs/{close_pack}` | `integration.view` | — | `{"data":ClosePack}` | 404 |
| GET | `/v1/workspace/{workspace}/workflows/close-packs/{close_pack}/csv` | `integration.view` | — | `text/csv` | 404 |

- A second POST for the same period end while a pack is still reading answers 202 with that pack's id.
- The job `wf12_run` reads every active entity once (one `ext_read_runs` row each): Odoo posted `account.move.line` of the company (`balance`, company currency), ERPNext `GL Entry` of the company (company-currency debit/credit, not cancelled), NetSuite SuiteQL posted accounting lines of the subsidiary (columns UNVERIFIED, W2-L2), Office the accounting trial-balance port. Zoho Inventory has no ledger: `not_supported`. ERP lines carry the entity's declared functional currency.
- Per entity account and currency the closing balance is summed in SQL into `close_pack_lines` (debit or credit, zero balances left out), with the group account mapped at that moment or none.
- Entity `status`: `missing` (not read in full: skipped, failed, or cut at the row ceiling), `unbalanced` (debits ≠ credits in a currency; shown, left out of the totals), `unmapped` (a balance without a group account; listed in `unmapped_accounts`, kept in the totals under no group account), else `fetched`.
- Pack `status`: `ready` when every entity is `fetched`, else `collecting`. A later pack of the same period whose balances differ for an entity read in both marks earlier packs `stale`. `run_status` is the group run (`running` while reading).
- `totals`: `GROUP BY` group account and currency at read time, over `fetched` and `unmapped` entities.
- `eliminations`: per entity pair, the newest finished WF-09 run of the same period end, its `matched` side-a lines summed per currency. `ic_recon_run_id` is that WF-09 group run id. A list only; Sayla posts nothing (D-W10). `open_ic_cases` counts open WF-09 cases of runs for that period end.
- CSV columns `group_account_code,group_account_name,currency,debit,credit`: the `totals` rows in the same order (`Unmapped` as the name of the row without a group account).
- No review cases (W-18). Until live gates W2-L1..L3 pass, screens and voice say "checked against documented API".
