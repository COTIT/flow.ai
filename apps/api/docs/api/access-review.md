# Access review across ERPs (WF-19)

Contracts §16.5, §16.6, §16.7, §16.11. Read-only: nothing is written to any ERP. Every route needs `integration.manage` (D-W17).

## Rights and rules

| Method | Path | Body | Success | Errors |
|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/access-rights` | — | `{"data":{"rights":[AccessRight],"rules":[ConflictRule]}}` | 403, 404 |
| POST | `/v1/workspace/{workspace}/group/access-rights` | `{"rights":[{"label","grants":[{"entity_id","grant_ext_id"}]}],"rules":[{"right_a","right_b","label"}]}` | `{"message":"ok"}` | 403, 404, 422 |

- Full replace. A right is kept by its label (case ignored), so a kept label keeps its id. A rule names two rights of the same body by label and is kept by that pair (stored with `right_a_id < right_b_id`).
- `grant_ext_id` is the ERP's own id: Odoo group id, ERPNext role, Zoho role, NetSuite role id. One `(entity, grant)` gives one right only.
- 422: missing or blank label (1..200), the same right twice, a rule naming an unknown right or one right twice, the same pair twice, an entity of another group, more than 100 rights, groups per right or rules.
- Removing a right or rule removes its past lines; open cases of a removed rule move to `superseded`.
- An entity with grants is history: removing it from the registry answers 409 `entity_in_use`.

```json
{ "rights": [ { "id": "…", "label": "Creates vendor", "grants": [ { "entity_id": "…", "grant_ext_id": "12" } ] } ],
  "rules": [ { "id": "…", "right_a_id": "…", "right_b_id": "…", "label": "Vendor and payment" } ] }
```

## Runs

| Method | Path | Body | Success | Errors |
|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/access-review/runs` | `{}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 403, 422 (body not an object) |
| GET | `/v1/workspace/{workspace}/workflows/access-review/runs/{group_run}` | — | `{"data":AccessReviewRun}` | 403, 404 |
| GET | `/v1/workspace/{workspace}/workflows/access-review/runs?page=&page_size=` | — | paginated summaries (`conflicts` count) | 403 |

- One run reads every entity of the workspace. A second POST while one runs answers 202 with that run's id. With no entity the run finishes `failed` at once.
- Sources: a paused entity is `skipped` / `entity_paused`, a switched-off connection `connection_inactive`, a Sayla Office entity `not_supported`.
- Job `wf19_run` (`dedupe_key = <group_run_id>`, `concurrency_key = group:<workspace>`), on demand only.

## What one run reads (`user_grant` records, one `ext_read_runs` row per entity)

One record per user × group: `ext_id` `<user>:<group>`, `parent_ext_id` = user id, `state` `active` / `inactive`, raw = user name, e-mail, group name only. A user with no group gives no record.

| ERP | Read |
|---|---|
| Odoo 19 | `res.users` of the entity's company (`company_ids`), archived users too, internal only (`share = false`), field `group_ids` (renamed from `groups_id` in 19, A-Q9); `res.groups` names |
| ERPNext | `User` with `user_type = System User` (not Administrator, Guest), each User doc for its `roles` child table (`Has Role`) |
| Zoho Inventory | `GET /users`, `user_role` (a label), `status` |
| NetSuite | `employee` (active) of the subsidiary, read with `expandSubResources=true` for the `roles` sublist (`selectedRole`). UNVERIFIED (W2-L12): the run says `ns_roles_label: "documented contract only"` when the group has a NetSuite entity |

## People and conflicts

- Person links (Y2, kind `person`): SQL equality on e-mail domain + normalised name (upper case, spaces, dots and dashes removed) of each entity's latest WF-19 read; a party is created only for a key two or more entities share. Links stay `suggested` until a person decides them with `POST /group/parties/{party}/links/{link}/decide` (D-W08, never auto-confirmed). A person can also be linked by hand (`POST /group/parties`, kind `person`).
- A conflict line = one confirmed person holding both rights of a rule through **active** users of this run's reads, in one entity or several. Inactive users are excluded in SQL. A user with no confirmed person link is not reviewed.
- One review case per line: reason `access_conflict`, subject `access:<person party>:<rule>`, on the first entity of the line by name, evidence `record_ids`, `summary` (person · rule) and `entity_count`. A later fully succeeded run that no longer shows it closes it as `resolved_verified`.
- `review_cases_list` / `review_cases_get` / `review_cases_decide` show WF-19 cases only to callers with `integration.manage`; `?workflow_key=wf19_access_review` without it answers 403, one case 404 (§16.6).

## AccessReviewRun

```json
{ "group_run_id": "…", "status": "running|succeeded|partial|failed", "sources": [GroupRunSource],
  "ns_roles_label": "documented contract only|null", "suggested_links": 2,
  "lines": [ { "person_party_id": "…", "person_label": "Jane Achieng", "rule_id": "…", "rule_label": "Vendor and payment",
               "grants": [ { "entity_id": "…", "grant_ext_id": "12", "user_ext_id": "7" } ], "case_id": "…|null" } ] }
```

Until live gates pass, screens and voice say "checked against documented API".
