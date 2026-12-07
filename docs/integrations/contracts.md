# WF-01 frozen contracts (Wave 0)

Status: **frozen** for children C1, C2, C3a, C3b, C4a, C4b and C5. Source: `docs/integrations/PLAN.md` rev 2 with the REV 3 and REV 4 amendments. Where they conflict, the later amendment wins, and this file follows it.

- **Change rule:** a child that needs a different name, column, enum value, route or JSON field asks the parent. The child does not change it locally. The parent edits this file, bumps the version line below and tells every affected child.
- **Version:** `contracts v1.3 (2026-12-01)`: v1.2 (v1.1 plus §11) plus §12..§15 (providers, WF-08) and §16 (wave 2 frozen names).
- **Facts rule:** every repo convention below cites `path:line`, read on base `45ca23d9f`. Paths are relative to `apps/api/` unless they start with `apps/`, `packages/` or `docs/`. Anything not checked is marked **OPEN** and listed in §9.
- **Provider wording:** Odoo and NetSuite field, model and error names appear only inside `src/integrations/providers/*` and are "per R1" (`docs/integrations/facts/*.md`). Shared code, tables and JSON use the neutral names below.

---

## 1. Repo conventions this contract relies on (verified)

| # | Convention | Evidence |
|---|---|---|
| K1 | Ids are `uuid PRIMARY KEY DEFAULT uuidv7()` (PG18 built-in). | `migrations/20261020060110_init_auth.up.sql:2,6` |
| K2 | Each tenant table has `workspace_id uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE` and `CONSTRAINT <table>_workspace_id_id_key UNIQUE (workspace_id, id)`. Child tables point at it with a composite FK `FOREIGN KEY (workspace_id, x_id) REFERENCES x (workspace_id, id)`, so the database refuses a cross-workspace reference. | `docs/api/conventions.md` "Tables"; `migrations/20261115100000_accounting_core.up.sql:48,68,101-103` |
| K3 | Member references use `FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_members (workspace_id, user_id)`. Audit rows that must outlive a membership use `REFERENCES users (id)`. | `migrations/20261020214853_warehouses.up.sql:46-51`; `migrations/20261109130000_farm_supply_corrections.up.sql:58` |
| K4 | Workspaces are soft-deleted (`deleted_at`), so a blanket "no UPDATE/DELETE" trigger does not block tenant cleanup. | `migrations/20261020060110_init_auth.up.sql:29` |
| K5 | Append-only tables use `BEFORE UPDATE OR DELETE … FOR EACH ROW EXECUTE FUNCTION <fn>()`, where the fn raises `ERRCODE = 'restrict_violation'`. | `migrations/20261101120000_farm_supply.up.sql:62-70`; `migrations/20261109130000_farm_supply_corrections.up.sql:81-88` |
| K6 | Four-eyes enforced in the schema: `CHECK (decided_by <> requested_by)` plus a composite FK to the request's `(id, requested_by)`. | `migrations/20261109130000_farm_supply_corrections.up.sql:52-62` |
| K7 | Enums are `text NOT NULL CHECK (col IN (...))`. `updated_at` is set by the repo SQL (`updated_at = now()`); there is no trigger. | `migrations/20261115100000_accounting_core.up.sql:40-47`; 63 files under `src/` contain `updated_at = now()` |
| K8 | Reversible migration pairs `YYYYMMDDHHMMSS_<name>.{up,down}.sql`, created with `sqlx migrate add -r`. The latest on base is `20261115140000_inventory_valuation`. | `.claude/skills/verzo-360-api/SKILL.md:86`; `ls migrations` |
| K9 | Routes are `/v1/workspace/{workspace}/<resource>[/{id}]`. The `#[utoipa::path]` path omits the `/v1` prefix, which is added by `.nest("/v1", v1)`. Update is `POST /{id}`, with no PUT or PATCH. | `docs/api/conventions.md` "Routes and errors"; `src/lib.rs:164`; `src/modules/farm_supply_corrections/handlers.rs:27` |
| K10 | Response shapes: create `201 {"data":{"<x>_id":"<uuid>"}}`; get `{"data":{…}}`; list `{"data":[…],"meta":{current_page,from,last_page,per_page,to,total}}`; update and delete `{"message":"ok"}`. Paging `page`/`page_size` defaults to 50 with a max of 100. | `docs/api/conventions.md` "Routes and errors", "Lists"; `src/http/list.rs:43-60`; `src/http/response.rs:11-30` |
| K11 | Guard order: 401, then 404 (outsider, or a malformed or unknown workspace), then 403 (inactive member or missing permission via `Can<P>`), then 422. An unknown or foreign `{id}` is 404 with `The requested resource could not be found.` | `src/http/workspace.rs:1-3,58-93,115-125`; `src/error.rs:85-87,278-282` |
| K12 | Permission markers: `permissions! { X => "group.action" }` plus `Can<X>`. A rule that depends on the row uses `access.allows(name)`. | `src/http/workspace.rs:52-55,96-139`; `src/modules/accounting/handlers.rs:32-38` |
| K13 | The permission catalog `GROUPS` is sorted (groups, then actions). `tests/api/permissions.rs:74` pins `api_enforced.len() == 258`. | `src/modules/permissions/catalog.rs:9,250-264,275-292`; `tests/api/permissions.rs:73-77` |
| K14 | Error bodies: `{"message"}`. A stable machine code uses `AppError::Reason { status, code: &'static str, message }`, which renders `{"message","code"}`. 422 field errors render `{"message","errors":{field:[…]}}`. | `src/error.rs:78-84,215-230,273-277`; `src/modules/accounting/service.rs:26-58` |
| K15 | `Idempotency-Key` (1-255 visible chars) uses extractor `idempotency::Keyed<T>`. The answer is stored in the write's transaction and replayed byte for byte. Same key with another body → 422 `Idempotency-Key reused with different request payload`. No header means no dedupe. The SPA helper is `useIdempotencyKey()`. | `src/idempotency.rs:1-7,25-27,82-131,146,212-250`; `packages/api-client/src/idempotency.ts:1-21` |
| K16 | Jobs: kind const + `KINDS` + `dispatch` arm; recurring kinds go in `SCHEDULES: [Schedule; N]` (global, fixed interval, dedupe `schedule:<name>`). `NewJob{concurrency_key, dedupe_key, max_attempts}`. `Claimed.token` = `jobs.locked_by`, a fresh token per claim. | `src/jobs/kinds.rs:1-2,21-63,65,87-140,170-213`; `src/jobs/scheduler.rs:58-65`; `src/jobs/repo.rs:20-75`; `migrations/20261023073000_jobs.up.sql:1-4,20-23` |
| K17 | `jobs.concurrency_key` is unique among running jobs across **all** workspaces. `dedupe_key` is unique per workspace among queued and running jobs. `jobs` has no index on `locked_by`; `jobs_running_idx` is `(workspace_id) WHERE status='running'`. | `migrations/20261023073000_jobs.up.sql:57-64` |
| K18 | Credentials: `CredentialKey::seal(workspace, path, plain)` / `open(…)`, XChaCha20-Poly1305 with AAD = workspace + path. `workspace_credentials` has PK `(workspace_id, path)`, a fixed path CHECK list, and `PATHS` mirrored and pinned by a test that counts the paths. GET prints the mask `********`. | `src/crypto.rs:19,66-114`; `migrations/20261021151609_credentials.up.sql:5-22`; `src/modules/settings/credentials.rs:5-56` |
| K19 | Outbound HTTP goes through `Outbound::send` (DNS guard against private and metadata addresses). | `src/outbound.rs:28,43` |
| K20 | Provider precedent: an enum with one variant per adapter and `async fn` methods; no `async_trait` crate and no trait objects. Errors are a small `thiserror` enum. | `src/payments/mod.rs:113-165`; `Cargo.toml` (no `async-trait`); edition 2024 (`Cargo.toml:4`) |
| K21 | Layers per module: `mod.rs, routes.rs, handlers.rs, service.rs, repo.rs, dto.rs, model.rs`, created only as needed. API docs go in `apps/api/docs/api/<feature>.md` (the folder exists: 67 files incl. `conventions.md`, `settings.md`, `jobs.md`), with entries in `apps/api/CHANGELOG.md`. There is no repo-root `docs/api/`. | `.claude/skills/verzo-360-api/SKILL.md:28-56,91-96`; `ls apps/api/docs/api` |
| K22 | Routes are mounted in `openapi::private()` with `.merge(<module>::routes::private())`. Each module's `routes.rs` lists `routes!(handlers::x)`. | `src/openapi.rs:140-251`; `src/modules/farm_supply_corrections/routes.rs:8-15` |
| K23 | Generated client: `apps/api/openapi.json` comes from `pnpm --filter @verzo/api openapi`, then `orval` writes `packages/api-client/src/generated/*`. | `apps/api/package.json:10`; `packages/api-client/orval.config.ts:7,10`; `packages/api-client/package.json:11-12` |
| K24 | Shared UI exports are `@verzo/ui/components/*` → `src/components/*.tsx`. `Notice{variant: info\|success\|warning\|error, title, children?, action?, live?}` and `EmptyState{title, description?, action?, icon?}`. | `packages/ui/package.json:2,41-47`; `packages/ui/src/components/notice.tsx:10,35-48`; `packages/ui/src/components/empty-state.tsx:6-19` |
| K25 | Quantities and rates are `numeric(24,8)`, stored as `Decimal` and rendered as JSON strings. Stored totals are `bigint` minor units (`i64`). | `docs/api/conventions.md` "Money and decimals" |

---

## 2. Tables

General rules for every table below: K1 id, K2 `workspace_id` + `<t>_workspace_id_id_key`, `created_at timestamptz NOT NULL DEFAULT now()`, plus `updated_at timestamptz NOT NULL DEFAULT now()` on mutable tables (K7). Text columns carry a `char_length` CHECK, shown as `text(a..b)`. "AO" = append-only trigger per K5.

### 2.1 C1 migration `<ts>_integrations.{up,down}.sql`

**`integration_connections`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | K1, K2 |
| provider | text | no | `CHECK (provider IN ('odoo','netsuite'))` |
| label | text(1..100) | no | |
| config | jsonb | no | `jsonb_typeof = 'object'`, ≤ 16 KiB; non-secret; validated per provider in Rust (§4.5) |
| status | text | no | `CHECK IN ('draft','active','degraded','unauthorized','expired','disconnected')`, default `'draft'` |
| status_reason | text(1..200) | yes | stable code (§3.6) |
| credential_expires_at | timestamptz | yes | user-entered |
| last_probe | jsonb | yes | `[CapabilityCheck]` (§4.3), array |
| last_probe_at | timestamptz | yes | |
| created_by | uuid | no | `REFERENCES users (id)` (K3 audit) |
| created_at, updated_at | timestamptz | no | |

Indexes: `UNIQUE (workspace_id, provider, lower(label))` named `integration_connections_label_key`.

**`integration_secrets`** (resolves D6; see §9 O-1)
| column | type | null | rule |
|---|---|---|---|
| workspace_id | uuid | no | |
| connection_id | uuid | no | FK `(workspace_id, connection_id) → integration_connections (workspace_id, id) ON DELETE CASCADE` |
| name | text | no | `CHECK (name IN ('api_key','private_key'))` |
| key_id | text | no | `CHECK (key_id ~ '^[0-9a-f]{16}$')` (copied from K18) |
| sealed | bytea | no | `CHECK (octet_length(sealed) BETWEEN 40 AND 16040)` (values ≤ 4000 chars, PEM) |
| updated_by | uuid | yes | `REFERENCES users (id) ON DELETE SET NULL` |
| created_at, updated_at | timestamptz | no | |

PK `(connection_id, name)`. Seal path = `integration:<connection_id>:<name>`, passed to `CredentialKey::seal(workspace_id, path, plain)`.

**`integration_pairs`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK (workflow_key IN ('wf01_purchase'))` |
| source_connection_id, target_connection_id | uuid | no | composite FKs to `integration_connections` |
| status | text | no | `CHECK IN ('draft','active','paused')`, default `'draft'` |
| paused_reason | text(1..200) | yes | `CHECK ((status = 'paused') = (paused_reason IS NOT NULL))` |
| config | jsonb | no | object: `{poll_minutes:int 1..1440 (default 5), backfill_days:int 0..365 (default 0), full_scan_minutes:int 15..1440 (default 60), succeeded_watch_days:int 1..365 (default 30), tax_tolerance_minor:int ≥0 (default 0), default_locations:{<subsidiary target_id>: <location target_id>}}`, validated in Rust |
| activated_at | timestamptz | yes | backfill anchor |
| last_polled_at, last_swept_at, last_full_scan_at | timestamptz | yes | scheduler stamps (§6) |
| created_by | uuid | no | `REFERENCES users (id)` |
| created_at, updated_at | timestamptz | no | |

Indexes: `UNIQUE (workspace_id, workflow_key, source_connection_id, target_connection_id)`; `CHECK (source_connection_id <> target_connection_id)`.

**`integration_mappings`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| pair_id | uuid | no | FK `(workspace_id, pair_id) → integration_pairs ON DELETE CASCADE` |
| entity | text | no | `CHECK IN ('company','vendor','product','uom','currency','user','location')` |
| source_id | text(1..100) | no | external id as text |
| target_id | text(1..100) | no | for `user`: a member's `users.id` uuid as text; the service checks it is an active member |
| source_label, target_label | text(0..200) | yes | display only |
| created_by, updated_by | uuid | no / yes | `REFERENCES users (id)` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (pair_id, entity, source_id)`.

**`integration_poll_cursors`**: `workspace_id`, `connection_id` (composite FK, CASCADE), `stream text(1..100)`, `cursor_ts timestamptz NOT NULL`, `cursor_id bigint NOT NULL DEFAULT 0`, `updated_at`. PK `(connection_id, stream)`. WF-01 stream name: `wf01_purchase:<pair_id>`.

**`external_links`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| correlation_id | text | no | `CHECK (correlation_id ~ '^vz-[0-9a-f]{32}$')` |
| source_connection_id | uuid | no | composite FK |
| source_model | text(1..100) | no | |
| source_id | text(1..100) | no | |
| target_connection_id | uuid | no | composite FK |
| target_type | text(1..100) | no | |
| target_id | text(1..100) | yes | `CHECK ((state = 'linked') <= (target_id IS NOT NULL))` |
| state | text | no | `CHECK IN ('pending','linked','conflict')` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, correlation_id)`.

### 2.2 C2 migration `<ts>_approvals_workflows.{up,down}.sql`

**`approval_policies`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK IN ('wf01_purchase')` |
| currency_ref | text(1..64) | no | (O-3) |
| threshold_minor | bigint | no | `CHECK (threshold_minor >= 0)` |
| active | boolean | no | default true |
| created_by | uuid | no | `REFERENCES users (id)` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, workflow_key, currency_ref) WHERE active`. There is no `approver_permission` column; see the rule in §3.1 (O-2).

**`approval_requests`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK IN ('wf01_purchase')` |
| pair_id | uuid | no | composite FK → `integration_pairs` |
| subject_ref | text(1..300) | no | `odoo:<connection_id>:purchase.order:<id>` for WF-01 |
| revision | integer | no | `CHECK (revision >= 1)` |
| fingerprint | text | no | `CHECK (fingerprint ~ '^[0-9a-f]{64}$')` |
| snapshot | jsonb | no | §5.4, ≤ 256 KiB. Holds every mapped **target id**, the `mapping_ids`, and the target connection, so C4b's `mapping_changed` check compares snapshot vs current mappings without other data |
| amount_minor | bigint | no | untaxed, `CHECK (amount_minor >= 0)` |
| currency_ref | text(1..64) | no | |
| currency_decimals | smallint | no | `CHECK (currency_decimals BETWEEN 0 AND 6)` |
| required_permission | text | yes | `CHECK IN ('integration.approve','integration.approve_high')`; NULL only while `blocked` |
| requester_user_id | uuid | yes | `REFERENCES users (id)`; NULL → blocked `no_requester` |
| status | text | no | `CHECK IN ('blocked','pending','approved','rejected','returned','invalidated')` |
| blocked_reasons | text[] | no | default `'{}'`; `CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0))`; codes per §3.1 |
| decided_by | uuid | yes | `REFERENCES users (id)`; `CHECK (decided_by IS NULL OR decided_by <> requester_user_id)` |
| decided_at | timestamptz | yes | `CHECK ((status IN ('approved','rejected','returned')) = (decided_by IS NOT NULL AND decided_at IS NOT NULL))` |
| invalidated_reason | text | yes | `CHECK ((status = 'invalidated') = (invalidated_reason IS NOT NULL))`; codes §3.1 |
| resubmitted_by | uuid | yes | `REFERENCES users (id)`; set when a same-fingerprint revision was created by an explicit resubmit |
| created_at, updated_at | timestamptz | no | |

Indexes:
- `UNIQUE (workspace_id, workflow_key, subject_ref) WHERE status IN ('blocked','pending','approved')` (`approval_requests_one_live`). R3-§4 keeps it; note that `approved` stays live forever, so a later revision of the same subject while approved is handled per R3-§5, never by a second live row.
- `UNIQUE (workspace_id, workflow_key, subject_ref, revision)`
- `UNIQUE (id, requester_user_id)` (four-eyes FK target, K6)
- list: `(workspace_id, status, id DESC)`

**`approval_decisions`** (AO)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| request_id | uuid | no | composite FK → `approval_requests` |
| requester_user_id | uuid | no | FK `(request_id, requester_user_id) → approval_requests (id, requester_user_id)` (K6) |
| actor_user_id | uuid | no | `REFERENCES users (id)`; `CHECK (actor_user_id <> requester_user_id)` |
| decision | text | no | `CHECK IN ('approve','reject','return')` |
| comment | text(0..2000) | yes | `CHECK (decision = 'approve' OR comment IS NOT NULL)` |
| fingerprint_seen | text | no | 64 hex |
| permission_used | text | no | `integration.approve` or `integration.approve_high` |
| created_at | timestamptz | no | `DEFAULT clock_timestamp()` |

Index: `UNIQUE (request_id)`. A request gets at most one decision; the CAS in §3.1 decides the race and this index is the backstop.

**`workflow_executions`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| approval_request_id | uuid | no | composite FK; `UNIQUE (approval_request_id)` |
| workflow_key | text | no | `CHECK IN ('wf01_purchase')` |
| correlation_id | text | no | `^vz-[0-9a-f]{32}$`; `UNIQUE (workspace_id, correlation_id)` |
| status | text | no | `CHECK IN ('queued','running','blocked','awaiting_reconciliation','cancelled','succeeded','succeeded_with_variance','resolved_manual','failed')` |
| phase | text | no | `CHECK IN ('prechecking','write_intent','write_sent','verifying','done')`, default `'prechecking'` |
| reason | text(1..100) | yes | stable code (§3.2); required when status is `blocked`, `cancelled`, `failed` or `resolved_manual` |
| resolution | text | yes | `CHECK IN ('linked_with_differences','closed_no_po','variance_accepted')`; `CHECK ((status = 'resolved_manual') = (resolution IS NOT NULL))` |
| owner_token | uuid | yes | = the claiming job's `jobs.locked_by` (`Claimed.token`, K16). Set by claim or takeover only (SQL in §3.2); every later state write is fenced on it |
| remote_attempts | smallint | no | default 0; `CHECK (remote_attempts >= 0)` |
| manual_retry_grants | smallint | no | default 0; `CHECK (manual_retry_grants >= 0)` |
| error_class | text | yes | `CHECK IN ('transient','ambiguous','auth','permission','not_found','validation','conflict','unknown')` |
| error_detail | text(0..1000) | yes | readable, never a secret |
| target_ref | text(1..300) | yes | `netsuite:<connection_id>:purchaseOrder:<id>` for WF-01 |
| created_at, updated_at | timestamptz | no | |

CHECKs:
- `remote_attempts <= 1 + manual_retry_grants`
- `status <> 'cancelled' OR remote_attempts = 0` (I2)
- `status NOT IN ('succeeded','succeeded_with_variance') OR target_ref IS NOT NULL`
- `resolution IS DISTINCT FROM 'linked_with_differences' OR target_ref IS NOT NULL`

Indexes: `(workspace_id, status, id DESC)`; `(status) WHERE status IN ('queued','awaiting_reconciliation')` for sweeps.

I3 (`succeeded` ⇒ a `verify_match` event exists) is enforced in the C2 helper `finish_succeeded`, which inserts the event and updates status in one transaction. It is not a constraint.

**`workflow_execution_attempts`** (P-1; AO except set-once columns)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| execution_id | uuid | no | composite FK |
| attempt_no | smallint | no | `CHECK (attempt_no >= 1)`; `UNIQUE (execution_id, attempt_no)` |
| granted_by | uuid | yes | `REFERENCES users (id)`; `CHECK ((attempt_no = 1) = (granted_by IS NULL))` |
| grant_reason | text(1..1000) | yes | `CHECK ((granted_by IS NULL) = (grant_reason IS NULL))` |
| write_intent_at | timestamptz | no | default `clock_timestamp()`; the row insert **is** the write intent |
| sent_at | timestamptz | yes | set once |
| outcome | text | yes | `CHECK IN ('created','rejected','conflict','ambiguous','not_sent')`; set once |
| evidence | jsonb | yes | set once; `{http_status?, target_id?, location?, error_code?}` |

Trigger `workflow_execution_attempts_set_once`: UPDATE may only change `sent_at`, `outcome` or `evidence`, and only from NULL to a value; DELETE raises `restrict_violation` (K5 style).

Insert guard (C2 helper `begin_attempt`, one transaction with the CAS in §3.2):
- `attempt_no = remote_attempts + 1` of the locked execution row;
- `attempt_no <= 1 + manual_retry_grants`;
- every earlier attempt has `outcome IS NOT NULL`.

The same transaction sets `workflow_executions.remote_attempts = attempt_no` and `phase = 'write_intent'`.

**`workflow_events`** (AO)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| execution_id | uuid | yes | composite FK |
| approval_request_id | uuid | yes | composite FK; `CHECK (execution_id IS NOT NULL OR approval_request_id IS NOT NULL)` |
| attempt_no | smallint | yes | P-2 stale-worker evidence: set on `api_result` / `stale_worker_result` rows. Inserting an event needs **no** `owner_token` fence; only state writes on `workflow_executions` are fenced. |
| kind | text | no | `CHECK (kind ~ '^[a-z][a-z0-9_]{0,63}$')`; no list, like `jobs.kind` (K16); WF-01 kinds frozen in §3.7 |
| payload | jsonb | no | object, `octet_length(payload::text) <= 65536`; never secrets, headers or raw bodies |
| actor_kind | text | no | `CHECK IN ('user','system')` |
| actor_user_id | uuid | yes | `REFERENCES users (id)`; `CHECK ((actor_kind = 'user') = (actor_user_id IS NOT NULL))` |
| created_at | timestamptz | no | `clock_timestamp()` |

Index: `(execution_id, id)`, `(approval_request_id, id)`.

**`workflow_incidents`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| kind | text | no | `CHECK IN ('duplicate_obligation_risk','target_conflict','source_gone_after_execution','connection_unhealthy','odoo_control_drift','source_changed_during_write','source_changed_after_execution','tax_variance')` |
| subject_ref | text(1..300) | no | |
| pair_id, connection_id, approval_request_id, execution_id | uuid | yes | composite FKs |
| status | text | no | `CHECK IN ('open','resolved')` |
| detail | jsonb | no | object ≤ 16 KiB, readable facts only |
| resolved_by | uuid | yes | `REFERENCES users (id)` |
| resolved_at | timestamptz | yes | `CHECK ((status = 'resolved') = (resolved_by IS NOT NULL AND resolved_at IS NOT NULL))` |
| note | text(1..2000) | yes | required on resolve |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, kind, subject_ref, coalesce(execution_id, '00000000-0000-0000-0000-000000000000'::uuid)) WHERE status = 'open'` (`workflow_incidents_one_open`). A sweep that finds the same problem again does not open a second incident.

**`workflow_resolutions`** (AO)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| execution_id | uuid | yes | composite FK |
| incident_id | uuid | yes | composite FK; `CHECK (execution_id IS NOT NULL OR incident_id IS NOT NULL)` |
| action | text | no | `CHECK IN ('link_existing','allow_retry','close_no_po','accept_variance','reject_variance','retry_after_fix','resolve_incident')` |
| actor_user_id | uuid | no | `REFERENCES users (id)` |
| reason | text(1..2000) | no | |
| target_id | text(1..100) | yes | for `link_existing` |
| outcome | text(1..100) | no | resulting status/resolution, e.g. `succeeded`, `resolved_manual:linked_with_differences` |
| created_at | timestamptz | no | `clock_timestamp()` |

### 2.3 Migration order

C1 migration timestamp < C2 migration timestamp, because C2 references `integration_pairs`. Both must be later than `20261115140000` and than any M3 migration on main at merge time. The parent renumbers if needed (PLAN §10).

---

## 3. State machines

The column on the left of each table is the only writer allowed to make that move. A move not listed is refused (service error, never a silent no-op).

### 3.1 Approval request (`approval_requests.status`)

| from | to | trigger | writer |
|---|---|---|---|
| (new) | `blocked` | evaluate finds ≥1 reason | C4a `evaluate` via C2 `requests::upsert_revision` |
| (new) | `pending` | evaluate clean | same |
| `blocked` | `pending` | re-evaluate clean (sweep) | C4a via C2 `requests::unblock` |
| `blocked` | `blocked` | reasons changed | same (updates `blocked_reasons`) |
| `pending` | `approved` | approve decision | C2 decide (CAS) |
| `pending` | `rejected` | reject decision (comment required) | C2 decide |
| `pending` | `returned` | return decision (comment required) | C2 decide |
| `blocked`, `pending` | `invalidated` | source changed, cancelled, gone or ineligible | C4a sweep/poll via C2 `requests::invalidate` |
| `approved` (no execution row) | `invalidated` | same | same; takes `FOR UPDATE` on the request and refuses if an execution row exists |
| `approved` (execution `queued`/`prechecking`) | `invalidated` | executor pre-check sees source change | C4b only, same transaction as execution → `cancelled` |

Terminal: `rejected`, `returned`, `invalidated`.

Decide CAS (one transaction):
```sql
UPDATE approval_requests SET status = $to, decided_by = $actor, decided_at = now(), updated_at = now()
WHERE workspace_id = $ws AND id = $id AND status = 'pending' AND fingerprint = $fingerprint_seen
```
- If 0 rows change, re-read the row. Not pending → 409 `approval_already_decided`. Fingerprint differs → 409 `approval_stale`.
- Then INSERT `approval_decisions`. On `approve`, in the same transaction, INSERT `workflow_executions` (status `queued`) and call `workflows::dispatch::enqueue_execution` (§4.6).

Decide checks, in this order, after the K11 guards:
1. The actor is not `requester_user_id` → else 403 `four_eyes_required`. The owner gets no bypass.
2. The actor holds `required_permission`. For `integration.approve`, holding `integration.approve_high` also passes. Else 403 `This action is unauthorized.`
3. Then the CAS.

Required permission (D4):
- `amount_minor < threshold_minor` → `integration.approve`;
- otherwise → `integration.approve_high`.
- The comparison is done in SQL, against the active policy for `(workflow_key, currency_ref)`.

`blocked_reasons` codes, format `code[:entity[:source_id]]`:
- `unmapped:<company|vendor|product|uom|currency|user|location>:<source_id>`
- `no_policy:<currency_ref>`
- `no_requester`
- `no_eligible_approver`
- `amount_not_exact`
- `rate_precision`
- `untotalled_lines` (P2)
- `downpayment_line` (C6-O1: the request has an Odoo down-payment line, which WF-01 does not support; once per request)
- P1/P2 computation is **per R1 O6** (PLAN P-3). Only the codes are frozen; no rounding formula is.
- `connection_inactive:<connection_id>`

`invalidated_reason` codes: `source_changed`, `source_cancelled`, `source_gone`, `source_ineligible`.

Revisions (R3-§4): a new row gets `revision = max(revision for subject) + 1`.
- Poll with an unchanged fingerprint whose latest row is `rejected` or `returned` → no row; event `skipped_previously_decided`.
- Latest row `invalidated` → new revision allowed.
- `POST …/resubmit` creates a new revision with the same fingerprint and sets `resubmitted_by`.

### 3.2 Execution (`workflow_executions.status`)

| from | to | condition | writer |
|---|---|---|---|
| (new) | `queued` | approve | C2 decide |
| `queued` | `running` | claim CAS `WHERE status='queued'` sets `owner_token` | C4b via C2 `executions::claim` |
| `running` | `queued` | Transient **before** write intent; or 429 | C4b (fenced) |
| `running` | `blocked` | Auth, Permission, Validation, NotFound mapping, connection inactive, `mapping_changed`, `approver_revoked`, `rate_precision` (all before write intent; or a definite `rejected` outcome) | C4b (fenced) |
| `running` | `cancelled` | pre-check source change, `remote_attempts = 0` | C4b (fenced) + approval `invalidated` |
| `running` | `awaiting_reconciliation` | any re-entry with phase ≥ `write_intent` (W1); Ambiguous; Conflict; verify mismatch (V1/V2) | C4b (fenced) |
| `running` | `succeeded` | verify match (V1, V2, V3 within tolerance) | C4b via `finish_succeeded` |
| `running` | `succeeded_with_variance` | V1+V2 match, tax difference > tolerance | C4b; also opens `tax_variance` |
| `awaiting_reconciliation` | `succeeded` / `succeeded_with_variance` | reconcile finds the PO and it matches | C4b reconcile |
| `awaiting_reconciliation` | `queued` | human `allow_retry` (grant +1, phase → `prechecking`) | C2 resolve route |
| `awaiting_reconciliation` | `succeeded` | human `link_existing`, read-back matches | C2 route → C4b fn |
| `awaiting_reconciliation` | `resolved_manual` | `link_existing` mismatch (`linked_with_differences`), or `close_no_po` | C2 route (→ C4b fn for link) |
| `succeeded_with_variance` | `resolved_manual` | `accept_variance` (`variance_accepted`) | C2 route |
| `blocked` | `queued` | human `retry_after_fix`; all pre-checks rerun | C2 route |
| `queued`, `blocked` | `failed` | job attempts exhausted | C4b |

Terminal: `cancelled`, `succeeded`, `resolved_manual`, `failed`. `succeeded_with_variance` is open until reviewed. A `reject_variance` keeps the status and leaves the incident open.

`reason` codes:
- blocked: `connection_unauthorized`, `connection_expired`, `connection_inactive`, `permission_denied`, `validation_rejected`, `mapping_stale`, `mapping_changed`, `approver_revoked`, `rate_precision`, `untotalled_lines`, `downpayment_line`, `pair_paused`
- cancelled: `source_changed`
- failed: `attempts_exhausted`
- resolved_manual: copy of `resolution`

Takeover (P-2), the only other way to set `owner_token`:
```sql
UPDATE workflow_executions SET owner_token = $new, updated_at = now()
WHERE workspace_id = $ws AND id = $id AND status IN ('queued','running')
  AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.workspace_id = $ws AND j.locked_by = workflow_executions.owner_token
                  AND j.status = 'running' AND j.locked_until > now())
```
`j.workspace_id = $ws` is there so `jobs_running_idx` (K17) serves the probe. Every later write ends with `AND owner_token = $tok` (fencing).

### 3.3 Execution phase

```
prechecking ──begin_attempt (CAS + attempt row)──► write_intent ──HTTP bytes sent──► write_sent ──2xx id──► verifying ──match/mismatch──► done
```
- `allow_retry` puts the phase back to `prechecking`.
- W1: while phase ∈ {`write_intent`,`write_sent`,`verifying`} and the latest attempt has `outcome IS NULL`, the executor never POSTs; it goes to reconciliation.

### 3.4 Attempt outcome (`workflow_execution_attempts.outcome`)

`NULL` (in flight or unknown) → exactly one of:
- `created` (2xx with an id)
- `rejected` (definite 4xx validation, auth or permission)
- `conflict` (eid conflict, N3)
- `ambiguous` (timeout, 5xx after send, reset, or owner lost; set by reconcile or takeover)
- `not_sent` (proved no byte left)

The value is set once. `allow_retry` requires the latest outcome ∈ {`ambiguous`,`not_sent`,`rejected`}.

### 3.5 Incident

`open → resolved` (needs `integration.reconcile`, the actor is not the requester of the linked request, and `note` is required). There is no reopen; a recurrence opens a new row once the old one is resolved.

### 3.6 Connection status

| from | to | trigger | writer |
|---|---|---|---|
| (new) | `draft` | create | C1 |
| `draft`, `degraded`, `unauthorized`, `expired` | `active` | probe all-ok and expiry > 14 days away | C1 test route |
| `active` | `degraded` | probe partial / Permission error / expiry ≤ 14 days | C1 probe, C3 adapters via C1 `connections::mark` |
| any non-`disconnected` | `unauthorized` | Auth error after one refresh | same |
| any non-`disconnected` | `expired` | `credential_expires_at` < now (checked on probe and on every job start) | same |
| any | `disconnected` | `POST …/disconnect` | C1 |
| `disconnected` | `draft` | `POST …/{connection}` with new secret | C1 |

`status_reason` codes: `probe_failed:<capability_key>`, `credential_expiring`, `credential_expired`, `auth_failed`, `permission_denied`.

### 3.7 Pair status and WF-01 event kinds

Pair: `draft → active` (both connections `active` + WF-01 activation check); `active → paused` (control drift, connection not active, or manual); `paused → active` (same checks as activation).
- `paused_reason` codes: `odoo_control_drift`, `connection_inactive`, `manual`.

`workflow_events.kind` for WF-01:
- `trigger`, `snapshot`, `mapping_result`, `proposal`, `skipped_previously_decided`, `resubmitted`, `decision`, `invalidated`
- `claim`, `takeover`, `precheck_failed`, `write_intent`, `api_request`, `api_result`
- `verify_match`, `verify_mismatch`, `reconcile_check`, `stale_worker_result`, `incident_opened`, `resolution`

---

## 4. Rust contract

### 4.1 Module paths

```
src/integrations/mod.rs              C1  //! provider-agnostic glue
src/integrations/capability.rs       C1  CapabilityKey, CapabilityCheck, ErrorClass, DTOs, traits
src/integrations/connections/        C1  {mod,routes,handlers,service,repo,dto}.rs + secrets.rs
src/integrations/pairs/              C1  same layout
src/integrations/mappings/           C1  same layout
src/integrations/links.rs            C1
src/integrations/cursors.rs          C1
src/integrations/probe.rs            C1  probe runner + FakeProbe (cfg(test) / debug)
src/integrations/providers/mod.rs    C1  enums SourceClient / SinkClient (K20 style), arms added by C3
src/integrations/providers/odoo/     C3a {mod,client,source,probe,errors}.rs
src/integrations/providers/netsuite/ C3b {mod,auth,client,sink,probe,errors}.rs
src/modules/approvals/               C2  {mod,routes,handlers,service,repo,dto,model}.rs (requests, decisions, policies)
src/workflows/mod.rs                 C2
src/workflows/executions.rs          C2  claim, takeover, transition, begin_attempt, finish_succeeded
src/workflows/events.rs              C2  record_event
src/workflows/incidents.rs           C2  open (idempotent), resolve
src/workflows/dispatch.rs            C2  enqueue_execution(workflow_key) — arm body filled by C4b
src/workflows/routes.rs, handlers.rs, dto.rs   C2
src/workflows/wf01_purchase/         C4a {mod,poll,sweep,full_scan,fingerprint,evaluate,activation}.rs
                                     C4b {execute,reconcile,verify,link}.rs
```
`lib.rs` gets `mod integrations;` (C1) and `mod workflows;` (C2), private like `mod modules;` (`src/lib.rs:19`).

### 4.2 Shared types (`integrations/capability.rs`, C1)

```rust
/// Failure class of any provider call (PLAN §3, §6d).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass { Transient, Ambiguous, Auth, Permission, NotFound, Validation, Conflict, Unknown }

/// Provider error: class + readable, secret-free detail + provider code (per R1).
#[derive(Debug, Clone, thiserror::Error)]
#[error("{class:?}: {detail}")]
pub struct ProviderError { pub class: ErrorClass, pub detail: String, pub code: Option<String>, pub http_status: Option<u16> }

/// Static capability keys. No dynamic registry.
pub type CapabilityKey = &'static str;
pub const PURCHASE_REQUEST_LIST: CapabilityKey = "purchase_request.list";
pub const PURCHASE_REQUEST_READ: CapabilityKey = "purchase_request.read";
pub const SOURCE_CONTROLS_READ: CapabilityKey = "source_controls.read";   // R3-§2 / O5
pub const PURCHASE_ORDER_FIND: CapabilityKey = "purchase_order.find_by_external_id";
pub const PURCHASE_ORDER_CREATE: CapabilityKey = "purchase_order.create";
pub const PURCHASE_ORDER_READ: CapabilityKey = "purchase_order.read";
pub const AUTH_TOKEN: CapabilityKey = "auth.token";                       // NetSuite M2M
pub const ODOO_CAPABILITIES: &[CapabilityKey] = &[PURCHASE_REQUEST_LIST, PURCHASE_REQUEST_READ, SOURCE_CONTROLS_READ];
pub const NETSUITE_CAPABILITIES: &[CapabilityKey] = &[AUTH_TOKEN, PURCHASE_ORDER_FIND, PURCHASE_ORDER_CREATE, PURCHASE_ORDER_READ];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CapabilityCheck { pub key: String, pub ok: bool, pub error_class: Option<ErrorClass>, pub detail: Option<String> }

/// Exact money: integer minor units of `currency_ref`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Money { pub minor: i64, pub currency_ref: String }

pub struct SourceRef { pub id: String, pub changed_at: chrono::DateTime<chrono::Utc> }
pub struct Cursor { pub ts: chrono::DateTime<chrono::Utc>, pub id: i64 }
pub struct Page<T> { pub items: Vec<T>, pub next: Option<Cursor> }

/// Neutral purchase request (WF-01 source). Decimals are exact (`rust_decimal`).
pub struct PurchaseRequest {
    pub id: String, pub state: SourceState, pub company_id: String, pub vendor_id: String,
    pub currency_id: String, pub currency_ref: String, pub currency_decimals: u8,
    pub buyer_id: Option<String>, pub location_id: Option<String>, pub date_order: Option<String>,
    pub lines: Vec<RequestLine>, pub amount_untaxed: Decimal, pub amount_tax: Decimal, pub amount_total: Decimal,
    pub labels: std::collections::BTreeMap<String, String>, // "vendor:<id>" → display name, when the source gives one
}
pub enum SourceState { Draft, Sent, ToApprove, Confirmed, Cancelled, Other(String) }
pub struct RequestLine {
    pub id: String, pub product_id: String, pub uom_id: String, pub quantity: Decimal, pub price_unit: Decimal,
    pub subtotal: Decimal, pub tax_ids: Vec<String>, pub date_planned: Option<String>,
    pub downpayment: bool, // C6-O1: Odoo `is_downpayment`; product_id/uom_id are "" when the line has none
}
pub struct SourceControls { pub company_id: String, pub two_step: bool, pub threshold_zero: bool } // R3-§2

/// What Flow sends (values from the snapshot, ids already mapped).
pub struct NewPo { pub external_id: String, pub vendor_id: String, pub subsidiary_id: String,
                   pub currency_id: String, pub location_id: Option<String>, pub lines: Vec<NewPoLine> }
pub struct NewPoLine { pub item_id: String, pub unit_id: Option<String>, pub quantity: Decimal, pub rate: Decimal }
/// What the target reports (read-back for verify).
pub struct TargetPo { pub id: String, pub external_id: Option<String>, pub vendor_id: String, pub subsidiary_id: String,
                      pub currency_id: String, pub lines: Vec<NewPoLine>, pub untaxed: Option<Decimal>, pub tax: Option<Decimal> }
pub enum CreateOutcome { Created { id: String, location: Option<String> }, Ambiguous(ProviderError), Rejected(ProviderError), Conflict(ProviderError) }
```
Timestamps are `chrono` (`Cargo.toml:13`). Secrets in memory are `modules::auth::token::PlainSecret` (`src/modules/auth/token.rs:11`).

### 4.3 Traits

The repo has no trait-object or `async_trait` precedent (K20). The traits are therefore static-dispatch only; the call site holds the provider enum.

```rust
pub trait PurchaseRequestSource {
    async fn list_changed(&self, company_ids: &[String], cursor: &Cursor, limit: u32) -> Result<Page<SourceRef>, ProviderError>;
    async fn list_eligible_ids(&self, company_id: &str, after_id: i64, limit: u32) -> Result<Vec<String>, ProviderError>; // full scan
    /// Absent ids are returned in `.1` (gone).
    async fn read(&self, ids: &[String]) -> Result<(Vec<PurchaseRequest>, Vec<String>), ProviderError>;
    async fn read_controls(&self, company_ids: &[String]) -> Result<Vec<SourceControls>, ProviderError>;
}
pub trait PurchaseOrderSink {
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError>;
    async fn create(&self, po: &NewPo) -> CreateOutcome;
    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError>;
}
pub trait ConnectionProbe {
    async fn test(&self) -> Vec<CapabilityCheck>;
}
```
- `providers/mod.rs` (C1) declares `pub enum SourceClient { Odoo(odoo::Client) }` and `pub enum SinkClient { NetSuite(netsuite::Client) }`, which impl the traits by delegation (K20). C3a and C3b each add their variant and arm.
- Builders: `SourceClient::for_connection(ctx: &ConnCtx, row: &ConnectionRow) -> Result<Self, ProviderError>`. `ConnCtx` holds `Outbound`, `Arc<CredentialKey>` and `PgPool`.
- Fakes are in-process axum servers (PLAN §8). The real clients point at them, so there is no fake variant in production code. C1's `FakeProbe` is test-only.

### 4.4 C1 service API used by others

- `connections::load(db, ws, id) -> ConnectionRow`
- `connections::mark(db, ws, id, status, reason)`: the only status writer outside the C1 routes.
- `secrets::open(key, ws, connection_id, name) -> PlainSecret`. Never logged; `PlainSecret` per SKILL §5.
- `mappings::resolve(db, pair_id, entity, &[source_id]) -> BTreeMap<source_id, target_id>`
- `pairs::load_active(db) -> Vec<PairRow>`
- `pairs::set_status(db, ws, pair, status, reason)`
- `cursors::get/advance(tx, connection_id, stream, Cursor)`: advance only inside the page's transaction.
- `links::upsert(tx, ws, correlation_id, …, state)`

### 4.5 Connection config (non-secret, `config` jsonb)

- **odoo:** `{ "base_url": "https://…" (no path, https, passes Outbound), "database": string|null }`. Secret: `api_key`.
- **netsuite:** `{ "rest_domain": "<host>", "environment": "production"|"sandbox", "client_id": string, "certificate_id": string, "alg": "ES256" }`. Secret: `private_key` (PEM, EC P-256 per R3-D10).
- Any other key → 422.

### 4.6 C2 helpers used by C4

All of these take `&mut PgConnection` (inside the caller's transaction) unless noted:
- `requests::upsert_revision(tx, NewRevision) -> RequestRow`
- `requests::invalidate(tx, ws, id, reason)`
- `requests::unblock(tx, ws, id, required_permission)`
- `requests::set_blocked(tx, ws, id, reasons)`
- `executions::claim(db, ws, id, token) -> bool`
- `executions::takeover(db, ws, id, token) -> bool`
- `executions::transition(db, ws, id, token, from: &[Status], to, Patch) -> bool`: row-count checked and fenced. `Patch{reason, error_class, error_detail, target_ref, phase}`.
- `executions::begin_attempt(tx, ws, id, token, granted: Option<(Uuid, String)>) -> Option<i16>`: `None` means no POST.
- `executions::record_attempt_result(db, ws, id, attempt_no, sent_at, outcome, evidence)`: allowed for stale workers, set-once.
- `executions::finish_succeeded(tx, ws, id, token, target_ref, variance: bool)`: writes `verify_match` first (I3).
- `events::record(conn, ws, EventRef, kind, payload, actor)`
- `incidents::open(conn, ws, kind, subject_ref, refs, detail)`: idempotent through `workflow_incidents_one_open`.
- `dispatch::enqueue_execution(tx, workflow_key, execution_id)`: C2 ships the match with arm `"wf01_purchase" => Ok(())`; C4b replaces that arm body with the job enqueue (§6).

---

## 5. HTTP contract

All paths below are relative to `/v1` (K9). All `{id}` path params are uuids; a malformed, unknown or other-workspace id → 404 (K11). The `#[utoipa::path]` tags are `integrations`, `approvals` and `workflows`.

### 5.1 Permissions (C1 edits the catalog)

Add group `"integration"` with actions `["approve","approve_high","manage","reconcile","view"]` to `GROUPS` in sorted position (K13). Update the header comment counts and `tests/api/permissions.rs:74` from 258 to **263**.
- C1 marker types: `IntegrationView`, `IntegrationManage` (`src/integrations/*/handlers.rs`).
- C1 adds **all five** names (incl. `approve`, `approve_high`, `reconcile`) so C2 only uses them. Team grants are checked against the catalog (`catalog::assignable`, `src/modules/permissions/catalog.rs:250`), so C2 cannot grant unknown names. C1 makes the catalog change (catalog.rs + `tests/api/permissions.rs:74`) its **first standalone commit** and tells the parent; the parent cherry-picks that commit onto C2's branch. C2 never edits catalog.rs itself.
- C2 marker types: `IntegrationView`, `IntegrationReconcile`, `IntegrationManage` (`src/modules/approvals/handlers.rs`, `src/workflows/handlers.rs`). Approve and approve_high are row-dependent and use `access.allows` (K12).

### 5.2 Integrations (C1)

| method + path | permission | body | success | errors |
|---|---|---|---|---|
| GET `/workspace/{workspace}/integrations/connections` | view | — | list of `Connection` | |
| POST `/workspace/{workspace}/integrations/connections` | manage | `ConnectionInput` | 201 `{"data":{"connection_id"}}` | 422 fields, 422 `NO_KEY` text (K18), 422 label taken |
| GET `/workspace/{workspace}/integrations/connections/{connection}` | view | — | `{"data":Connection}` | 404 |
| POST `/workspace/{workspace}/integrations/connections/{connection}` | manage | `ConnectionInput` (patch; secret `"********"` keeps the stored one; a changed `base_url`/`rest_domain` with the mask → 422 `Enter this credential again.` as K18 `BOUND`) | `{"message":"ok"}` | 404, 422 |
| POST `/workspace/{workspace}/integrations/connections/{connection}/test` | manage | — | `{"data":Connection}` (with new `last_probe`) | 404 |
| POST `/workspace/{workspace}/integrations/connections/{connection}/disconnect` | manage | — | `{"message":"ok"}` | 404 |
| GET `/workspace/{workspace}/integrations/pairs` | view | — | list of `Pair` | |
| POST `/workspace/{workspace}/integrations/pairs` | manage | `PairInput` | 201 `{"data":{"pair_id"}}` | 422 (wrong provider per side) |
| GET/POST `/workspace/{workspace}/integrations/pairs/{pair}` | view / manage | — / `PairInput` patch | `{"data":Pair}` / `{"message":"ok"}` | 404 |
| POST `/workspace/{workspace}/integrations/pairs/{pair}/activate` | manage | — | `{"data":Pair}` | 422 `connection_not_active`, 422 `source_controls_unmet` (detail lists companies) |
| POST `/workspace/{workspace}/integrations/pairs/{pair}/pause` | manage | — | `{"data":Pair}` | |
| GET `/workspace/{workspace}/integrations/pairs/{pair}/mappings?entity=&page=&page_size=` | view | — | list of `Mapping` | 422 unknown entity |
| POST `/workspace/{workspace}/integrations/pairs/{pair}/mappings` | manage | `{entity, source_id, target_id, source_label?, target_label?}` upsert by `(entity, source_id)` | 201 `{"data":{"mapping_id"}}` | 422 (`user` target not an active member) |
| DELETE `/workspace/{workspace}/integrations/pairs/{pair}/mappings/{mapping}` | manage | — | `{"message":"ok"}` | 404 |

Delete uses HTTP `DELETE`, as `src/modules/currencies/handlers.rs:145` does.

JSON:
```jsonc
// Connection
{ "id": "uuid", "provider": "odoo|netsuite", "label": "…", "status": "draft|active|degraded|unauthorized|expired|disconnected",
  "status_reason": "code|null", "config": { … §4.5 … }, "secrets": { "api_key": "********" | null },   // null = none stored
  "credential_expires_at": "rfc3339|null", "last_probe": [CapabilityCheck] | null, "last_probe_at": "rfc3339|null",
  "created_at": "rfc3339", "updated_at": "rfc3339" }
// ConnectionInput
{ "provider": "odoo|netsuite" /* create only */, "label": "…", "config": { … }, "secrets": { "api_key"|"private_key": "plain|********" },
  "credential_expires_at": "rfc3339|null" }
// CapabilityCheck
{ "key": "purchase_request.read", "ok": true, "error_class": "auth|…|null", "detail": "readable|null" }
// Pair
{ "id", "workflow_key": "wf01_purchase", "source_connection_id", "target_connection_id", "status": "draft|active|paused",
  "paused_reason": "code|null", "config": { … §2.1 … }, "activated_at", "last_polled_at", "created_at", "updated_at" }
// Mapping
{ "id", "pair_id", "entity", "source_id", "target_id", "source_label", "target_label", "updated_at" }
```

### 5.3 Approvals (C2)

| method + path | permission | body | success | errors |
|---|---|---|---|---|
| GET `/workspace/{workspace}/approvals/requests?workflow_key=&status=&scope=all\|mine\|decidable&page=&page_size=` | member; `scope=all` needs any of view/approve/approve_high/reconcile/manage; without it the scope is forced to `mine` | — | list of `ApprovalRequest` (summary, no `snapshot.lines`) | 422 unknown status |
| GET `/workspace/{workspace}/approvals/requests/{request}` | same visibility rule, else 404 | — | `{"data":ApprovalRequest}` full | 404 |
| POST `/workspace/{workspace}/approvals/requests/{request}/approve` | row rule §3.1 | `{"fingerprint":"64hex","comment":string?}` + `Idempotency-Key` | `{"data":ApprovalRequest}` | 403 `four_eyes_required`, 403, 404, 409 `approval_already_decided`, 409 `approval_stale` |
| POST `/workspace/{workspace}/approvals/requests/{request}/reject` | same | `{"fingerprint","comment"}` (comment required) | same | + 422 comment |
| POST `/workspace/{workspace}/approvals/requests/{request}/return` | same | same | same | same |
| POST `/workspace/{workspace}/approvals/requests/{request}/resubmit` | the requester or `integration.manage` | `{"comment":string?}` + `Idempotency-Key` | 201 `{"data":{"approval_request_id"}}` | 409 `approval_not_resubmittable` (latest is not rejected/returned, or not the latest revision) |
| GET `/workspace/{workspace}/approvals/policies` | view | — | list of `Policy` | |
| POST `/workspace/{workspace}/approvals/policies` | manage | `{workflow_key, currency_ref, threshold_minor}` | 201 `{"data":{"policy_id"}}` | 422 duplicate active |
| POST `/workspace/{workspace}/approvals/policies/{policy}` | manage | `{threshold_minor?, active?}` | `{"message":"ok"}` | |

`scope=decidable` = pending requests where the caller passes §3.1 checks 1-2.

```jsonc
// ApprovalRequest
{ "id", "workflow_key": "wf01_purchase", "pair_id", "subject_ref", "revision": 1, "fingerprint": "64hex",
  "status": "blocked|pending|approved|rejected|returned|invalidated",
  "blocked_reasons": [ { "code": "unmapped", "entity": "vendor", "source_id": "42" } ],  // parsed from text[]
  "invalidated_reason": "code|null",
  "amount": { "minor": 123456, "currency_ref": "EUR", "decimals": 2 },
  "required_permission": "integration.approve|integration.approve_high|null",
  "requester": { "user_id", "name" } | null,
  "decision": { "decision": "approve|reject|return", "actor": { "user_id", "name" }, "comment", "created_at" } | null,
  "can_decide": true,                                   // §3.1 checks 1-2 for the caller, so the UI hides buttons
  "execution": ExecutionSummary | null,                 // separate from approval status (PLAN test 23)
  "open_incidents": [ { "id", "kind" } ],
  "snapshot": Snapshot,                                 // detail only
  "target_provider": "netsuite|office|null",            // the pair's target connection (§15.5), so texts name it
  "created_at", "updated_at" }
```

### 5.4 Snapshot JSON v1 (written by C4a, read by C2, C4b and C5)

```jsonc
{ "v": 1,
  "source": { "connection_id", "model": "purchase.order", "id": "17", "name": "P00017" | null, "state": "draft|sent" },
  "target": { "connection_id", "record_type": "purchaseOrder" },
  "company":  { "source_id", "target_id", "label" },     // target_id = subsidiary
  "vendor":   { "source_id", "target_id", "label" },
  "currency": { "source_id", "target_id", "ref": "EUR", "decimals": 2 },
  "location": { "source_id": null, "target_id", "label" } | null,
  "requester": { "source_id", "user_id" } | null,
  "lines": [ { "source_line_id", "product": { "source_id", "target_id", "label" }, "uom": { "source_id", "target_id", "label" },
               "quantity": "3.00000000", "price_unit": "0.33300000", "subtotal_minor": 100, "date_planned": "…" | null } ],
  "amount_untaxed_minor": 100, "amount_tax_minor": 21, "amount_total_minor": 121,
  "tax_note": "odoo_estimate_target_calculates",
  "mapping_ids": { "<entity>:<source_id>": "<mapping uuid>" } }
```
- A `target_id` is `null` only when the request is `blocked`.
- Decimals are strings (K25). `label` may be null (source display names are per R1).

### 5.5 Workflows (C2 routes; C4b fills `link_existing`)

| method + path | permission | body | success | errors |
|---|---|---|---|---|
| GET `/workspace/{workspace}/workflows/executions?workflow_key=&status=&page=&page_size=` | view | — | list of `Execution` | |
| GET `/workspace/{workspace}/workflows/executions/{execution}` | view | — | `{"data":Execution}` + `attempts`, `events`, `resolutions` | 404 |
| POST `/workspace/{workspace}/workflows/executions/{execution}/retry` | manage | `{"reason"}` + `Idempotency-Key` | `{"data":Execution}` | 409 `execution_state_changed` (not `blocked`) |
| POST `/workspace/{workspace}/workflows/executions/{execution}/resolve` | reconcile, not the requester | `{"action":"link_existing\|allow_retry\|close_no_po\|accept_variance\|reject_variance","reason","target_id"?}` + `Idempotency-Key` | `{"data":Execution}` | 403 `four_eyes_required`, 409 `execution_state_changed`, 422 `target_id` required for link, 503 `link_unavailable` until C4b |
| GET `/workspace/{workspace}/workflows/incidents?status=&kind=&page=&page_size=` | view | — | list of `Incident` | |
| POST `/workspace/{workspace}/workflows/incidents/{incident}/resolve` | reconcile, not the requester | `{"note"}` + `Idempotency-Key` | `{"data":Incident}` | 409 `incident_already_resolved` |

```jsonc
// ExecutionSummary
{ "id", "status": "queued|running|blocked|awaiting_reconciliation|cancelled|succeeded|succeeded_with_variance|resolved_manual|failed",
  "phase": "prechecking|write_intent|write_sent|verifying|done", "reason": "code|null", "resolution": "…|null",
  "error_class": "…|null", "error_message": "readable|null", "target_ref": "…|null", "verified": true|false, "updated_at" }
// Execution = ExecutionSummary + { "approval_request_id", "workflow_key", "correlation_id", "remote_attempts", "manual_retry_grants",
//   "allowed_actions": ["allow_retry", …] , "created_at" }
// detail adds: "attempts": [{ "attempt_no","granted_by","grant_reason","write_intent_at","sent_at","outcome" }],
//   "events": [{ "kind","actor_kind","created_at","summary" }], "resolutions": [{ "action","actor","reason","outcome","created_at" }]
// Incident
{ "id", "kind", "subject_ref", "status": "open|resolved", "pair_id","approval_request_id","execution_id", "detail": {…}, "note", "resolved_by", "created_at" }
```
`verified` is true only for `succeeded` and `succeeded_with_variance`, never for `resolved_manual` (R3-§6c).

### 5.6 Error code registry (all `AppError::Reason`, K14)

| status | code | where |
|---|---|---|
| 403 | `four_eyes_required` | decide, resolve, incident resolve |
| 409 | `approval_already_decided` | decide |
| 409 | `approval_stale` | decide |
| 409 | `approval_not_resubmittable` | resubmit |
| 409 | `execution_state_changed` | retry, resolve |
| 409 | `incident_already_resolved` | incident resolve |
| 409 | `retry_needs_grant` | retry (`retry_after_fix`) when the latest attempt has an outcome and no unused grant (§10) |
| 409 | `retry_already_granted` | resolve `allow_retry` while a grant is unused (`remote_attempts <= manual_retry_grants`); attempt n uses grant n-1 |
| 422 | `connection_not_active` | pair activate |
| 422 | `source_controls_unmet` | pair activate |
| 503 | `link_unavailable` | resolve `link_existing` before C4b merges |

The UI maps each code to a readable sentence; raw codes are never shown on screen.

### 5.7 Example responses (fixtures for C5's fake API)

Sample data. Ids are shortened placeholders (`c1…` = uuid). Error bodies follow K14 exactly. Every route lists one success and one error.

**Connections**
```jsonc
// GET /workspace/w1/integrations/connections → 200
{"data":[{"id":"c1","provider":"odoo","label":"Odoo main","status":"active","status_reason":null,
  "config":{"base_url":"https://acme.odoo.com","database":null},"secrets":{"api_key":"********"},
  "credential_expires_at":"2027-02-01T00:00:00Z","last_probe":[{"key":"purchase_request.read","ok":true,"error_class":null,"detail":null}],
  "last_probe_at":"2026-11-17T10:00:00Z","created_at":"2026-11-17T09:00:00Z","updated_at":"2026-11-17T10:00:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 403 (no integration.view)
{"message":"This action is unauthorized."}

// POST /workspace/w1/integrations/connections → 201
{"data":{"connection_id":"c2"}}
// → 422
{"message":"The label field is required. (and 1 more error)","errors":{"config.base_url":["The base url must be a valid URL."],"label":["The label field is required."]}}

// GET /workspace/w1/integrations/connections/c1 → 200 {"data":{…Connection as above…}}
// → 404 (unknown or other workspace)
{"message":"The requested resource could not be found."}

// POST /workspace/w1/integrations/connections/c1 → 200
{"message":"ok"}
// → 422 (mask sent after base_url changed)
{"message":"Enter this credential again.","errors":{"secrets.api_key":["Enter this credential again."]}}

// POST /workspace/w1/integrations/connections/c3/test → 200
{"data":{"id":"c3","provider":"netsuite","label":"NS prod","status":"unauthorized","status_reason":"auth_failed",
  "config":{"rest_domain":"1234567.suitetalk.api.netsuite.com","environment":"production","client_id":"abc","certificate_id":"kid1","alg":"ES256"},
  "secrets":{"private_key":"********"},"credential_expires_at":"2028-11-01T00:00:00Z",
  "last_probe":[{"key":"auth.token","ok":false,"error_class":"auth","detail":"The token request was refused. Check the certificate and client id."}],
  "last_probe_at":"2026-11-17T10:05:00Z","created_at":"2026-11-17T09:00:00Z","updated_at":"2026-11-17T10:05:00Z"}}
// → 404 {"message":"The requested resource could not be found."}

// POST /workspace/w1/integrations/connections/c1/disconnect → 200 {"message":"ok"}
// → 403 {"message":"This action is unauthorized."}
```

**Pairs and mappings**
```jsonc
// GET /workspace/w1/integrations/pairs → 200
{"data":[{"id":"p1","workflow_key":"wf01_purchase","source_connection_id":"c1","target_connection_id":"c3","status":"paused",
  "paused_reason":"odoo_control_drift","config":{"poll_minutes":5,"backfill_days":0,"full_scan_minutes":60,"succeeded_watch_days":30,
  "tax_tolerance_minor":0,"default_locations":{"1":"7"}},"activated_at":"2026-11-17T10:10:00Z","last_polled_at":"2026-11-17T11:00:00Z",
  "created_at":"2026-11-17T10:00:00Z","updated_at":"2026-11-17T11:00:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 403 {"message":"This action is unauthorized."}

// POST /workspace/w1/integrations/pairs → 201 {"data":{"pair_id":"p1"}}
// → 422 {"message":"The selected source connection id is invalid.","errors":{"source_connection_id":["The selected source connection id is invalid."]}}

// GET /workspace/w1/integrations/pairs/p1 → 200 {"data":{…Pair…}}   → 404 as above
// POST /workspace/w1/integrations/pairs/p1 → 200 {"message":"ok"}    → 422 {"message":"The poll minutes must not be greater than 1440.","errors":{"config.poll_minutes":["The poll minutes must not be greater than 1440."]}}

// POST /workspace/w1/integrations/pairs/p1/activate → 200 {"data":{…Pair, "status":"active","paused_reason":null…}}
// → 422
{"message":"Odoo purchase approval settings do not meet the requirement for: Acme BV.","code":"source_controls_unmet"}
// → 422
{"message":"Both connections must be active first.","code":"connection_not_active"}

// POST /workspace/w1/integrations/pairs/p1/pause → 200 {"data":{…Pair, "status":"paused","paused_reason":"manual"…}}
// → 404 {"message":"The requested resource could not be found."}

// GET /workspace/w1/integrations/pairs/p1/mappings?entity=vendor → 200
{"data":[{"id":"m1","pair_id":"p1","entity":"vendor","source_id":"42","target_id":"1187","source_label":"Azure Interior","target_label":"Azure Interior Ltd","updated_at":"2026-11-17T10:20:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 422 {"message":"The selected entity is invalid.","errors":{"entity":["The selected entity is invalid."]}}

// POST /workspace/w1/integrations/pairs/p1/mappings → 201 {"data":{"mapping_id":"m1"}}
// → 422 {"message":"The selected target id is invalid.","errors":{"target_id":["The selected target id is invalid."]}}

// DELETE /workspace/w1/integrations/pairs/p1/mappings/m1 → 200 {"message":"ok"}   → 404 as above
```

**Approvals**
```jsonc
// GET /workspace/w1/approvals/requests?scope=decidable → 200 (list rows omit "snapshot")
{"data":[{"id":"r1","workflow_key":"wf01_purchase","pair_id":"p1","subject_ref":"odoo:c1:purchase.order:17","revision":1,
  "fingerprint":"9f2c…64hex","status":"pending","blocked_reasons":[],"invalidated_reason":null,
  "amount":{"minor":125000,"currency_ref":"EUR","decimals":2},"required_permission":"integration.approve",
  "requester":{"user_id":"u1","name":"Ana Buyer"},"decision":null,"can_decide":true,"execution":null,"open_incidents":[],
  "created_at":"2026-11-17T11:00:00Z","updated_at":"2026-11-17T11:00:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 422 {"message":"The selected status is invalid.","errors":{"status":["The selected status is invalid."]}}

// GET /workspace/w1/approvals/requests/r2 → 200 (blocked, full)
{"data":{"id":"r2","workflow_key":"wf01_purchase","pair_id":"p1","subject_ref":"odoo:c1:purchase.order:18","revision":1,"fingerprint":"1a7e…64hex",
  "status":"blocked","blocked_reasons":[{"code":"unmapped","entity":"vendor","source_id":"43"},{"code":"unmapped","entity":"product","source_id":"9"}],
  "invalidated_reason":null,"amount":{"minor":30000,"currency_ref":"EUR","decimals":2},"required_permission":null,
  "requester":{"user_id":"u1","name":"Ana Buyer"},"decision":null,"can_decide":false,"execution":null,"open_incidents":[],
  "snapshot":{"v":1,"source":{"connection_id":"c1","model":"purchase.order","id":"18","name":"P00018","state":"draft"},
    "target":{"connection_id":"c3","record_type":"purchaseOrder"},
    "company":{"source_id":"1","target_id":"3","label":"Acme BV"},"vendor":{"source_id":"43","target_id":null,"label":"Deco Addict"},
    "currency":{"source_id":"1","target_id":"1","ref":"EUR","decimals":2},"location":null,"requester":{"source_id":"2","user_id":"u1"},
    "lines":[{"source_line_id":"55","product":{"source_id":"9","target_id":null,"label":"Desk"},"uom":{"source_id":"1","target_id":"1","label":"Units"},
      "quantity":"2.00000000","price_unit":"150.00000000","subtotal_minor":30000,"date_planned":null}],
    "amount_untaxed_minor":30000,"amount_tax_minor":6300,"amount_total_minor":36300,"tax_note":"odoo_estimate_target_calculates",
    "mapping_ids":{"company:1":"m7","currency:1":"m8","uom:1":"m9","user:2":"m10"}},
  "created_at":"2026-11-17T11:00:00Z","updated_at":"2026-11-17T11:00:00Z"}}
// → 404 {"message":"The requested resource could not be found."}

// POST /workspace/w1/approvals/requests/r1/approve  (Idempotency-Key: k1)  body {"fingerprint":"9f2c…"}
// → 200 {"data":{…r1, "status":"approved","can_decide":false,
//   "decision":{"decision":"approve","actor":{"user_id":"u2","name":"Ben Approver"},"comment":null,"created_at":"2026-11-17T11:05:00Z"},
//   "execution":{"id":"e1","status":"queued","phase":"prechecking","reason":null,"resolution":null,"error_class":null,"error_message":null,"target_ref":null,"verified":false,"updated_at":"2026-11-17T11:05:00Z"}}}
// → 409
{"message":"This request changed after you opened it. Reload to see the new version.","code":"approval_stale"}
// → 409
{"message":"This request was already decided.","code":"approval_already_decided"}
// → 403
{"message":"You cannot decide a request you raised.","code":"four_eyes_required"}

// POST …/r1/reject  body {"fingerprint":"9f2c…","comment":"Wrong vendor"} → 200 {"data":{…"status":"rejected"…}}
// → 422 {"message":"The comment field is required.","errors":{"comment":["The comment field is required."]}}

// POST …/r1/return  → 200 {"data":{…"status":"returned"…}}   → 409 approval_already_decided as above

// POST /workspace/w1/approvals/requests/r3/resubmit → 201 {"data":{"approval_request_id":"r4"}}
// → 409
{"message":"Only the latest rejected or returned request can be resubmitted.","code":"approval_not_resubmittable"}

// GET /workspace/w1/approvals/policies → 200
{"data":[{"id":"pol1","workflow_key":"wf01_purchase","currency_ref":"EUR","threshold_minor":500000,"active":true,"created_at":"2026-11-17T09:30:00Z","updated_at":"2026-11-17T09:30:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 403 {"message":"This action is unauthorized."}
// POST /workspace/w1/approvals/policies → 201 {"data":{"policy_id":"pol1"}}
// → 422 {"message":"An active policy already exists for this currency.","errors":{"currency_ref":["An active policy already exists for this currency."]}}
// POST /workspace/w1/approvals/policies/pol1 → 200 {"message":"ok"}  → 404 as above
```

**Workflows**
```jsonc
// GET /workspace/w1/workflows/executions?status=awaiting_reconciliation → 200
{"data":[{"id":"e2","approval_request_id":"r5","workflow_key":"wf01_purchase","correlation_id":"vz-0f1e2d3c4b5a69788796a5b4c3d2e1f0",
  "status":"awaiting_reconciliation","phase":"write_sent","reason":null,"resolution":null,"error_class":"ambiguous",
  "error_message":"NetSuite did not answer in time. Flow is checking whether the order was created.","target_ref":null,"verified":false,
  "remote_attempts":1,"manual_retry_grants":0,"allowed_actions":["link_existing","close_no_po"],
  "created_at":"2026-11-17T11:10:00Z","updated_at":"2026-11-17T11:12:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 403 {"message":"This action is unauthorized."}

// GET /workspace/w1/workflows/executions/e2 → 200 {"data":{…as above…,
//   "attempts":[{"attempt_no":1,"granted_by":null,"grant_reason":null,"write_intent_at":"2026-11-17T11:11:00Z","sent_at":"2026-11-17T11:11:01Z","outcome":"ambiguous"}],
//   "events":[{"kind":"write_intent","actor_kind":"system","created_at":"2026-11-17T11:11:00Z","summary":"Ready to create the order"}],
//   "resolutions":[]}}
// → 404 {"message":"The requested resource could not be found."}

// POST /workspace/w1/workflows/executions/e3/retry  body {"reason":"Vendor mapped"} → 200 {"data":{…"status":"queued"…}}
// → 409
{"message":"This run changed state. Reload and try again.","code":"execution_state_changed"}

// POST /workspace/w1/workflows/executions/e2/resolve  body {"action":"link_existing","reason":"Found in NetSuite","target_id":"8812"}
// → 200 {"data":{…"status":"resolved_manual","resolution":"linked_with_differences","target_ref":"netsuite:c3:purchaseOrder:8812","verified":false…}}
// → 403 {"message":"You cannot resolve a request you raised.","code":"four_eyes_required"}
// → 503 (before C4b) {"message":"Linking an existing order is not available yet.","code":"link_unavailable"}

// GET /workspace/w1/workflows/incidents?status=open → 200
{"data":[{"id":"i1","kind":"duplicate_obligation_risk","subject_ref":"odoo:c1:purchase.order:17","status":"open","pair_id":"p1",
  "approval_request_id":"r1","execution_id":"e1","detail":{"source_state":"purchase"},"note":null,"resolved_by":null,"created_at":"2026-11-17T12:00:00Z"}],
 "meta":{"current_page":1,"from":1,"last_page":1,"per_page":50,"to":1,"total":1}}
// → 403 {"message":"This action is unauthorized."}

// POST /workspace/w1/workflows/incidents/i1/resolve  body {"note":"Odoo PO cancelled by hand"} → 200 {"data":{…"status":"resolved","note":"Odoo PO cancelled by hand","resolved_by":"u3"…}}
// → 409 {"message":"This incident is already resolved.","code":"incident_already_resolved"}
```
`code`, status and JSON keys are frozen. `message` text is sample wording: C1/C2 may reword it and tell the parent, who updates these fixtures; C5's UI keys off `code` and status, never `message`.

---

## 6. Jobs (`src/jobs/kinds.rs`: **C4a only**)

`SCHEDULES` are global and fixed-interval (K16). Per-pair intervals therefore use one fan-out tick.

| kind const | name | added by | enqueue | keys |
|---|---|---|---|---|
| `WF01_TICK` | `wf01_tick` | C4a | `SCHEDULES` `Every::Minutes(1)` | system job; enqueues the due per-pair jobs below |
| `WF01_POLL` | `wf01_poll` | C4a | tick, when `last_polled_at + poll_minutes ≤ now` | ws job, `dedupe_key = "wf01_poll:<pair>"`, `concurrency_key = "wf01:<pair>"` |
| `WF01_SWEEP` | `wf01_sweep` | C4a | tick, same cadence | `dedupe_key = "wf01_sweep:<pair>"`, `concurrency_key = "wf01:<pair>"` |
| `WF01_FULL_SCAN` | `wf01_full_scan` | C4a | tick, `full_scan_minutes` | `dedupe_key = "wf01_full_scan:<pair>"`, `concurrency_key = "wf01:<pair>"` |
| `WF01_EXECUTE` | `wf01_execute` | C4a (body C4b) | `dispatch::enqueue_execution` + tick backstop for `queued` rows | `dedupe_key = <execution_id>`, `max_attempts = 5` |
| `WF01_RECONCILE` | `wf01_reconcile` | C4a (body C4b) | execute, on entering `awaiting_reconciliation` | `dedupe_key = "wf01_reconcile:<execution_id>"`, `max_attempts = 10` |

- The shared `concurrency_key` `wf01:<pair>` means poll, sweep and full scan never run at the same time for one pair (K17: unique across workspaces; the pair uuid makes it unique).
- `SCHEDULES: [Schedule; 10]` becomes `[Schedule; 11]`.
- C4a declares **all** kinds above, each with a `dispatch` arm calling `crate::workflows::wf01_purchase::<step>::run(ctx, &job)` (poll, sweep, full_scan, tick, execute, reconcile).
- `execute.rs` and `reconcile.rs` start in C4a as stubs whose `run` returns a permanent `AppError` (e.g. `AppError::Unavailable("wf01 execute not built")`). C4b replaces only their bodies and never touches `kinds.rs`. Stubs live on the branch only; they are never merged to main as stubs.
- `wf01_tick` is the parent's `SCHEDULES` addition to the plan's five kinds (needed because K16 schedules are global); it is C4a's.

---

## 7. UI contract (C5)

- **Shared components** in `packages/ui/src/components/business-approvals/`, imported as `@verzo/ui/components/business-approvals/<file>` (K24; O-8):
  - `purchase-approval-card.tsx` → `PurchaseApprovalCard({ request: ApprovalRequestView, onApprove?(comment?: string), onReject?(comment: string), onReturn?(comment: string), busy?: boolean, error?: string | null, mappingHref?: (b: BlockedReasonView) => string | undefined })`. It renders amount, untaxed label, the "Odoo estimate; NetSuite calculates tax" line, lines, status, blocked reasons (with links via `mappingHref`), and `ExecutionStatus`. Buttons show only when `request.can_decide`.
  - `approval-list.tsx` → `ApprovalList({ items: ApprovalRequestView[], selectedId?: string, onSelect(id: string), empty: React.ReactNode })`. It uses `EmptyState` for empty.
  - `execution-status.tsx` → `ExecutionStatus({ execution: ExecutionView | null, onAction?(action: ResolveAction | "retry", reason: string, targetId?: string), busy?: boolean })`. Approval status and execution status are shown separately. "Verified" shows only when `execution.verified`.
  - `incident-badge.tsx` → `IncidentBadge({ kind: IncidentKind, status: "open" | "resolved" })`.
  - `types.ts` → `ApprovalRequestView`, `BlockedReasonView`, `ExecutionView`, `ResolveAction`, `IncidentKind`, mirroring §5.3/§5.5 exactly. Replace with generated types (K23) when C1 and C2 merge.
  - `labels.ts` → readable text for every status, reason, error and incident code in §3 and §5.6. There are no raw codes on screen.
- **States:** every screen handles empty, error, info, warning and success via `Notice` / `EmptyState` (K24).
- **Routes:** `apps/flow/app/(app)/approvals/purchases/page.tsx` and `apps/office/app/(app)/approvals/purchases/page.tsx`. Office settings: `apps/office/app/(app)/settings/integrations/page.tsx` (connections + test), `…/settings/integrations/[pair]/mappings/page.tsx`.
- **Forbidden:** `apps/flow/components/task/approval-scene.tsx` and `apps/flow/components/frame/dock.tsx` are not edited, imported or renamed. T37 asserts the agent-task approval scene is unchanged.
- **Mocks:** C5-mocked uses the `packages/e2e/src/api-mock.ts` layer with fixtures matching §5 JSON byte for byte. Decide calls send `Idempotency-Key` via `useIdempotencyKey()` (K15).

---

## 8. Ownership matrix

| file / area | owner | others |
|---|---|---|
| `migrations/<ts>_integrations.*` | C1 | — |
| `migrations/<ts>_approvals_workflows.*` | C2 | — |
| `src/integrations/**` except `providers/odoo`, `providers/netsuite` | C1 | C3a/C3b add one variant + arms in `providers/mod.rs`; C4a adds the activation-check call in `pairs/service.rs` (one call site) |
| `src/integrations/providers/odoo/**` | C3a | — |
| `src/integrations/providers/netsuite/**` | C3b | — |
| `src/modules/approvals/**`, `src/workflows/{mod,executions,events,incidents,dispatch,routes,handlers,dto}.rs` | C2 | C4b edits the `dispatch.rs` arm and the `link_existing` call in the resolve service |
| `src/workflows/wf01_purchase/{poll,sweep,full_scan,fingerprint,evaluate,activation}.rs` | C4a | — |
| `src/workflows/wf01_purchase/{execute,reconcile}.rs` | C4a creates stubs | C4b replaces bodies |
| `src/workflows/wf01_purchase/{verify,link}.rs` | C4b | — |
| `src/modules/permissions/catalog.rs`, `tests/api/permissions.rs:74` | **C1 only** | — |
| `src/jobs/kinds.rs` | **C4a only** (all WF-01 kinds) | — |
| `src/modules/settings/credentials.rs` `PATHS` + credentials CHECK | **C1 only**, and per O-1 C1 does not need to touch them (`integration_secrets`) | — |
| `src/lib.rs` (`mod` line), `src/modules/mod.rs` (`pub mod approvals;`, `src/modules/mod.rs:3-4` style) | C1 (`integrations`), C2 (`workflows`, `approvals`) | C1 and C2 run **in parallel**; each adds its own lines, no sequencing; parent resolves the merge |
| `src/openapi.rs` (`.merge(...)` lines) | C1 (integrations routes), C2 (approvals + workflows routes) | parallel; parent resolves the merge |
| `tests/api/main.rs` (`mod` lines) | each child adds its own test files | parent merges |
| `apps/api/openapi.json`, `packages/api-client/src/generated/**` | regenerated by C1 and C2 in their branches; **parent re-runs regen on the merged tip**, never hand-merges | — |
| `apps/api/CHANGELOG.md`, `apps/api/docs/api/{integrations,approvals,workflows}.md` | C1 → integrations.md; C2 → approvals.md + workflows.md; CHANGELOG lines each | parent merges |
| `Cargo.toml` (`ring` direct dep, R3-D10) | **C3b only** | — |
| `packages/ui/src/components/business-approvals/**`, `apps/{flow,office}/app/(app)/approvals/**`, `apps/office/app/(app)/settings/integrations/**`, their e2e | C5 | — |
| nav links in `apps/flow` / `apps/office` layouts | C5 | — |
| `modules/purchasing/**` | **nobody** (M3) | — |
| `docs/integrations/facts/*` | R1 | — |
| `docs/integrations/contracts.md` | parent | — |

---

## 9. OPEN items

| id | item | who resolves |
|---|---|---|
| O-1 | **D6 decided by evidence, parent to confirm.** `PATHS` is a fixed list pinned by a count test (`src/modules/settings/credentials.rs:16-31,45-56`), and `workspace_credentials` has PK `(workspace_id, path)` (`migrations/20261021151609_credentials.up.sql:21`). Per-connection secrets would need a CHECK pattern and a rewrite of that test. This contract therefore uses the D6 fallback `integration_secrets`. | parent |
| O-2 | `required_permission` lives on `approval_requests` and policies hold only `threshold_minor`. This replaces `approval_policies.approver_permission` from PLAN §4, which conflicts with D4 "threshold selects approve vs approve_high". `approve_high` also satisfies `approve`. | parent |
| O-3 | `currency_ref` = ISO 4217 code from the source currency. Odoo `res.currency.name` as the ISO code is unverified (R1 O2 family). Until R1 confirms it, the column stays `text(1..64)` with no ISO CHECK. | R1 → parent |
| O-4 | `blocked_reasons` stays `text[]` per PLAN, and the API parses it into objects. | parent (accepted unless objected) |
| O-5 | The snapshot `label` fields need source display names; whether JSON-2 `read` returns many2one `[id, name]` pairs is unverified. | R1 |
| O-8 | `@verzo/ui` export `"./components/*"` with a nested folder: there is no nested component folder yet (`packages/ui/src/components` has none). Node subpath `*` matches `/`, but this is unproven in this repo's TS/Next setup. C5 proves it with a build, or falls back to flat names `business-approvals-*.tsx` and asks the parent. | C5 |
| O-9 | Whether `wf01_tick` should be a system job (no workspace) that enqueues workspace jobs: `NewJob.workspace_id` allows `None` (`src/jobs/repo.rs:23-24`), but no existing system job fans out into workspace jobs. | C4a |
| O-10 | P1/P2 money checks: per R1 O6 (PLAN P-3). Codes `rate_precision`, `untotalled_lines` frozen; formula not. C4a/C4b may not implement P1/P2 before O6. | R1 → parent |
| O-11 | Every NetSuite/Odoo field, sublist, error code and limit: "per R1" (`docs/integrations/facts/*`); LIVE gates L1-L6 remain. | R1, LIVE |

## 10. Parent decisions on OPEN items (2026-11-17)

- O-1: use the `integration_secrets` table, sealed with `CredentialKey` and path `integration:<connection_id>:<name>`. Do not touch `PATHS`.
- O-2: accepted. `required_permission` lives on `approval_requests`. `approve_high` also satisfies `approve`.
- O-3, O-5, O-10, O-11: wait for R1. C1/C2 keep these fields as opaque text.
- O-4: accepted.
- O-8 and O-9: C5 and C4a must each prove their item or report back before choosing a fallback.
- `wf01_tick` fan-out: accepted.
- C1's catalog commit goes first and stands alone; the parent cherry-picks it onto C2.
- Correction to §3.2: after a definite `rejected` attempt, `retry_after_fix` alone cannot start a new attempt, because the attempt cap holds. The UI must lead the user to `allow_retry` (the `integration.reconcile` permission, non-requester, reason required), which grants the extra attempt. C2 enforces this: `retry_after_fix` on an execution whose latest attempt has a non-NULL outcome and no unused grant → 409 `retry_needs_grant`.

---

## 11. WF-02..WF-07 frozen names (B0a, 2026-11-21)

Status: **frozen** for build children B1.1, B1.2, B2.1, B2.2, B3 and B4. Source: `docs/integrations/PLAN-WF02-07.md` rev 1 (approved 2026-11-21, defaults D-21..D-74). The §1 conventions K1..K25 and the change rule at the top of this file apply unchanged. Where the plan is silent or inconsistent, the choice is listed in §11.15 ("Resolved by B0a").

- **Version:** `contracts v1.2 (2026-11-21)`: v1.1 plus §11.
- **Money rule (once for all of §11):** money and quantity columns are `bigint` minor units where the name ends in `_minor`, otherwise Postgres `numeric` (exact; provider decimals parsed via `serde_json` arbitrary_precision → `rust_decimal`, bound as `Decimal`, rendered as JSON strings per K25). Every sum, extension, variance, tolerance, threshold, estimate and rounding is computed in SQL. Rust only parses and binds; frontends only display.
- **Table rules:** as §2 (K1 id, K2 `workspace_id` + `<t>_workspace_id_id_key`, composite FKs `(workspace_id, x_id) → x (workspace_id, id)`, `created_at`, `updated_at` on mutable tables, `text(a..b)` = `char_length` CHECK, AO = append-only per K5). Not repeated per table below.
- **Paths:** relative to `/v1` (K9), `{workspace}` as in §5. Every route gets a cross-workspace 404 test (K11). Every route's `operation_id` is listed; it is `disposition: "internal"` in `operation-policy.json` unless §11.12 names it as a Verzo tool.
- **Permissions:** no new keys (catalog stays at 263). `view` = `integration.view`, `reconcile` = `integration.reconcile`, `approve` = `integration.approve`, `manage` = `integration.manage`.

### 11.1 Migrations (one per build child, reversible, K8)

| wave | child | file | creates | widens |
|---|---|---|---|---|
| B1.1 | WF-03 + X4/X5/X6 | `<ts>_wf03_recovery.{up,down}.sql` | `exchange_expectations` | `workflow_incidents` (kind, new columns, resolve CHECKs, §11.3) |
| B1.2 | WF-05 + X1/X2/X7 | `<ts>_wf05_reports.{up,down}.sql` | `ext_read_runs`, `ext_records`, `report_join_rules`, `report_definitions`, `report_runs`, `report_rows` | `workflow_key` += `wf05_report`; `scheduled_reports.report` += `cross_erp_exceptions` |
| B2.1 | WF-02 + X3 | `<ts>_wf02_match.{up,down}.sql` | `review_cases`, `review_case_decisions`, `match_tolerances`, `match_runs`, `match_lines` | `workflow_key` += `wf02_match` |
| B2.2 | WF-04 | `<ts>_wf04_stock.{up,down}.sql` | `stock_location_scopes`, `stock_checks`, `stock_check_lines` | `workflow_key` += `wf04_stock`; `review_cases.workflow_key` += `wf04_stock`; `integration_mappings.entity` += `stock_location` |
| B3 | WF-06 | `<ts>_wf06_replenish.{up,down}.sql` | `replenish_proposals` | `workflow_key` += `wf06_replenish`; `exchange_expectations.workflow_key` += `wf06_replenish` |
| B4 | WF-07 | `<ts>_wf07_definitions.{up,down}.sql` | `workflow_definitions`, `workflow_definition_versions`, `workflow_runs`, `workflow_run_steps` | `workflow_key` += `wf07_custom`; `exchange_expectations.workflow_key` += `wf07_custom`; `workflow_incidents.kind` += `waiting_data`; `integration_mappings.entity` += `customer` |

- "`workflow_key` +=" (X6) means the same value is added to the CHECK on **all four** of `integration_pairs`, `approval_policies`, `approval_requests`, `workflow_executions`. Lists are cumulative; each `down.sql` restores the previous list.
- `<ts>` is later than the latest migration on the merged tip when the child starts (base: `20261119210000`). Order follows the wave order; the parent renumbers if needed.
- B0b (facts) has no migration.

Final `workflow_key` list after B4: `('wf01_purchase','wf05_report','wf02_match','wf04_stock','wf06_replenish','wf07_custom')`. WF-03 adds no key (it watches other workflows' writes).

### 11.2 X1 + X2 read snapshot (B1.2)

**`ext_read_runs`** (X2)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| connection_id | uuid | no | composite FK → `integration_connections` |
| purpose | text | no | `CHECK IN ('wf02_match','wf04_stock','wf05_report','wf06_replenish','wf07_custom')` |
| status | text | no | `CHECK IN ('running','succeeded','partial','failed')`, default `'running'` |
| partial_reason | text | yes | `CHECK IN ('row_ceiling','page_limit')`; `CHECK ((status = 'partial') = (partial_reason IS NOT NULL))` |
| pages | integer | no | default 0, `>= 0` |
| rows | integer | no | default 0, `>= 0` |
| error_class | text | yes | same list as `workflow_executions.error_class`; `CHECK ((status = 'failed') = (error_class IS NOT NULL))` |
| started_at | timestamptz | no | default `now()` |
| finished_at | timestamptz | yes | `CHECK ((status = 'running') = (finished_at IS NULL))` |

**`ext_records`** (X1; one row per fetched record or line; never updated)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| connection_id | uuid | no | composite FK |
| read_run_id | uuid | no | composite FK → `ext_read_runs` ON DELETE CASCADE |
| kind | text | no | `CHECK IN ('purchase_order','purchase_order_line','receipt','receipt_line','bill','bill_line','product_policy','stock_quant','stock_location','stock_move_line','inventory_location','delivery','sales_order','invoice','fulfillment','orderpoint','supplier_price')` (full list created by B1.2) |
| ext_id | text(1..100) | no | provider id (line id for `*_line`) |
| parent_ext_id | text(1..100) | yes | header id of a line |
| item_ref, uom_ref, location_ref, currency_ref | text(1..100) | yes | source ids, mapped later through `integration_mappings` |
| qty | numeric | yes | exact |
| amount | numeric | yes | exact, in `currency_ref` |
| doc_date | date | yes | plain date, never shifted (NetSuite `Date`) |
| event_at | timestamptz | yes | UTC |
| state | text(1..64) | yes | provider state as read |
| source_modified_at | timestamptz | yes | Odoo `write_date` / NetSuite `lastModifiedDate` |
| fetched_at | timestamptz | no | |
| raw | jsonb | no | object, `octet_length(raw::text) <= 65536` |

Index: `UNIQUE (workspace_id, connection_id, kind, ext_id, read_run_id)`; `(read_run_id, kind)`.

X7 fetch helpers (Rust, B1.2): `integrations::fetch::odoo_pages(client, model, domain, fields, order, limit)` (`search_read` `limit/offset/order`, O1) and `integrations::fetch::netsuite_pages(client, path, q, limit)` (`limit/offset`, offset divisible by limit, `hasMore`, R2-N8). Ceiling 100,000 rows → run `partial` + `row_ceiling`. 429 → `ErrorClass::Transient`.

### 11.3 X3 review cases (B2.1) and X4 incidents + expectations (B1.1)

**`review_cases`** (X3)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK IN ('wf02_match')` (B2.2 adds `'wf04_stock'`) |
| pair_id | uuid | no | composite FK → `integration_pairs` |
| subject_ref | text(1..300) | no | WF-02: the PO line ref `odoo:<connection_id>:purchase.order.line:<id>` (`netsuite:<connection_id>:purchaseOrder.item:<po id>:<line>` after L7); WF-04: `stock:<scope_id>:<product mapping_id>` |
| reason | text | no | `CHECK IN ('over_billed','over_received','price_variance','uom_differs','currency_mismatch','unmapped_product','stale_snapshot','stock_discrepancy')` |
| status | text | no | `CHECK IN ('open','awaiting_correction','accepted','resolved_verified','superseded')`, default `'open'` |
| read_run_id | uuid | no | composite FK → `ext_read_runs`; the snapshot the case was opened or last refreshed from |
| evidence | jsonb | no | object ≤ 64 KiB; `{"record_ids":[uuid…], "summary": "readable"}` citing `ext_records` ids |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, workflow_key, subject_ref, reason) WHERE status IN ('open','awaiting_correction')` (`review_cases_one_open`).

**`review_case_decisions`** (AO)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| case_id | uuid | no | composite FK → `review_cases` |
| decision | text | no | `CHECK IN ('accept','request_correction','resolve_verified','supersede')` |
| actor_kind | text | no | `CHECK IN ('user','system')`; `CHECK ((actor_kind = 'user') = (decision IN ('accept','request_correction')))` |
| actor_user_id | uuid | yes | `REFERENCES users (id)`; `CHECK ((actor_kind = 'user') = (actor_user_id IS NOT NULL))` |
| reason | text(1..2000) | yes | `CHECK (actor_kind = 'system' OR reason IS NOT NULL)` |
| snapshot_seen | uuid | yes | the `read_run_id` the user saw; required for user decisions |
| created_at | timestamptz | no | `clock_timestamp()` |

**Case state machine**
| from | to | trigger | writer |
|---|---|---|---|
| (new) | `open` | result `mismatch`/`unverifiable` (WF-02) or `discrepancy` (WF-04) | matcher / stock check, idempotent via `review_cases_one_open` |
| `open` | `accepted` | `accept` + reason (WF-04 UI label "Explained") | decide route |
| `open` | `awaiting_correction` | `request_correction` + reason | decide route |
| `open`, `awaiting_correction` | `resolved_verified` | a later run shows `matched`/`within_tolerance` (WF-02) or `equal`/`within_threshold` (WF-04) | matcher / stock check (system decision `resolve_verified`) |
| `open`, `awaiting_correction` | `superseded` | PO cancelled or line gone (WF-02); scope or mapping removed (WF-04) | same (system decision `supersede`) |

Terminal: `accepted`, `resolved_verified`, `superseded`. Decide is a CAS on `status` and on the source: if the source record's `source_modified_at` read now (Odoo `write_date`, NetSuite `lastModifiedDate`) is newer than the one in `snapshot_seen`, or a newer read run exists for the case → 409 `snapshot_stale`.

**`workflow_incidents` widening** (X4, B1.1)
- `kind` += `exchange_late`, `exchange_failed`, `auth_failure`, `permission_denied`, `rate_limited`, `mapping_invalid` (B4 adds `waiting_data`).
- New columns: `category text NULL CHECK IN ('transient','authorization','data','conflict','missing','unknown_outcome')` (NULL only on WF-01 kinds); `diagnosis jsonb NULL` (object ≤ 16 KiB, shape below); `verified_at timestamptz NULL`; `resolution_kind text NULL CHECK IN ('reconciled','manual_closed')`.
- New CHECKs: `CHECK (resolution_kind <> 'reconciled' OR verified_at IS NOT NULL)`; `CHECK ((status = 'resolved') = (resolved_at IS NOT NULL AND resolution_kind IS NOT NULL))`; `CHECK (resolution_kind IS DISTINCT FROM 'manual_closed' OR (resolved_by IS NOT NULL AND note IS NOT NULL))`.
- Dropped and replaced: the WF-01 CHECKs `(status = 'resolved') = (resolved_by IS NOT NULL AND resolved_at IS NOT NULL)` and `status = 'open' OR note IS NOT NULL` (a system auto-verify resolves with no user and no note). The up migration backfills `resolution_kind = 'manual_closed'` on existing resolved rows; the down migration restores the WF-01 CHECKs.
- `diagnosis`: `{"code": "<ErrorClass or provider code>", "sentence": "readable", "records": [{"subject_ref","target_id"|null}], "last_attempt": {"attempt_no","outcome","http_status"}|null}`. The UI shows `sentence`, never `code`.

**`exchange_expectations`** (X4)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK IN ('wf01_purchase')` (B3 adds `wf06_replenish`, B4 adds `wf07_custom`) |
| correlation_id | text | no | `^vz-[0-9a-f]{32}$`; target connection comes from `external_links` by this id |
| execution_id | uuid | yes | composite FK → `workflow_executions` |
| source_ref | text(1..300) | no | |
| target_kind | text(1..100) | no | e.g. `purchaseOrder`, `purchase.order`, `invoice` |
| target_external_id | text(1..100) | no | |
| due_at | timestamptz | no | write intent + 15 min (D-32) |
| status | text | no | `CHECK IN ('pending','met','late','failed','closed')`, default `'pending'` |
| checks | smallint | no | default 0, `CHECK (checks BETWEEN 0 AND 10)` |
| last_checked_at | timestamptz | yes | |
| incident_id | uuid | yes | composite FK → `workflow_incidents` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, correlation_id)`; `(status, due_at) WHERE status IN ('pending','late')`.

**Expectation state machine**
| from | to | trigger | writer |
|---|---|---|---|
| (new) | `pending` | write intent of a Flow-run write (WF-01, WF-06, WF-07) | the writer, same tx as `begin_attempt` |
| `pending` | `met` | read-back matches | `wf03_expect_sweep` or the writer's verify |
| `pending` | `late` | `due_at` passed, target missing; opens incident `exchange_late` | `wf03_expect_sweep` |
| `late` | `met` | target appears and matches; incident → `resolved` with `resolution_kind='reconciled'`, `verified_at` set | `wf03_expect_sweep`, `…/incidents/{incident}/verify` |
| `pending`, `late` | `failed` | permanent class (`Validation`, `Permission`, `Auth`, `Conflict`); incident `exchange_failed` (or `auth_failure`/`permission_denied`) | sweep / writer |
| `failed`, `late` | `closed` | linked incident resolved | incident resolve route |

`checks` reaching 10 stops calls; the row stays `late` for humans.

**Category map** (`src/workflows/recovery/category.rs`, one test per class): `Transient`→`transient` (HTTP 429 → kind `rate_limited`); `Auth`, `Permission`→`authorization`; `Validation`→`data` (kind `mapping_invalid` when the provider detail names a mapped field); `Conflict`→`conflict`; `NotFound`→`missing`; `Ambiguous`, `Unknown`→`unknown_outcome`.

### 11.4 X5 capability keys (added to `capability.rs` by the child that first uses them)

| const | key | provider lists | child |
|---|---|---|---|
| `INVOICE_LIST` | `invoice.list` | NetSuite | B1.2 |
| `DELIVERY_LIST` | `delivery.list` | Odoo | B1.2 |
| `SALES_ORDER_FIND` | `sales_order.find_by_external_id` | NetSuite | B1.2 |
| `PURCHASE_MATCH_READ` | `purchase_match.read` | Odoo (NetSuite after L7) | B2.1 |
| `STOCK_ON_HAND_READ` | `stock_on_hand.read` | Odoo, NetSuite | B2.2 |
| `STOCK_MOVEMENT_READ` | `stock_movement.read` | Odoo | B2.2 |
| `ORDERPOINT_LIST` | `orderpoint.list` | Odoo | B3 |
| `SUPPLIER_PRICE_READ` | `supplier_price.read` | Odoo | B3 |
| `REPLENISH_REQUEST` | `replenish.request` | Odoo (write, `action_replenish`) | B3 |
| `SALES_ORDER_LIST_CHANGED` | `sales_order.list_changed` | NetSuite | B4 |
| `FULFILLMENT_READ` | `fulfillment.read` | Odoo, NetSuite | B4 |
| `INVOICE_FROM_SALES_ORDER` | `invoice.create_from_sales_order` | NetSuite (write, transform) | B4 |

Probe checks: Odoo module presence via `fields_get` (R2-O9); NetSuite via `metadata-catalog?select=` (R2-N10). A failed key appears as `probe_failed:<key>` (§3.6).

### 11.5 Jobs (`src/jobs/kinds.rs`; each child adds only its own kinds)

Scheduled kinds are system jobs (no workspace) in `SCHEDULES`, like `wf01_tick`. Where the row says "fan-out", the system run enqueues one workspace job **of the same kind** per active pair, with payload `{"pair_id"}`; the per-pair job carries the keys shown.

| kind const | name | child | enqueue | keys |
|---|---|---|---|---|
| `WF03_EXPECT_SWEEP` | `wf03_expect_sweep` | B1.1 | `SCHEDULES` `Every::Minutes(5)` | system job |
| `WF03_HEALTH` | `wf03_health` | B1.1 | `SCHEDULES` `Every::Minutes(15)` | system job; one probe per non-`disconnected` connection |
| `WF05_REPORT_RUN` | `wf05_report_run` | B1.2 | `POST …/reports/cross/runs` and scheduled alerts | `dedupe_key = <report_run_id>` |
| `WF02_MATCH_SCAN` | `wf02_match_scan` | B2.1 | `SCHEDULES` `Every::Minutes(60)`, fan-out | `dedupe_key = "wf02_match_scan:<pair>"`, `concurrency_key = "wf02:<pair>"` |
| `WF02_MATCH_PO` | `wf02_match_po` | B2.1 | scan, `…/matches/{po_ref}/rerun` | `dedupe_key = "<pair>:<po_ref>"`, `concurrency_key = "wf02:<pair>"` |
| `WF04_STOCK_CHECK` | `wf04_stock_check` | B2.2 | `SCHEDULES` `Every::Minutes(60)`, fan-out; `POST …/stock-checks` | `dedupe_key = "wf04_stock_check:<pair>"`, `concurrency_key = "netsuite:<netsuite connection_id>"` |
| `WF06_SCAN` | `wf06_scan` | B3 | `SCHEDULES` `Every::Minutes(60)`, fan-out; `POST …/replenishment/scan` | `dedupe_key = "wf06_scan:<pair>"`, `concurrency_key = "wf06:<pair>"` |
| `WF06_EXECUTE` | `wf06_execute` | B3 | `dispatch::enqueue_execution` arm `"wf06_replenish"` | `dedupe_key = <execution_id>`, `max_attempts = 5` |
| `WF06_RECONCILE` | `wf06_reconcile` | B3 | execute, on `awaiting_reconciliation` | `dedupe_key = "wf06_reconcile:<execution_id>"`, `max_attempts = 10` |
| `WF07_TICK` | `wf07_tick` | B4 | `SCHEDULES` `Every::Minutes(1)` | system job; advances each run one step (CAS on `current_step`) |

`SCHEDULES` grows by 2 (B1.1), 1 (B2.1), 1 (B2.2), 1 (B3), 1 (B4). Execution of WF-07 action steps reuses `dispatch::enqueue_execution` with arm `"wf07_custom"` (B4) and kinds `wf07_execute` / `wf07_reconcile` with the same keys as WF-06 (`WF07_EXECUTE`, `WF07_RECONCILE`).

Cursor streams (§2.1 `integration_poll_cursors`): `wf02_match:<pair_id>`, `wf07_custom:<definition_id>`.

### 11.6 WF-02 PO, receipt and bill matching (B2.1)

Pair config adds `triad_owner: "odoo" | "netsuite"` (default `"odoo"`, D-21).

**`match_tolerances`**: `pair_id` (FK), `currency_ref text(1..64)`, `qty_pct numeric NOT NULL DEFAULT 0 CHECK (>= 0)`, `qty_abs numeric NOT NULL DEFAULT 0 CHECK (>= 0)`, `amount_pct numeric NOT NULL DEFAULT 0 CHECK (>= 0)`, `amount_abs_minor bigint NOT NULL DEFAULT 0 CHECK (>= 0)`. `UNIQUE (workspace_id, pair_id, currency_ref)`. No row = 0 (exact, D-24).

**`match_runs`**: `pair_id` (FK), `po_ref text(1..300)` (`odoo:<connection_id>:purchase.order:<id>`), `read_run_id uuid NULL` (FK → `ext_read_runs`), `inputs_hash text CHECK (~ '^[0-9a-f]{64}$')`, `status CHECK IN ('running','done','failed')`, `error_class` (same list as executions, NULL unless `failed`). `UNIQUE (workspace_id, pair_id, po_ref, inputs_hash)`.

**`match_lines`** (filled by one `INSERT … SELECT`; never updated)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| run_id | uuid | no | composite FK → `match_runs` ON DELETE CASCADE |
| po_line_ref | text(1..300) | no | `UNIQUE (run_id, po_line_ref)` |
| ordered_qty, received_qty, billed_qty | numeric | no | in the PO line UoM (R2-O2) |
| ordered_amount, billed_amount | numeric | yes | untaxed; NULL until F1 |
| currency_ref | text(1..64) | no | PO currency |
| control | text | no | `CHECK IN ('ordered','received')` (`purchase_method` `purchase` → `ordered`, `receive` → `received`) |
| result | text | no | `CHECK IN ('matched','within_tolerance','awaiting_receipt','awaiting_bill','mismatch','unverifiable')` |
| reasons | text[] | no | default `'{}'`; values from the `review_cases.reason` list; `CHECK ((result IN ('mismatch','unverifiable')) = (cardinality(reasons) > 0))` |
| draft_billed | boolean | no | default false; true when a draft bill counted (D-25 label "draft") |
| record_ids | uuid[] | no | the `ext_records` ids used |

**Routes**
| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/workflows/matches?pair=&result=&page=&page_size=` | view | — | list of `MatchSummary` | 422 unknown result | `workflows_matches_list` |
| GET `/workspace/{workspace}/workflows/matches/{po_ref}` | view | — | `{"data":MatchDetail}` (latest run) | 404 | `workflows_matches_get` |
| POST `/workspace/{workspace}/workflows/matches/{po_ref}/rerun` | view | — | 202 `{"message":"ok"}` | 404 | `workflows_matches_rerun` |
| GET `/workspace/{workspace}/review-cases?workflow_key=&status=&page=&page_size=` | view | — | list of `ReviewCase` | 422 unknown key | `review_cases_list` |
| POST `/workspace/{workspace}/review-cases/{case}/decide` | reconcile | `{"decision":"accept\|request_correction","reason","snapshot_seen":"uuid"}` + `Idempotency-Key` | `{"data":ReviewCase}` | 409 `snapshot_stale`, 409 `review_case_already_decided`, 422 reason | `review_cases_decide` |
| GET `/workspace/{workspace}/integrations/pairs/{pair}/tolerances` | view | — | `{"data":[Tolerance]}` | 404 | `integrations_tolerances_get` |
| POST `/workspace/{workspace}/integrations/pairs/{pair}/tolerances` | manage | `{"tolerances":[Tolerance]}` (full replace) | `{"message":"ok"}` | 404, 422 | `integrations_tolerances_update` |

`{po_ref}` is the percent-encoded `po_ref` text; an unknown or other-workspace ref → 404.

```jsonc
// MatchSummary
{ "po_ref", "pair_id", "po_name": "P00017|null", "currency_ref", "worst_result": "matched|…|unverifiable",
  "open_cases": 0, "as_of": "rfc3339 (read run fetched_at)", "run_id" }
// MatchDetail = MatchSummary + { "lines": [ { "po_line_ref", "product_label", "uom_label", "control": "ordered|received",
//   "ordered_qty": "10.00000000", "received_qty", "billed_qty", "ordered_amount": "…|null", "billed_amount": "…|null",
//   "draft_billed": false, "result", "reasons": ["over_billed"], "sources": [ { "record_id", "kind", "ext_id", "label" } ] } ],
//   "payment_state": "native value|null" }
// Tolerance
{ "currency_ref": "EUR", "qty_pct": "2", "qty_abs": "0", "amount_pct": "0", "amount_abs_minor": 0 }
// ReviewCase
{ "id", "workflow_key": "wf02_match|wf04_stock", "pair_id", "subject_ref", "reason", "status", "read_run_id", "as_of",
  "evidence": { "record_ids": [], "summary": "readable" },
  "decisions": [ { "decision", "actor_kind", "actor": { "user_id", "name" } | null, "reason", "created_at" } ],
  "created_at", "updated_at" }
```

### 11.7 WF-03 recovery routes (B1.1)

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/workflows/incidents?status=&kind=&category=&page=&page_size=` (extended) | view | — | list of `Incident` | 422 unknown category | `workflows_incidents_list` |
| GET `/workspace/{workspace}/workflows/incidents/{incident}` | view | — | `{"data":IncidentDetail}` | 404 | `workflows_incidents_get` |
| POST `/workspace/{workspace}/workflows/incidents/{incident}/verify` | reconcile | — + `Idempotency-Key` | `{"data":IncidentDetail}` | 409 `incident_already_resolved`, 422 `incident_not_verifiable` | `workflows_incidents_verify` |
| POST `/workspace/{workspace}/workflows/incidents/{incident}/resolve` (extended) | reconcile, not the requester | `{"note","resolution_kind":"reconciled\|manual_closed"}` (default `manual_closed`) + `Idempotency-Key` | `{"data":Incident}` | + 409 `incident_not_verified` | `workflows_incidents_resolve` |

Retry stays `POST …/executions/{execution}/retry`.

```jsonc
// Incident (extends §5.5)
{ …§5.5…, "category": "transient|authorization|data|conflict|missing|unknown_outcome|null",
  "diagnosis": { "sentence", "records": [], "last_attempt": {…}|null } | null,
  "verified_at": "rfc3339|null", "resolution_kind": "reconciled|manual_closed|null" }
// IncidentDetail = Incident + { "expectation": { "status","due_at","checks","last_checked_at","target_kind","target_external_id" } | null,
//   "timeline": [ { "kind","actor_kind","created_at","summary" } ] }   // from workflow_events
```

### 11.8 WF-04 stock (B2.2)

Pair config adds `stock_freshness_minutes: int 1..1440` (default 60) and `stock_threshold: "decimal string ≥ 0"` (default `"0"`) (D-43).

**`stock_location_scopes`**: `pair_id` (FK), `odoo_location_ids text[] NOT NULL CHECK (cardinality >= 1)`, `netsuite_location_id text(1..100)`, `expected_equal boolean NOT NULL DEFAULT false` (D-42), `label text(1..100)`. `UNIQUE (workspace_id, pair_id, netsuite_location_id)`.

**`stock_checks`**: `pair_id` (FK), `odoo_read_run_id uuid NULL`, `netsuite_read_run_id uuid NULL` (FKs → `ext_read_runs`), `definition text NOT NULL DEFAULT 'on_hand' CHECK (definition IN ('on_hand'))`, `freshness_minutes int NOT NULL`, `status CHECK IN ('running','done','failed')`, `error_class` (executions list, NULL unless `failed`).

**`stock_check_lines`** (one `INSERT … SELECT`; never updated)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| check_id | uuid | no | composite FK → `stock_checks` ON DELETE CASCADE |
| item_map_id | uuid | no | composite FK → `integration_mappings` (entity `product`) |
| scope_id | uuid | no | composite FK → `stock_location_scopes` |
| odoo_qty, netsuite_qty, diff | numeric | yes | `diff = odoo_qty - netsuite_qty` in SQL |
| odoo_fetched_at, netsuite_fetched_at | timestamptz | yes | |
| result | text | no | `CHECK IN ('equal','within_threshold','discrepancy','stale','unit_unmapped','not_expected_equal')` |
| reasons | text[] | no | default `'{}'`; `CHECK (reasons <@ ARRAY['item_not_found','permission_denied'])` |

`UNIQUE (check_id, item_map_id, scope_id)`. Case reason `stock_discrepancy`; evidence = quant record ids, NetSuite location record id, last 20 done move-line record ids.

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes` | view | — | `{"data":[StockScope]}` | 404 | `integrations_stock_scopes_get` |
| POST `/workspace/{workspace}/integrations/pairs/{pair}/stock-scopes` | manage | `{"scopes":[StockScopeInput]}` upsert by `netsuite_location_id`; absent ones deleted | `{"message":"ok"}` | 404, 422, 409 `scope_in_use` | `integrations_stock_scopes_update` |
| POST `/workspace/{workspace}/workflows/stock-checks` | view | `{"pair_id"}` + `Idempotency-Key` | 202 `{"data":{"stock_check_id"}}` | 404 pair | `workflows_stock_checks_create` |
| GET `/workspace/{workspace}/workflows/stock-checks?pair=&page=&page_size=` | view | — | list of `StockCheck` (no lines) | | `workflows_stock_checks_list` |
| GET `/workspace/{workspace}/workflows/stock-checks/{stock_check}?result=` | view | — | `{"data":StockCheck}` with `lines` | 404, 422 unknown result | `workflows_stock_checks_get` |

Review cases: the WF-02 routes with `workflow_key=wf04_stock`.

```jsonc
// StockScope / StockScopeInput (input has no id)
{ "id", "odoo_location_ids": ["8","12"], "netsuite_location_id": "3", "expected_equal": false, "label": "Main WH" }
// StockCheck
{ "id", "pair_id", "definition": "on_hand", "status": "running|done|failed", "error_category": "…|null",
  "freshness_minutes": 60, "counts": { "equal": 0, "within_threshold": 0, "discrepancy": 0, "stale": 0, "unit_unmapped": 0, "not_expected_equal": 0 },
  "created_at",
  "lines": [ { "item_label", "scope_label", "odoo_qty": "12.00000000|null", "netsuite_qty", "diff", "odoo_fetched_at", "netsuite_fetched_at",
               "result", "reasons": [], "case_id": "uuid|null" } ] }   // detail only
```
`counts` come from a SQL `GROUP BY result`.

### 11.9 WF-05 cross-ERP reports (B1.2)

**`report_join_rules`**: `pair_id` (FK), `rule_key text CHECK (rule_key IN ('so_external_id_template'))`, `template text(1..200) CHECK (template LIKE '%{source_id}%')` (e.g. `odoo-so-{source_id}`, D-51). `UNIQUE (workspace_id, pair_id, rule_key)`.

**`report_definitions`**: `pair_id` (FK), `template_key text CHECK IN ('fulfilled_without_invoice','rfq_vs_po')`, `params jsonb NOT NULL` (object ≤ 4 KiB, validated in Rust per template), `saved boolean NOT NULL DEFAULT false`, `created_by uuid REFERENCES users (id)`.

**`report_runs`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| definition_id | uuid | yes | composite FK → `report_definitions` |
| pair_id | uuid | no | composite FK |
| template_key | text | no | same CHECK as definitions |
| params | jsonb | no | object ≤ 4 KiB |
| tz | text(1..64) | no | workspace time zone (D-53) |
| date_from, date_to | date | no | `CHECK (date_from <= date_to)` |
| status | text | no | `CHECK IN ('queued','running','succeeded','partial','failed')`, default `'queued'` |
| odoo_read_run_id, netsuite_read_run_id | uuid | yes | composite FKs → `ext_read_runs` |
| as_of | timestamptz | yes | oldest `fetched_at` of the two read runs |
| created_at, updated_at | timestamptz | no | |

**`report_rows`** (never updated): `run_id` (FK, CASCADE), `left_record_id uuid NOT NULL` (FK → `ext_records`), `right_record_ids uuid[] NOT NULL DEFAULT '{}'`, `match_state text CHECK IN ('matched','unmatched','ambiguous')`, `currency_ref text(1..64) NULL`, `amount numeric NULL`. `CHECK ((match_state = 'unmatched') = (cardinality(right_record_ids) = 0))`, `CHECK ((match_state = 'ambiguous') = (cardinality(right_record_ids) > 1))`. Totals are `SELECT currency_ref, match_state, sum(amount), count(*) … GROUP BY currency_ref, match_state` at read time; no stored totals.

`scheduled_reports.report` += `cross_erp_exceptions` (D-54; mails only the member's own login).

Template params (both templates): `{"date_from":"yyyy-mm-dd","date_to":"yyyy-mm-dd"}`; any other key → 422 field error (`errors.params`).

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/reports/cross/templates` | view | — | `{"data":[ReportTemplate]}` | | `reports_cross_templates_list` |
| POST `/workspace/{workspace}/reports/cross/runs` | view | `{"template_key","pair_id","date_from","date_to"}` + `Idempotency-Key` | 202 `{"data":{"report_run_id"}}` | 404 pair, 422 fields | `reports_cross_runs_create` |
| GET `/workspace/{workspace}/reports/cross/runs/{run}?match_state=&page=&page_size=` | view | — | `{"data":ReportRun}` | 404 | `reports_cross_runs_get` |
| POST `/workspace/{workspace}/reports/cross/definitions` | view | `{"template_key","pair_id","params","saved"}` | 201 `{"data":{"report_definition_id"}}` | 422 | `reports_cross_definitions_create` |
| GET `/workspace/{workspace}/reports/cross/definitions` | view | — | list of `ReportDefinition` | | `reports_cross_definitions_list` |

```jsonc
// ReportTemplate
{ "key": "fulfilled_without_invoice|rfq_vs_po", "title": "readable", "params": ["date_from","date_to"] }
// ReportRun
{ "id", "template_key", "pair_id", "status": "queued|running|succeeded|partial|failed", "partial_reason": "row_ceiling|page_limit|null",
  "error_category": "…|null", "tz": "Europe/Bucharest", "date_from", "date_to", "as_of": "rfc3339|null",
  "totals": [ { "currency_ref": "EUR", "match_state": "unmatched", "amount": "123.45", "count": 3 } ],
  "counts": { "matched": 0, "unmatched": 0, "ambiguous": 0 },
  "rows": [ { "left": { "record_id", "kind", "ext_id", "label", "doc_date", "event_at" },
              "right": [ { "record_id", "kind", "ext_id", "label" } ], "match_state", "currency_ref", "amount" } ] }
// ReportDefinition
{ "id", "template_key", "pair_id", "params": {}, "saved": true, "created_by": { "user_id","name" }, "created_at" }
```

### 11.10 WF-06 replenishment (B3)

**`replenish_proposals`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| pair_id | uuid | no | composite FK |
| orderpoint_ref, product_ref, location_ref | text(1..300) | no | source refs `odoo:<connection_id>:<model>:<id>` |
| supplier_ref | text(1..300) | yes | |
| qty | numeric | no | = Odoo `qty_to_order`, `CHECK (qty > 0)` |
| uom_ref | text(1..300) | no | |
| unit_price | numeric | yes | supplierinfo price, unrounded |
| currency_ref | text(1..64) | yes | |
| est_cost | numeric | yes | `unit_price × qty` rounded to the currency's decimals, in SQL; label "estimate" |
| rationale | jsonb | no | `{"min","max","forecast","in_progress","qty_to_order","read_run_ids":[uuid]}` (decimal strings) |
| status | text | no | `CHECK IN ('draft','blocked','pending_approval','approved','rejected','executing','done','superseded')` |
| blocked_reasons | text[] | no | default `'{}'`; values `missing_supplier`, `rfq_linked_to_netsuite_po`, `netsuite_on_order_unacknowledged`, `unmapped`; `CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0))` |
| on_order_acknowledged_by | uuid | yes | `REFERENCES users (id)` |
| approval_request_id | uuid | yes | composite FK |
| execution_id | uuid | yes | composite FK |
| result_rfq_ref | text(1..300) | yes | `CHECK (status <> 'done' OR result_rfq_ref IS NOT NULL)` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, pair_id, orderpoint_ref) WHERE status IN ('draft','blocked','pending_approval','approved','executing')` (`replenish_proposals_one_open`).

**State machine**
| from | to | trigger | writer |
|---|---|---|---|
| (new) | `draft` / `blocked` | `wf06_scan` (auto orderpoints skipped, D-62) | scan |
| `blocked` | `draft` | reasons cleared (rescan or acknowledge) | scan / acknowledge route |
| `draft` | `pending_approval` | submit (creates the approval request) | submit route |
| `pending_approval` | `approved` / `rejected` | approval decided (existing approve/reject/return; `return` → `rejected`) | approvals decide, same tx |
| `approved` | `executing` | execution row created, `wf06_execute` enqueued | approvals decide |
| `executing` | `done` | draft RFQ read back (`finish_succeeded`) | `wf06_execute` / `wf06_reconcile` |
| any non-terminal | `superseded` | next scan `qty_to_order = 0` | scan |

Terminal: `rejected`, `done`, `superseded`. Approval request for a proposal: `workflow_key = 'wf06_replenish'`, `subject_ref = orderpoint_ref`, `required_permission = 'integration.approve'` (D-64, no threshold policy), `amount_minor` = `est_cost` in minor units (SQL; 0 when `est_cost` is NULL), snapshot `{"v":1,"proposal":{…row…}}`. Execution: `target_ref = odoo:<connection_id>:purchase.order:<rfq id>`; expectation `target_kind = 'stock.warehouse.orderpoint'`, `target_external_id = <orderpoint id>`.

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/workflows/replenishment?pair=&status=&page=&page_size=` | view | — | list of `ReplenishProposal` | 422 unknown status | `workflows_replenishment_list` |
| POST `/workspace/{workspace}/workflows/replenishment/scan` | approve | `{"pair_id"}` | 202 `{"message":"ok"}` | 404 pair | `workflows_replenishment_scan` |
| POST `/workspace/{workspace}/workflows/replenishment/{proposal}/submit` | approve | — + `Idempotency-Key` | 201 `{"data":{"approval_request_id"}}` | 409 `proposal_state_changed` | `workflows_replenishment_submit` |
| POST `/workspace/{workspace}/workflows/replenishment/{proposal}/acknowledge` | approve | `{"reason"}` + `Idempotency-Key` | `{"data":ReplenishProposal}` | 409 `proposal_state_changed` | `workflows_replenishment_acknowledge` |

```jsonc
// ReplenishProposal
{ "id", "pair_id", "status", "blocked_reasons": ["missing_supplier"], "product_label", "location_label", "supplier_label": "…|null",
  "qty": "5.00000000", "uom_label", "unit_price": "1.335|null", "currency_ref": "EUR|null", "est_cost": "4.01|null",
  "rationale": { "min","max","forecast","in_progress","qty_to_order" }, "netsuite_on_order": "0|null", "as_of",
  "approval_request_id": "uuid|null", "execution": ExecutionSummary | null, "result_rfq_ref": "…|null", "created_at", "updated_at" }
```

### 11.11 WF-07 definitions and runs (B4)

**`workflow_definitions`**: `key text CHECK (key ~ '^[a-z][a-z0-9_]{0,63}$')`, `title text(1..200)`, `status CHECK IN ('draft','published','retired')` default `'draft'`, `created_by uuid REFERENCES users (id)`. `UNIQUE (workspace_id, key)`.

**`workflow_definition_versions`**: `definition_id` (FK), `version int CHECK (version >= 1)`, `spec jsonb` (object ≤ 65536), `spec_hash text CHECK (~ '^[0-9a-f]{64}$')`, `validation jsonb` (ValidationReport), `created_by uuid REFERENCES users (id)`, `published_by uuid NULL REFERENCES users (id)`, `published_at timestamptz NULL`. `UNIQUE (definition_id, version)`; `CHECK ((published_by IS NULL) = (published_at IS NULL))`; `CHECK (published_by IS NULL OR published_by <> created_by)` (D-74). Trigger `workflow_definition_versions_frozen`: UPDATE when `OLD.published_at IS NOT NULL`, or DELETE, raises `restrict_violation` (K5 style).

**`workflow_runs`**: `version_id` (FK), `trigger_ref text(1..300)` (`netsuite:<connection_id>:salesOrder:<id>`), `correlation_id` (`^vz-[0-9a-f]{32}$`, `UNIQUE (workspace_id, correlation_id)`), `status CHECK IN ('running','waiting_approval','waiting_data','waiting_handoff','failed','succeeded','cancelled')`, `current_step int NOT NULL DEFAULT 0 CHECK (>= 0)`.

**`workflow_run_steps`**: `run_id` (FK), `step_no int CHECK (>= 0)`, `step_key text(1..64)`, `capability_key text(1..100) NULL`, `status CHECK IN ('pending','running','waiting','done','failed','skipped','handed_off')`, `input jsonb`, `output jsonb NULL`, `due_at timestamptz NULL` (waits), `approval_request_id uuid NULL`, `execution_id uuid NULL` (composite FKs). `UNIQUE (run_id, step_no)`.

**Spec JSON v1** (what Verzo drafts and the validator reads)
```jsonc
{ "v": 1, "title": "Wholesale order",
  "steps": [ { "key": "s1", "kind": "trigger|condition|approval|action|wait_until|manual_handoff",
               "library": "sales_order_created|approval|check_stock|request_purchasing|wait_fulfillment|invoice_after_fulfillment|manual_handoff",
               "params": { … per library step … },
               "condition": { "left": "s2.output.short_qty", "op": "eq|ne|gt|gte|lt|lte|exists", "right": "0" } | null,
               "instructions": "for manual_handoff|null" } ] }
```
Condition comparisons of numbers run in SQL `numeric`; no expressions, no code.

**Step library v1**
| library key | kind | capability key | side_effect | gate |
|---|---|---|---|---|
| `sales_order_created` | trigger | `sales_order.list_changed` | no | L10 |
| `approval` | approval | — (Flow approval) | no | — |
| `check_stock` | action (read) | `stock_on_hand.read` | no | L11 |
| `request_purchasing` | action | `replenish.request` (via a WF-06 proposal) | yes | L12 |
| `wait_fulfillment` | wait_until | `fulfillment.read` | no | L11 / L13 |
| `invoice_after_fulfillment` | action | `invoice.create_from_sales_order` | yes | **L14** |
| `manual_handoff` | manual_handoff | — | no | — |

**Definition state machine:** `draft` → `published` (first version published) → `retired` (route). A version is immutable once `published_at` is set. A run pins `version_id`.

**Run state machine**
| from | to | trigger |
|---|---|---|
| (new) | `running` | trigger step fires (`wf07_tick`) |
| `running` | `waiting_approval` / `waiting_data` / `waiting_handoff` | approval step, wait step, handoff step |
| `waiting_approval` | `running` | approval approved; rejected/returned → `failed` |
| `waiting_data` | `running` | wait read satisfied; deadline passed opens incident `waiting_data` (run stays `waiting_data`) |
| `waiting_handoff`, `waiting_data` | `running` | `POST …/runs/{run}/resume` |
| `running` | `succeeded` / `failed` | last step done / step failed |
| any non-terminal | `cancelled` | `POST …/runs/{run}/cancel` (never undoes side effects; event recorded) |

Terminal: `succeeded`, `failed`, `cancelled`. Step: `pending → running → done | failed | waiting | handed_off`; `waiting → done | failed`; `pending → skipped` (condition false).

| method + path | permission | body | success | errors | operation_id |
|---|---|---|---|---|---|
| POST `/workspace/{workspace}/workflows/definitions/validate` | manage | `{"spec"}` | `{"data":ValidationReport}` | 422 not an object | `workflows_definitions_validate` |
| POST `/workspace/{workspace}/workflows/definitions` | manage | `{"key","title","steps"}` (new key → definition + v1; existing key → next draft version) | 201 `{"data":{"definition_id","version"}}` | 422 | `workflows_definitions_create` |
| GET `/workspace/{workspace}/workflows/definitions` | view | — | list of `WorkflowDefinition` | | `workflows_definitions_list` |
| GET `/workspace/{workspace}/workflows/definitions/{definition}` | view | — | `{"data":WorkflowDefinition}` with `versions` | 404 | `workflows_definitions_get` |
| POST `/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/test` | manage | — | `{"data":{"steps":[…dry run…],"writes":0}}` | 404, 422 `definition_invalid` | `workflows_definitions_test` |
| POST `/workspace/{workspace}/workflows/definitions/{definition}/versions/{version}/publish` | manage | — + `Idempotency-Key` | `{"data":WorkflowDefinition}` | 403 `four_eyes_required`, 409 `version_already_published`, 422 `definition_invalid`, 422 `gate_not_passed` | `workflows_definitions_publish` |
| POST `/workspace/{workspace}/workflows/definitions/{definition}/retire` | manage | — | `{"data":WorkflowDefinition}` | 404 | `workflows_definitions_retire` |
| GET `/workspace/{workspace}/workflows/runs?definition=&status=&page=&page_size=` | view | — | list of `WorkflowRun` | | `workflows_runs_list` |
| GET `/workspace/{workspace}/workflows/runs/{run}` | view | — | `{"data":WorkflowRun}` with `steps` | 404 | `workflows_runs_get` |
| POST `/workspace/{workspace}/workflows/runs/{run}/resume` | manage | `{"reason"}` + `Idempotency-Key` | `{"data":WorkflowRun}` | 409 `run_state_changed` | `workflows_runs_resume` |
| POST `/workspace/{workspace}/workflows/runs/{run}/cancel` | manage | `{"reason"}` + `Idempotency-Key` | `{"data":WorkflowRun}` | 409 `run_state_changed` | `workflows_runs_cancel` |

```jsonc
// ValidationReport
{ "ok": false, "errors": [ { "step": "s3", "code": "unknown_capability|missing_field|side_effect_without_approval|capability_unavailable", "message": "readable" } ],
  "steps": [ { "step": "s3", "owner_system": "netsuite|odoo|flow", "dangerous": true, "gate": "L14", "gate_passed": false } ] }
// WorkflowDefinition
{ "id", "key", "title", "status": "draft|published|retired", "created_by": { "user_id","name" },
  "versions": [ { "version": 1, "spec_hash", "validation": ValidationReport, "created_by", "published_by": {…}|null, "published_at": "…|null" } ] }
// WorkflowRun
{ "id", "definition_id", "version": 1, "trigger_ref", "correlation_id", "status", "current_step": 2, "created_at", "updated_at",
  "steps": [ { "step_no","step_key","capability_key","status","due_at","approval_request_id","execution": ExecutionSummary|null } ] }
```

### 11.12 Verzo tools (`apps/office/lib/voice/operation-policy.json`)

| operation_id | disposition | risk | authorization `allOf` | other |
|---|---|---|---|---|
| `reports_cross_templates_list` | execute | read | `integration.view` | `retry.mode: "reconcile_only"` |
| `reports_cross_runs_create` | execute | read | `integration.view` | `retry.mode: "reconcile_only"` |
| `reports_cross_runs_get` | execute | read | `integration.view` | `retry.mode: "reconcile_only"` |
| `reports_cross_definitions_create` | execute | write | `integration.view` | `confirmationFields: ["template_key"]` |
| `workflows_definitions_validate` | execute | read | `integration.manage` | |
| `workflows_definitions_create` | execute | write | `integration.manage` | `confirmationFields: ["title","steps"]` |
| `workflows_runs_list` | execute | read | `integration.view` | |
| `workflows_runs_get` | execute | read | `integration.view` | |

Every other new operation above is `disposition: "internal"`, explicitly including `workflows_definitions_publish`, `workflows_runs_resume`, `workflows_runs_cancel`. The catalog is regenerated by the child that edits the policy (B1.2, B4).

### 11.13 Error code registry additions (`AppError::Reason`, K14)

| status | code | where | message |
|---|---|---|---|
| 409 | `snapshot_stale` | review case decide | `This record changed in the source system after this check. Run the check again before deciding.` |
| 409 | `review_case_already_decided` | review case decide | `This case was already decided.` |
| 409 | `incident_not_verified` | incident resolve `reconciled` | `This incident has no verified read-back yet. Run Verify first, or close it by hand with a reason.` |
| 422 | `incident_not_verifiable` | incident verify | `This incident has no record to check against.` |
| 409 | `scope_in_use` | stock-scopes update | `This location pair has check history and cannot be removed.` |
| 409 | `proposal_state_changed` | replenishment submit, acknowledge | `This proposal changed state. Reload and try again.` |
| 403 | `four_eyes_required` | definition publish | `You cannot publish a version you wrote.` |
| 409 | `version_already_published` | definition publish | `This version is already published.` |
| 422 | `definition_invalid` | definition test, publish | `This workflow has problems. Fix them before you publish.` |
| 422 | `gate_not_passed` | definition publish (D-73) | `A step in this workflow is not verified yet and cannot be published.` |
| 409 | `run_state_changed` | run resume, cancel | `This run changed state. Reload and try again.` |

Existing codes reused unchanged: `four_eyes_required` (WF-06 approvals, incident resolve), `incident_already_resolved`, `execution_state_changed`, `retry_needs_grant`, `retry_already_granted`, `approval_*`. The UI maps every code to a readable sentence; raw codes never show on screen.

### 11.14 Event kinds (`workflow_events.kind`, no CHECK list)

WF-06 and WF-07 executions reuse the WF-01 kinds (§3.7). New: `expectation_met`, `expectation_late`, `expectation_failed`, `incident_verified` (B1.1); `proposal_submitted`, `proposal_superseded` (B3); `run_step`, `run_cancelled` (B4).

### 11.15 Resolved by B0a

| # | item | choice | reason |
|---|---|---|---|
| R-1 | Path param `{ws}` in the plan | `{workspace}` and resource-named params (`{case}`, `{incident}`, `{stock_check}`, `{run}`, `{proposal}`, `{definition}`, `{version}`) | K9 and every WF-01 route (§5) |
| R-2 | `GET\|PUT …/tolerances`, `GET\|PUT …/stock-scopes` | `GET` + `POST` (full replace / upsert) | K9: no PUT or PATCH in this API |
| R-3 | Tolerance and stock-scope writes permission | `integration.manage` | they are pair configuration; pair routes use manage (§5.2) |
| R-4 | `ext_records.kind`, `ext_read_runs.purpose` lists | full lists created once in B1.2 | plan gives `CHECK(...)` with no values; one list avoids five widening migrations |
| R-5 | Read-run partial message | `partial_reason` (`row_ceiling`, `page_limit`) | plan requires the UI to say why; WF-01 stores codes, not text |
| R-6 | `qty`/`amount` precision | unconstrained `numeric` | plan says exact numeric; Odoo prices are unrounded (R2-O8), so `numeric(24,8)` (K25) could truncate |
| R-7 | Case decisions in WF-04 (`explained`, `correction_requested`) vs WF-02 (`accept`, `request_correction`) | one set: `accept`, `request_correction`; WF-04 UI label "Explained" | the plan uses one shared `review_cases` table (X3) and one decide route |
| R-8 | System case moves | `review_case_decisions.decision` adds `resolve_verified`, `supersede` with `actor_kind='system'` | the decisions table is the only append-only log for cases; `workflow_events` needs an execution or request |
| R-9 | `open → resolved_verified` | allowed (not only from `awaiting_correction`) | otherwise a case stays open after the data is fixed |
| R-10 | Stale check input `snapshot_seen` | the `read_run_id` (uuid) shown to the user | plan names the field, not its type |
| R-11 | Citing records on results | `match_lines.record_ids uuid[]`, `review_cases.evidence.record_ids` | plan rule "every result cites the `ext_records` rows it used" |
| R-12 | Draft bill label | `match_lines.draft_billed boolean` | D-25 needs the "draft" label per line |
| R-13 | WF-04 "item gone" reason | `stock_check_lines.reasons` with `item_not_found`, `permission_denied` | plan test needs a readable reason; mirrors `match_lines.reasons` |
| R-14 | WF-04 window and threshold storage | pair config `stock_freshness_minutes` (60), `stock_threshold` ("0") | D-43 defaults; plan has no column; WF-01 keeps such settings in pair config |
| R-15 | Incident resolve CHECKs | WF-01 CHECKs on `resolved_by`/`note` relaxed to allow a system `reconciled` close; `manual_closed` still needs user + note; backfill `manual_closed` | plan test `wf03_late_then_met_auto_verifies` resolves with no user |
| R-16 | `category` on WF-01 incident kinds | NULL | plan defines categories only for the new failure flow; no source maps WF-01 kinds |
| R-17 | Incident resolve without `resolution_kind` | defaults to `manual_closed` | keeps the WF-01 UI body `{"note"}` valid |
| R-18 | Expectation target connection | from `external_links` by `correlation_id` | plan's identity rule; no extra column |
| R-19 | WF-06 expectation target | `target_kind='stock.warehouse.orderpoint'`, id = orderpoint id | `action_replenish` takes no external id; plan's verify re-reads the orderpoint |
| R-20 | Per-pair schedules | system job of the same kind fans out per active pair (`{pair_id}` payload) | K16 schedules are global; avoids extra tick kinds |
| R-21 | `concurrency_key` "pair" | `wf02:<pair>`, `wf06:<pair>`; WF-04 `netsuite:<connection_id>` | K17 keys are global; WF-01 uses `wf01:<pair>` |
| R-22 | WF-07 action-step execution kinds | `wf07_execute`, `wf07_reconcile` | plan says action steps create executions (W1) but names no job; mirrors WF-06/WF-01 |
| R-23 | WF-07 incident on late wait | kind `waiting_data` | plan text "`waiting_data` incident" |
| R-24 | WF-07 trigger step | library `sales_order_created`, capability `sales_order.list_changed`, gate L10 | plan has a `trigger` kind but names no trigger; the wholesale example (D-71) starts from a NetSuite SO |
| R-25 | WF-07 step library keys | `approval`, `check_stock`, `request_purchasing`, `wait_fulfillment`, `invoice_after_fulfillment`, `manual_handoff` | plan names the steps in prose only |
| R-26 | WF-07 condition operators | `eq, ne, gt, gte, lt, lte, exists`, compared in SQL | plan says "fixed operator set" without names |
| R-27 | WF-07 approval rows | `workflow_key='wf07_custom'`, `subject_ref='wf07:<run_id>:<step_no>'`, `amount_minor=0`, `currency_ref='XXX'`, `currency_decimals=0`; each side-effect step needs its own preceding approval step | `approval_requests` needs these columns; `workflow_executions.approval_request_id` is UNIQUE |
| R-28 | Wait deadline storage | `workflow_run_steps.due_at` | plan: "waits poll … with a deadline" |
| R-29 | Publish path `…/versions/{v}/publish` | under `/workflows/definitions/{definition}/versions/{version}/publish` | matches the plan's `test` route |
| R-30 | Resume/cancel permission | `integration.manage` | matches WF-01 `…/executions/{execution}/retry` |
| R-31 | Missing list routes | `workflows_definitions_list`, `workflows_stock_checks_list`, `reports_cross_definitions_list` (plan `POST\|GET`) | the plan's Office pages need lists; read-only, `integration.view` |
| R-32 | Replenishment scan / submit / acknowledge permission | `integration.approve` | plan rule "Proposals use `integration.approve`" |
| R-33 | WF-06 approval amount | `amount_minor` = SQL-rounded `est_cost`, 0 when unknown; `required_permission='integration.approve'` | D-64 one approval, no threshold policy; column is NOT NULL |
| R-34 | Approval `return` on a proposal | proposal → `rejected` | proposal states have no `returned` |
| R-35 | `customer` mapping entity | added by B4 | X6 names it; only WF-07 SO steps need it (WF-05 joins by template, D-51) |
| R-36 | Async create responses | 202 `{"data":{"<x>_id"}}` for report runs and stock checks; 202 `{"message":"ok"}` for rerun and scan | K10 id style; plan says "202 + run id" |
| R-37 | Error codes and messages in §11.13 | named here | the plan names only `snapshot_stale`; messages follow the WF-01 wording style |
| R-38 | **OPEN to parent:** WF-06 failed write | proposal stays `executing` while its execution is not terminal; plan test "`failed`, category `data`" read as expectation `failed` + incident category `data` | plan's proposal states have no failure state; B3 asks the parent before adding one |

### 11.16 Resolved by B1.1 (2026-11-21, parent approved)

| # | item | choice | reason |
|---|---|---|---|
| B1.1-A | R-17 at the database | `BEFORE INSERT OR UPDATE` trigger `workflow_incidents_default_kind`: `status = 'resolved'` with `resolution_kind` NULL and `resolved_by` set → `manual_closed` | a person's resolve written without a kind (WF-01 raw SQL, `tests/api/approvals_schema.rs`) stays valid; the system close still needs `reconciled` + `verified_at` |
| B1.1-B | Expectation target connection (changes R-18) | the execution's pair (`workflow_executions` → `approval_requests` → `integration_pairs.target_connection_id`); `external_links` only when `execution_id` is NULL | `external_links` rows exist only after a verified success, so a pending or late expectation has none |

### 11.17 Resolved by B1.2 (2026-11-21, parent approved)

| # | item | choice | reason |
|---|---|---|---|
| B1.2-A | `report_rows` CHECKs (changes §11.9) | `CHECK ((match_state = 'unmatched') = (cardinality(right_record_ids) = 0))` and `CHECK (match_state <> 'ambiguous' OR cardinality(right_record_ids) > 1)`. `ambiguous` = more than one NetSuite sales order matches the template; a `matched` row may cite one sales order's several invoices | the frozen CHECK made a partly invoiced delivery (one SO, two invoices) impossible to store as `matched` |
| B1.2-B | `rfq_vs_po` window | Odoo `purchase.order.write_date` inside the window; UI and Verzo label it "changed in window", never "ordered" | `purchase.order.date_order` is in no facts pack; `write_date` is the field WF-01 already polls (O1) |
| B1.2-C | NetSuite invoice discovery window (`fulfilled_without_invoice`) | `tranDate ON_OR_AFTER` the earliest matched NetSuite SO `tranDate`, labelled | an invoice made from a sales order is not dated before it; `date_from` would miss invoices issued before the delivery window |
| B1.2-D | Odoo row ceiling | our own 100,000-row cap, same `row_ceiling` reason, labelled as ours | Odoo documents no ceiling (R2-N8 is NetSuite only) |
| B1.2-E | `cross_erp_exceptions` content | the member's `saved` definitions: latest finished run counts and per-currency totals; each slot also queues one fresh run per saved definition | no new column on `scheduled_reports` |
| B1.2-F | WF-05 pair setup (parent decision) | `POST …/integrations/pairs` accepts `workflow_key: "wf05_report"` (same sides: Odoo source, NetSuite target). Activation of a report pair checks only that both connections are active; WF-01's Odoo approval controls do not apply | a report pair only reads; without a route the feature could only be set up with SQL |
| B1.2-G | Join rule routes (parent decision) | `GET` and `POST …/integrations/pairs/{pair}/join-rules/{rule}` (`integrations_join_rules_get` view, `integrations_join_rules_save` manage), `rule` = `so_external_id_template`; POST inserts or replaces by `(pair, rule_key)`; `{template}` 1..200 chars containing `{source_id}`; 404 for another workspace's pair, a non-report pair or another rule. Both `internal` in the Verzo policy | K9 has no PUT (R-2), so the upsert is a POST |
| B1.2-H | Review limits (rust + security review) | a run covers at most 366 days, years 2000..2100; a run for the same pair, template and dates while one is queued or running answers with that run (no second job); at most 10 saved definitions per member; one-by-one NetSuite record reads stop at 5,000 per run (`partial`, `page_limit`); deliveries without a sale order are left out; a sale order's amount counts on its first delivery only (backorders); NetSuite ids must be `[0-9A-Za-z_-]` | bounded load on the customer's systems; no false exceptions or double totals |

### 11.18 Resolved by B2.1 (2026-11-21, parent approved)

| # | item | choice | reason |
|---|---|---|---|
| B2.1-Q1 | Control policy read | `product.product` `search_read` fields `["purchase_method"]`; UNVERIFIED (template delegation is in no facts pack), added to L11 | `purchase_method` lives on `product.template` (R2-O2); no pack names the path from a PO line's `product_id` |
| B2.1-Q2 | X1 `NewRecord` | gains `item_ref`, `uom_ref`, `qty` (columns already in §11.2); WF-05 passes `None` | WF-02 stores line product, unit and quantity |
| B2.1-Q3 | WF-02 pair setup | `POST …/integrations/pairs` accepts `workflow_key: "wf02_match"`; config `triad_owner` (`odoo` default, `netsuite`); activation checks only that both connections are active; the scan skips `netsuite` pairs until L7 + L10 | same reason as B1.2-F |
| B2.1-Q4 | Tolerance rule | within when the difference ≤ `greatest(qty_abs, |base| × qty_pct / 100)`, computed in SQL | plan gives fields, not the rule |
| B2.1-Q5 | `price_variance`, `stale_snapshot` | not emitted in B2.1; amounts are stored and shown; amount tolerances stored, unused | plan gives no price formula; R3 UNVERIFIED #2 |
| B2.1-Q6 | Change scan | `purchase.order` `state = 'purchase'` and `write_date > cursor`; UNVERIFIED whether a receipt or bill bumps the PO `write_date`, added to L11; `…/rerun` covers a miss | O1 is the documented polling field |
| B2.1-Q7 | Decide when Odoo cannot be read | 409 `snapshot_stale` (also when the PO is gone) | conservative; no new code |
| B2.1-Q8 | Permanent read failure (403 AccessError etc.) | `match_runs` `failed` + `error_class`, no lines, no case; list and detail show `worst_result = unverifiable` | `match_lines` needs a reason for `unverifiable`; no reason fits a permission error |
| B2.1-A | Quantities compared | Odoo's own `product_qty`, `qty_received`, `qty_invoiced` (all in the line UoM, R2-O2); bill lines are read for currency, draft flag, amounts and citations only | no UoM conversion (§3.2) |
| B2.1-B | Inputs hash | sha256 in SQL over the read run's records and the pair's tolerances | a tolerance change is a new input |
| B2.1-C | Fake Odoo for WF-02 | own test-only `workflows/wf02_match/fake_odoo.rs` (WF-01's fake untouched) | keeps WF-01's fake stable |
| B2.1-D | Office nav | Sync problems matches `/integrations/incidents` only; PO matching gets `/integrations/matching` | both live under `/integrations` |

### 11.19 Resolved by B2.2 (2026-11-30, parent approved)

| # | item | choice | reason |
|---|---|---|---|
| B2.2-Q1 | X1 `NewRecord` | gains `location_ref` (column in §11.2); earlier callers pass `None` | quants and NetSuite item locations carry a location |
| B2.2-Q2 | Product unit record | Odoo `product.product` `uom_id` stored as kind `product_policy` (`item_ref`, `uom_ref`) | §11.2 kind list has no `product`; no widening in §11.1 |
| B2.2-Q3 | `stock_check_lines.item_map_id` | composite FK `ON DELETE CASCADE` | §11.3 "mapping removed → superseded" needs the mapping delete to work; the case and its evidence stay |
| B2.2-Q4 | `stock_location` mapping entity | DB CHECK widened only; mapping DTO list unchanged | `stock_location_scopes` is the location mapping |
| B2.2-Q5 | Read failure 401/403 | check `failed` + `error_class`, no lines (as B2.1-Q8); line reason `permission_denied` unused | NetSuite and Odoo refuse per record type, not per item |
| B2.2-Q6 | Decide on a WF-04 case | status CAS + `snapshot_seen = read_run_id` only; no live re-read | no single record's change date covers a sum of quants; each discrepancy refreshes `read_run_id` |
| B2.2-Q7 | NetSuite item 404 | line `discrepancy` + `{item_not_found}`, `netsuite_qty` NULL; a case opens only when the scope `expected_equal` | §5.5 "blocked with readable reason" |
| B2.2-Q8 | Stale | either side's `fetched_at` older than `stock_freshness_minutes` at compare time; no fallback to an older NetSuite read | plan rule; smallest version |
| B2.2-Q9 | Units | compare when the product's Odoo `uom_id` has a `uom` mapping on the pair; the NetSuite unit is not checked | NetSuite per-location unit UNVERIFIED (L9) |
| B2.2-A | Result order | `unit_unmapped`, `stale`, `not_expected_equal`, `discrepancy` + `item_not_found`, `equal`, `within_threshold`, `discrepancy` | one rule, in SQL |
| B2.2-B | Odoo locations | exact scope ids (no `child_of`), quants summed only where the location's `usage = 'internal'` | §5.2 "explicitly mapped internal locations" |
| B2.2-C | NetSuite location row missing on a found item | on hand read as 0, UNVERIFIED (L9) | RAB names the element, not its absence |
| B2.2-D | Explanations | last 20 done `stock.move.line` (`'|'` on `location_id` / `location_dest_id`, UNVERIFIED over JSON-2 until the L11 step) for at most 50 discrepancy lines per check; best effort, a failed move read keeps the quants as evidence | bounded calls per hourly check |
| B2.2-E | Run now | a `running` check of the pair answers with its id; the pair job finishes the oldest `running` check | one live job per dedupe key (§11.5) |
| B2.2-F | Office | `/integrations/stock` (location pairs, latest check, result filter, cases); `?pair=` picks the pair; mappings link shown for `wf04_stock` pairs; freshness/threshold set through the pair config (no form) | plan UI scope |


### 11.20 Resolved by B3 (2026-11-30, parent approved)

| # | item | choice | reason |
|---|---|---|---|
| B3-Q1 (R-38) | Permanent Odoo rejection | proposal status `failed` (terminal, outside `replenish_proposals_one_open`); execution `failed`, expectation `failed`, incident category `data` | otherwise the one-open index blocks the orderpoint for ever |
| B3-Q2 (changes B1.1-B for WF-06) | Expectation target | the pair's **source** connection (Odoo) for `wf06_replenish` incidents; the WF-03 sweep makes no provider call for WF-06 (reconcile owns the Odoo reads) and only turns the row `late` | WF-06 writes to Odoo, not NetSuite |
| B3-Q3 | After reject/return | `approvals …/resubmit` refused for `wf06_replenish` (409 `approval_not_resubmittable`); the scan proposes again only when `qty_to_order` differs from the rejected one | a declined proposal would otherwise come back every hour |
| B3-Q4 | Pre-check change | orderpoint gone, now `auto`, other `qty_to_order` (SQL compare) or a new WF-01-linked RFQ → execution `cancelled` + proposal `superseded`; after a call may have left (`remote_attempts > 0`) → reconciliation instead | the next scan proposes from fresh data |
| B3-Q5 | NetSuite hint | item-level `quantityOnOrder` (all locations, R2-N5 body field) of the product's `product` mapping on the pair; read failure or unmapped item → "not checked", not blocking; at most 500 item reads per scan (`partial`, `page_limit`) | per-location needs WF-04's location mapping and `expandSubResources` (L9) |
| B3-Q6 | Estimate vendor | orderpoint `supplier_id` (read as a `product.supplierinfo` id, UNVERIFIED) else valid price for the product or its template with `min_qty ≤ qty`, ordered `min_qty DESC, price, id`; labelled estimate | Odoo's `_select_seller` order is not in the facts pack |
| B3-Q7 | Human close | `close_no_po` on a WF-06 execution → proposal `superseded`; `link_existing` is WF-01 only | frees the orderpoint for the next scan |
| B3-Q8 | Approvals UI | the shared approvals screen (Office + Flow) lists every workflow key and shows a replenishment card for `wf06_replenish` | plan §7.4 |
| B3-A | Write and verify | body `{"ids":[<orderpoint id>]}` (L12 observed); an error reply with an `odoo.exceptions.*` name = rejected (JSON-2 [DOC] transaction discarded); any other failure = ambiguous; verify = a new or grown `draft` RFQ line for the product in a read after the call vs the read before it (SQL), `before_run` kept in the `write_intent` event | `action_replenish` takes no external id; the orderpoint may vanish after the call (L12 observation 4) |
| B3-B | Labels and acknowledgement | `rationale.labels` (`product`, `location`, `supplier`, `uom`), `rationale.netsuite_on_order`, `rationale.acknowledged` (`reason`, `by`, `at`); DTO adds `acknowledged_reason` | no columns for display names; the acknowledge body's reason needs a home |
| B3-C | Approval request snapshot | `{"v":1,"proposal":{id, orderpoint_ref, product, location, supplier, uom, qty, unit_price, currency_ref, est_cost, rationale}}` with decimal strings | K25: the approvals card never parses a float |
| B3-D | Approval policies | `approvals/dto.rs WORKFLOW_KEYS` unchanged (no `wf06_replenish` policy) | D-64: no threshold policy |

---

## 12. Zoho Inventory frozen names (ZW0, 2026-11-30)

Plan: [PLAN-ZOHO.md](PLAN-ZOHO.md) (approved, D-Z1..D-Z10 defaults). Facts: [facts/zoho-inventory.md](facts/zoho-inventory.md). Each wave adds only its own rows.

### 12.1 Provider, config, secret (ZW1)

| Item | Frozen value |
|---|---|
| Provider key | `zoho_inventory` (`integration_connections.provider`, `connections::dto::PROVIDERS`) |
| Config keys (unknown → 422) | `data_centre` ∈ `com`, `eu`, `in`, `com.au`, `ca`; `organization_id` = 1..30 digits (text); `client_id` = text 1..200; `daily_call_budget` = integer 1..100000, default `500` (stored normalized) |
| Secret name | `oauth_refresh` (`integration_secrets.name`); value = JSON text `{"client_secret": "<text>", "refresh_token": "<text>"}`, both non-empty; anything else → 422 `secrets.oauth_refresh` "The secret must be JSON with client_secret and refresh_token." |
| Host-bound key | `data_centre` (a changed data centre needs the secret again, like `base_url` / `rest_domain`) |
| Hosts (fixed, never user input) | API `https://www.zohoapis.<dc>`; accounts `https://accounts.zoho.<dc>`, Canada `https://accounts.zohocloud.ca`; paths `/inventory/v1/<module>`, `/oauth/v2/token` |

### 12.2 Migrations

| Wave | File | Change |
|---|---|---|
| ZW1 | `20261130140000_zoho_provider.{up,down}.sql` | `integration_connections_provider_check` += `'zoho_inventory'`; `integration_secrets_name_check` += `'oauth_refresh'`. Down restores both CHECKs (fails while Zoho rows exist) |
| ZW3 | `<ts>_zoho_wf02` | `ext_records.doc_ext_id`; nullable `integration_pairs.target_connection_id` for `wf02_match`, `wf05_report` (PLAN-ZOHO §7) |
| ZW4 | `<ts>_zoho_wf05` | template `shipped_not_invoiced`; kind `sales_order_line` (PLAN-ZOHO §7) |

### 12.3 Capability keys (`capability.rs`)

| const | key | provider lists | wave |
|---|---|---|---|
| `AUTH_TOKEN` (exists) | `auth.token` | NetSuite, Zoho | ZW1 |
| `ORGANIZATION_READ` (new) | `organization.read` | Zoho | ZW1 |
| `PURCHASE_MATCH_READ` (exists) | `purchase_match.read` | Odoo, Zoho | ZW1 |
| `SALES_ORDER_LIST` (new) | `sales_order.list` | Zoho | ZW4 |
| `STOCK_ON_HAND_READ` (exists, §11.4) | `stock_on_hand.read` | + Zoho | ZW5 |

`ZOHO_CAPABILITIES` (ZW1) = `[AUTH_TOKEN, ORGANIZATION_READ, PURCHASE_MATCH_READ]`; ZW5 appends `STOCK_ON_HAND_READ` (probe: `GET /items?per_page=1`). `keys_of("zoho_inventory")` returns it explicitly. Probe calls: refresh grant; `GET /organizations` (row with our `organization_id`, `currency_code` and `price_precision` present; `plan_name` copied into the passing check's `detail` as `Zoho plan: <plan_name>` when present); `GET /purchaseorders`, `GET /bills`, `GET /purchasereceives` with `per_page=1`. A probe never writes.

### 12.4 Rust module paths (ZW1)

`integrations/providers/zoho/{mod.rs, dc.rs, auth.rs, errors.rs, num.rs, probe.rs, budget.rs, fake.rs (cfg(test))}`. `providers::zoho::Client` is not a `SourceClient` / `SinkClient` variant (Zoho has no WF-01 role); `probe::run` builds it directly. Exact decimals in workflow reads reuse `workflows::wf05_report::read::dec` (`""` → `None`).

### 12.5 Errors

No new `AppError::Reason` codes in ZW1. Provider errors use the existing `ErrorClass` (PLAN-ZOHO §3); `ProviderError.code` = Zoho's numeric `code` as text. Detail strings:

| Reply | Class | Detail |
|---|---|---|
| not sent / connection lost (read) | `transient` | `Zoho could not be reached. It will be tried again.` |
| host refused by the address guard | `validation` | `Zoho host refused: <reason>` |
| 429 code 44 | `transient` | `Zoho's per-minute limit was reached. It will be tried again.` |
| 429 code 45 | `transient` | `Zoho's daily API limit for this organization is used up. Verzo tries again tomorrow.` |
| 429 other | `transient` | `Zoho is busy. It will be tried again.` |
| 401 after one refresh + retry | `auth` | `Zoho refused the access token. Create a new Self Client code and save a new refresh token.` |
| token endpoint refuses | `auth` | `Zoho refused the refresh token (<error or status>).` |
| token `api_domain` ≠ table host | `auth` | `This Zoho account is in a different data centre.` |
| 403 | `permission` | `The Zoho token lacks a scope for this read.` |
| 404 | `not_found` | `Zoho has no such record.` |
| 400 | `validation` | Zoho `message` (≤ 200 chars) |
| 405 | `unknown` | `Zoho refused the request method.` |
| 5xx | `transient` | `Zoho had a server error. It will be tried again.` |
| 2xx with `code != 0`, other status | `unknown` | Zoho `message` (≤ 200 chars) |
| 2xx not the documented shape | `unknown` | `Zoho sent a reply that could not be read (<what>).` |

### 12.6 Jobs

None in ZW1. ZW3/ZW4 reuse `wf02_match_scan`, `wf02_match_po`, `wf05_report_run`.

### 12.7 Live env names (`~/.verzo/live.env`)

`LIVE_ZOHO_DATA_CENTRE`, `LIVE_ZOHO_ORGANIZATION_ID`, `LIVE_ZOHO_CLIENT_ID` (not secret); `LIVE_ZOHO_CLIENT_SECRET`, `LIVE_ZOHO_REFRESH_TOKEN` (secret, written by the user and by `~/.verzo/zoho-exchange.sh`).

## 13. ERPNext (Frappe) frozen names (EW0, 2026-11-30)

Plan: [PLAN-ERPNEXT.md](PLAN-ERPNEXT.md) (approved, D-E1..D-E10 defaults). Facts: [facts/erpnext.md](facts/erpnext.md), pinned ERPNext / Frappe v16.61.0. Each wave adds only its own rows.

### 13.1 Provider, config, secret (EW1)

| Item | Frozen value |
|---|---|
| Provider key | `erpnext` (`integration_connections.provider`, `connections::dto::PROVIDERS`) |
| Config keys (unknown → 422) | `base_url` = public `https://host[:port]`, no path, query or userinfo (same rule as Odoo); `api_key` = text 1..64, not secret; `company` = text 1..140 (ERPNext Company name); `page_size` = integer 1..500, default `100` (stored normalized) |
| Secret name | `api_secret` (`integration_secrets.name`); value = the API user's secret, non-empty text ≤ 4000 |
| Host-bound key | `base_url` (a changed URL needs the secret again) |
| Auth header | `Authorization: token <api_key>:<api_secret>`; every request also sends `Accept: application/json` |
| Paths | v1 only (D-E3): `/api/resource/<DocType>[/<name>]`, `/api/method/<dotted.path>`; DocType and name are percent-encoded path segments |

### 13.2 Migrations

| Wave | File | Change |
|---|---|---|
| EW1 | `20261202000000_erpnext_provider.{up,down}.sql` | `integration_connections_provider_check` → `('odoo','netsuite','zoho_inventory','office','erpnext')`; `integration_secrets_name_check` += `'api_secret'`. Down restores the Sayla Office lists (fails while ERPNext rows exist) |

### 13.3 Capability keys (`capability.rs`)

| const | key | provider lists | wave |
|---|---|---|---|
| `SITE_READ` (new) | `site.read` | ERPNext | EW1 |
| `PURCHASE_MATCH_READ` (exists) | `purchase_match.read` | + ERPNext | EW1 |
| `PURCHASE_REQUEST_LIST`, `PURCHASE_REQUEST_READ`, `SOURCE_CONTROLS_READ` (exist) | | + ERPNext | EW5 |
| `PURCHASE_ORDER_FIND`, `PURCHASE_ORDER_CREATE`, `PURCHASE_ORDER_READ` (exist) | | + ERPNext | EW6 |

`ERPNEXT_CAPABILITIES` (EW1) = `[SITE_READ, PURCHASE_MATCH_READ]`; `keys_of("erpnext")` returns it explicitly. Probe calls: `GET /api/method/frappe.auth.get_logged_user`; `GET /api/resource/Company/<company>` (`default_currency` present; the passing check's `detail` = `ERPNext company currency: <cur>`). System Settings is not read: a user with Purchase/Stock/Accounts/Sales roles gets 403 on it (E-L1, live 2026-11-30); `GET /api/resource/{Purchase Order, Purchase Receipt, Purchase Invoice}?fields=["name"]&limit_page_length=1&filters=[["company","=",<company>]]`. A probe never writes.

### 13.4 Rust module paths (EW1)

`integrations/providers/erpnext/{mod.rs, errors.rs, num.rs, probe.rs, fake.rs (cfg(test)), tests.rs (cfg(test))}`. EW1 has no Source/Sink variant; `probe::run` builds `erpnext::Client` directly (like Zoho). EW5 adds `source.rs` + `SourceClient::ErpNext`; EW6 adds `sink.rs` + `SinkClient::ErpNext`.

### 13.5 Errors

No new `AppError::Reason` codes. `ProviderError.code` = `exc_type` when present; `http_status` = status. Details:

| Reply | Class | Detail |
|---|---|---|
| not sent / connection lost (read) | `transient` | `ERPNext could not be reached. It will be tried again.` |
| host refused by the address guard | `validation` | `ERPNext host refused: <reason>` |
| 401, or 400 `InvalidAuthorization*` / `CSRFTokenError` | `auth` | `ERPNext refused the API key and secret. Generate new keys for the API user.` |
| 403 | `permission` | `The ERPNext API user lacks a role for this.` |
| 404 | `not_found` | `ERPNext has no such record.` |
| 409, or 417 `UniqueValidationError` (unique Custom Field clash, E-L6) | `conflict` | first server message (≤ 200 chars) or `ERPNext refused a duplicate.` |
| 417 `TimestampMismatchError` | `conflict` | `The ERPNext document changed meanwhile.` |
| 417 other | `validation` | first server message (≤ 200 chars, tags stripped) or `ERPNext refused the request.` |
| 429 | `transient` | `ERPNext asked Verzo to slow down. It will be tried again.` |
| 5xx (incl. 508) | `transient` | `ERPNext had a server error. It will be tried again.` |
| other status | `unknown` | first server message or `ERPNext refused the request.` |
| 2xx not the documented shape / not JSON | `unknown` | `ERPNext sent a reply that could not be read (<what>).` |

### 13.6 Jobs

None in EW1.

### 13.7 Live env names (`~/.verzo/live.env`)

`LIVE_ERPNEXT_URL`, `LIVE_ERPNEXT_API_KEY`, `LIVE_ERPNEXT_COMPANY` (not secret); `LIVE_ERPNEXT_API_SECRET` (secret). The sandbox host must be listed in `LIVE_OUTBOUND_TRUSTED`.

### 13.8 WF-01 names (EW5/EW6)

Customer-created Custom Field `verzo_correlation_id` (Data, Unique, Read Only, No Copy) on Purchase Order; value = the WF-01 correlation id `vz-<32hex>`. WF-01 source record = Purchase Order with `docstatus = 0`. Target create = `POST /api/resource/Purchase Order` then `POST /api/resource/Purchase Order/<name>` form `run_method=submit` (D-E7). With an active PO Workflow the target submit is skipped (D-E6).

EW5/EW6 as built (2026-11-30):
- Source controls (`source_controls.read`): met (`two_step` and `threshold_zero`) when the PO meta bundle `GET /api/method/frappe.desk.form.load.getdoctype?doctype=Purchase Order` holds an active Workflow whose transitions have no `condition`. Live E-L7: a user with `submit` permission can still submit directly under that workflow, so it is the analogue of Odoo two-step approval, not a hard lock.
- Full scan position: `SourceClient::next_after` (Odoo: last id; ERPNext: offset + page length, D-E5). Poll cursor id stays 0 (D-E4).
- `NewPoLine.date: Option<String>` (`YYYY-MM-DD`, from the snapshot line `date_planned`); ERPNext requires it ("Please enter the Required By.", observed live); NetSuite ignores it.
- Target: no WF-01 `handed_off` state is added. With an active PO Workflow the sink returns `Created` for the draft and ERPNext's workflow approves it; verify reads that draft. A refused submit returns `Conflict` ("ERPNext created draft <name> but did not submit it: …"); `find_by_external_id` reports a draft (no workflow) or cancelled PO as `conflict`, so reconcile never counts it as made.
- `target_ref` keeps the `netsuite:<conn>:purchaseOrder:<id>` form for ERPNext targets (screens show the last segment only).
- Probe: `purchase_request.list`, `purchase_request.read`, `source_controls.read` added to `ERPNEXT_CAPABILITIES` (EW5). The EW6 target keys are not probed (WF-02/05 precedent: a missing Custom Field would degrade read-only connections); create refuses with `Add the unique Custom Field verzo_correlation_id to Purchase Order first.` before any POST.
### 12.8 ZW3: WF-02 single-ERP Zoho triad (approved D-Z1, D-Z3; mechanism changes noted)

| Item | Frozen value |
|---|---|
| Single-system pair | A pair whose source is a `zoho_inventory` connection has **target = source** (same connection id). `POST …/integrations/pairs` takes no `target_connection_id` for it (or the same id); another id → 422 `target_connection_id` "A Zoho Inventory workflow has no target connection." Allowed `workflow_key`: `wf02_match` (ZW3), `wf05_report` (ZW4), `wf06_replenish` (ZW6), `wf07_custom` (ZW8), `wf08_dispatch` (ZW9); others → 422 `workflow_key` "Zoho Inventory supports PO matching, reports, replenishment, order workflows and dispatch only." |
| Why not a nullable target (D-Z1 mechanism change) | `integration_pairs.target_connection_id` is read as non-null by WF-01 (`execute`, `evaluate`, `verify`, `link`), WF-03 (`expectations`, `sweep`) and WF-05 (`repo`) through sqlx macros; NULL would change those types and WF-01 code. Same outcome (one connection, no second system) with only a CHECK widening |
| Migration `20261130170000_zoho_wf02` | `integration_pairs_distinct` becomes `CHECK (source_connection_id <> target_connection_id OR workflow_key IN ('wf02_match', 'wf05_report'))`. Down restores the old CHECK (fails while single-system pairs exist) |
| `triad_owner` | `zoho_inventory` (set by the API for a Zoho source; refused on an Odoo source; `odoo`/`netsuite` refused on a Zoho source) |
| `po_ref` / line ref | `zoho_inventory:<connection>:purchaseorder:<purchaseorder_id>` / `zoho_inventory:<connection>:purchaseorder.line:<line_item_id>` |
| Records (X1) | `purchase_order` (`state` = Zoho `status`, `currency_ref` = `currency_code`, `source_modified_at` = `last_modified_time`); `purchase_order_line` (`qty` = `quantity`, `amount` = `item_total`, `item_ref` = `item_id`, `uom_ref` = `unit`; raw keeps `quantity_received`); `receipt` per `purchasereceives[]` entry; `bill` per GET bill (`state` = `status`); `bill_line` (`parent_ext_id` = `purchaseorder_item_id`, `qty`, `amount` = `item_total`, **`state` = the bill's `status`, `currency_ref` = the bill's `currency_code`**) |
| No `ext_records.doc_ext_id` (D-Z3 mechanism change) | Bill lines carry their bill's status and currency (copied as read), so the matcher needs no bill join and `snapshot::NewRecord` keeps its fields (siblings construct it) |
| Matcher (D-Z3) | one `CASE` on the connection's provider in `fill_lines`: Zoho `received` = line `quantity_received`; Zoho `billed` = SQL sum of bill-line `qty` whose state is not `void` (case-insensitive; drafts count, D-Z7); draft flag, currency mismatch and amounts from the same bill lines. Odoo inputs and outputs are unchanged (golden test `wf02_odoo_results_unchanged_golden`) |
| Scan | `wf02_match_scan` fans out to `odoo` and `zoho_inventory` pairs. Zoho: budget check (`run_cap` 100), `GET /purchaseorders` pages, then enqueue each PO whose row `last_modified_time` is after the cursor, plus each PO whose status is not `closed`, `cancelled`, `billed` or `draft` and that has no match run in the last 24 h (D-Z5). The scan's own calls are a read run (`purpose = wf02_match`, rows 0) so the budget counts them |
| PO read | budget check (`run_cap` 20), then `GET /purchaseorders/{id}` and `GET /bills/{id}` per entry of its `bills[]`; over budget → the run is not started and fails as `transient` |
| Decide freshness | Zoho: `GET /purchaseorders/{id}` `last_modified_time` (fake mode: snapshot check decides, as for Odoo) |

### 12.9 ZW4: WF-05 `shipped_not_invoiced` (single-system Zoho report)

| Item | Frozen value |
|---|---|
| Template key | `shipped_not_invoiced`, title "Zoho sales order lines shipped but not invoiced"; params `date_from`, `date_to` only |
| Pair | single-system Zoho pair (§12.8, `workflow_key` `wf05_report`, target = source). Template ↔ pair: `shipped_not_invoiced` needs a `zoho_inventory` source, the two Odoo templates an Odoo source; else 422 `template_key` "This report does not fit the systems of the selected pair." on runs and definitions |
| Migration `20261130180000_zoho_wf05` | `report_definitions` / `report_runs` `template_key` CHECK += `shipped_not_invoiced`; `ext_records.kind` CHECK += `sales_order_line`. Down restores both (fails while such rows exist) |
| Read | budget check (`run_cap` 100); `GET /salesorders` pages; orders whose list `date` is in `date_from..=date_to` (SO `date` is a plain date, no time-zone shift) and whose `status` is not `void`/`draft` (any casing); `GET /salesorders/{id}` each, until the cap (`partial`, `page_limit`); a 404 between list and read is skipped. GET only |
| Records (X1) | `sales_order` (`currency_ref` = `currency_code`, `doc_date` = `date`, `state` = `status`); `sales_order_line` (`parent_ext_id` = salesorder id, `item_ref` = `item_id`, `uom_ref` = `unit`, `qty` = `quantity`, `currency_ref`, `doc_date`, `state` = the order's status; raw keeps `rate`, `quantity_shipped`, `quantity_invoiced`) |
| Rows | one `unmatched` row per line with `quantity_shipped > quantity_invoiced` (both numbers; a line with a non-number is left out); `amount` = `(shipped − invoiced) × rate` in SQL, `round(…, price_precision)` of the order (half away from zero), unrounded when the order has none; `currency_ref` = order currency; totals per currency at read time, no FX. Amount is before discounts and tax |
| Read-run slot | the one read sits in `report_runs.odoo_read_run_id` (source slot); `netsuite_read_run_id` stays NULL |
| Row label | `<salesorder_number> · <line name>` |
| Saved alert | amount lines say "Zoho open quantity × rate, before discounts and tax" |
| Fake mode | the job fails the run with `data` ("Reports need a live Zoho Inventory connection.") |
### 11.21 Resolved by B4 (2026-11-30, parent approved)

Numbered 11.21 to leave 11.19 / 11.20 to B2.2 and B3.

| # | item | choice | reason |
|---|---|---|---|
| B4-Q1 | Odoo trigger (changes §11.4) | `sales_order.list_changed` lists Odoo too: `sale.order` `state = 'sale'`, `write_date` cursor `wf07:<definition>` from publish time; `trigger_ref` `odoo:<connection_id>:sale.order:<id>`. Trigger params `{"pair_id","system":"odoo"\|"netsuite"}`; `wait_fulfillment.system` must equal the trigger's; `invoice_after_fulfillment` needs a NetSuite trigger | user priority 2026-11-30 (Odoo first); R2-O6, R3-F2, O1 |
| B4-Q2 | Approval requester | the version's `published_by`; `required_permission` = step `params.permission` (default `integration.approve`), no policy; `blocked` `no_eligible_approver` until someone else may decide | four eyes on the running process; R-27 has no requester |
| B4-Q3 | Run events (changes §2.2 `workflow_events`) | `run_id uuid NULL` + composite FK → `workflow_runs`; CHECK `execution_id OR approval_request_id OR run_id` | `run_step` / `run_cancelled` often have no execution or request |
| B4-Q4 | Conditions | per-step `condition` false → step `skipped`; a `condition` step (no library) false → rest `skipped`, run `succeeded`. `left` = `<earlier step>.output.<declared output>`; outputs: trigger `amount`, `wait_fulfillment` `done_deliveries`, `check_stock` `short_qty` | spec has both the kind and the field |
| B4-Q5 | Test run | reads at most the newest confirmed order and its deliveries; `writes` 0; response `{"steps":[{"step","kind","owner_system","outcome","data"}],"writes":0}` | plan: "dry run against fakes/recorded snapshots, no writes" |
| B4-Q6 | Existing invoice before the transform | NetSuite SO line `quantityBilled > 0` → no POST (UNVERIFIED, L14) | `q=createdFrom` needs L10 |
| B4-Q7b | `check_stock` wired (C4, after WF-04) | params `{"stock_pair_id"}` = a `wf04_stock` pair (validator: `missing_field`; NetSuite trigger → `capability_unavailable`); reads `sale.order.line` `product_id, product_uom_qty, product_uom_id` (UNVERIFIED field read, L11) + WF-04's `odoo_stock`; output `short_qty` (SQL) | WF-04 scopes are the only location mapping |
| B4-Q7c | `request_purchasing` wired (C4b, after WF-06) | params `{"replenish_pair_id"}` = a `wf06_replenish` pair (validator `missing_field`); queues `wf06_scan:<pair>`; WF-06 writes after its own proposal approval; the WF-07 approval execution → `cancelled` `sent_to_replenishment`, attached to the step | parent decision 2026-12-01 |
| B4-Q7 | `check_stock`, `request_purchasing` | in the library and validator now; at run time they hand off ("not connected yet") until wired after WF-04 / WF-06 merge | parallel build |
| B4-A | One run per order | `correlation_id = 'vz-' || md5(definition_id || ':' || trigger_ref)`; `UNIQUE (workspace_id, correlation_id)` | no extra column |
| B4-B | Run responses | `WorkflowRun` adds `definition_title`; steps add `output`, `updated_at`; `WorkflowDefinition.versions[]` adds `spec`, `created_at` | Office step list and timeline |
| B4-C | Read failures | 403/404/auth on a read step, or the capability failed on the last probe → step `handed_off`, run `waiting_handoff` (D-73 for read steps); 429/timeout → next tick | plan test `wf07_unavailable_capability_becomes_handoff` |

---

## 14. WF-08 order dispatch frozen names (2026-12-01, draft for the parent)

Plan: [PLAN-WF08-DISPATCH.md](PLAN-WF08-DISPATCH.md) (approved, Q1–Q8 defaults). Facts: `facts/odoo-19-ops.md` R4-D1..D7, `facts/netsuite-rest-ops.md` R4-N1.

### 14.1 Migration `20261201230000_wf08_dispatch.{up,down}.sql`

- Lists widened by OR-ing onto whatever is there (merge order free); each widened constraint keeps its previous definition in its comment and the down migration restores exactly that: `workflow_key` += `wf08_dispatch` on `integration_pairs`, `approval_policies`, `approval_requests`, `workflow_executions`, `exchange_expectations`; `ext_read_runs.purpose` += `wf08_dispatch`; `ext_records.kind` += `delivery_move`, `product_stock`.
- Single-ERP pair: `target_connection_id = source_connection_id` (§12.8). `integration_pairs_distinct` widened the same way: `… OR workflow_key = 'wf08_dispatch'`; `integration_pairs_key` keeps one dispatch pair per source.
- Tables `dispatch_plans`, `dispatch_plan_lines` (never updated), `dispatch_write_steps` (set once, `UNIQUE (execution_id, attempt_no, step)`); SQL function `wf08_plan_lines(ws, run)` (quantities, shared free stock).
- Shared code unchanged (target stays non-null). The sweep marks a wf08 expectation late without a provider call.

### 14.2 States

`dispatch_plans.status`: `proposed → pending_approval → executing → done | failed`; `pending_approval → rejected`; `proposed → waiting` (option `wait`, no approval); `proposed|executing → superseded`. `blocked_reasons`: `order_not_confirmed`, `no_open_delivery`, `several_deliveries`, `multi_step_route`, `picked_lines`. `options` ⊆ `ship_all`, `split`, `wait`.

Approval request: `subject_ref = 'wf08:<plan_id>'`, revision 1, `amount_minor 0`, `currency_ref 'XXX'`, `currency_decimals 0`, `required_permission 'integration.approve'`, snapshot `{"v":1,"dispatch":{…plan, lines}}`, fingerprint sha256 in SQL. Resubmit refused (`approval_not_resubmittable`); a new check makes a new plan.

Execution: `target_ref = odoo:<conn>:stock.picking:<id>`; new reason codes `reservation_differs`; reused `validation_rejected`, `permission_denied`, `connection_unauthorized`, `connection_inactive`, `pair_paused`, cancelled `source_changed`. Expectation `target_kind = 'stock.picking'`, id = picking id; the WF-03 sweep marks a wf08 row late with no provider call.

### 14.3 Jobs

`WF08_EXECUTE` `wf08_execute` (dedupe execution id, max 5), `WF08_RECONCILE` `wf08_reconcile` (dedupe `wf08_reconcile:<exec>`, max 10). No schedule. Dispatch arm `"wf08_dispatch"`.

### 14.4 Routes (`integration.view` on all four)

| method + path | body | success | errors | operation_id |
|---|---|---|---|---|
| POST `/workspace/{workspace}/workflows/dispatch/checks` | `{"pair_id","order"}` + `Idempotency-Key` | 201 `{"data":DispatchPlan}` | 404 pair, 409 `dispatch_in_progress`, 422 `order_not_found` / `order_too_large` / `erp_unreachable` | `workflows_dispatch_check` |
| GET `/workspace/{workspace}/workflows/dispatch?pair=&status=&page=&page_size=` | — | list (no lines) | 422 status | `workflows_dispatch_list` |
| GET `/workspace/{workspace}/workflows/dispatch/{plan}` | — | `{"data":DispatchPlan}` with lines, execution, steps | 404 | `workflows_dispatch_get` |
| POST `/workspace/{workspace}/workflows/dispatch/{plan}/submit` | `{"option"}` + `Idempotency-Key` | `{"data":DispatchPlan}` | 409 `dispatch_plan_changed`, 422 `dispatch_option_unavailable` / `dispatch_blocked` / `no_eligible_approver` / `gate_not_passed` (NetSuite write option) | `workflows_dispatch_submit` |

Pairs: `POST …/integrations/pairs` accepts `workflow_key: "wf08_dispatch"` with `source_connection_id` only (Odoo or NetSuite); a target is refused (422), Office is refused as source.

NetSuite (D9, doc-copied fake only): `order_ref = netsuite:<conn>:salesOrder:<id>`, lines `…:line:<n>`; read = `salesOrder?q=tranId IS "<order>"` then `salesOrder/<id>?expandSubResources=true`; per open line (`isClosed` false, `quantity − quantityFulfilled > 0`) ship now = `quantityCommitted` (capped at open), rest backorder; blocked `no_open_delivery`, `picked_lines` (`quantityPicked > 0`). `wait` works; `ship_all` / `split` → 422 `gate_not_passed` until L18 (a fulfillment may also invoice, R2-N7); no NetSuite write code exists yet.

### 14.5 Error messages (UI maps codes to these sentences)

| status | code | message |
|---|---|---|
| 409 | `dispatch_in_progress` | `This order is already waiting for approval or being prepared.` |
| 409 | `dispatch_plan_changed` | `This plan changed. Check the order again.` |
| 422 | `pair_not_active` | `This dispatch connection is paused. Ask an admin to turn it on.` |
| 422 | `order_not_found` | `No sales order with that number in <ERP>.` (`Odoo` / `NetSuite`) |
| 422 | `order_too_large` | `This order has too many lines to prepare here. Use <ERP>.` |
| 422 | `erp_unreachable` | `<ERP> could not answer: <readable detail>` |
| 422 | `dispatch_option_unavailable` | `That option is not possible for this order now.` |
| 422 | `dispatch_blocked` | `This order cannot be prepared here. Open it in <ERP>.` |
| 422 | `gate_not_passed` | `Preparing NetSuite orders is not verified yet.` |
| 422 | `no_eligible_approver` | `Nobody else in this workspace can approve this. Give a second person approval rights first.` |

### 14.6 Sayla tools (`apps/office/lib/voice/operation-policy.json`)

`workflows_dispatch_check` (execute, read, no effects: it saves only a Sayla plan row, like WF-05 runs), `workflows_dispatch_get` (execute, read), `workflows_dispatch_submit` (execute, write, `confirmationFields: ["option"]`). `workflows_dispatch_list` internal. Approve/reject stay internal (approvals routes; the Office dispatch screen offers them to a person who can decide).

---

### 12.10 ZW5: WF-04 stock with a Zoho Inventory target (D-Z11)

| Item | Frozen value |
|---|---|
| Pair | two-system `wf04_stock` pair: source Odoo, target NetSuite **or** `zoho_inventory` (WF-01 may also take a Zoho target, §12.11; other two-system workflows keep a NetSuite target; 422 `target_connection_id` "The selected target connection id is invalid.") |
| Mapping / scope | product mapping `target_id` = Zoho `item_id` (digits; others read as item not found); `stock_location_scopes.netsuite_location_id` holds the Zoho `location_id` (column name kept) |
| Read | budget check (`run_cap` = calls needed, ≤ 100); `GET /itemdetails?item_ids=<id,…>` in batches of 25 (limit UNVERIFIED, Z-L17); ids not in the reply read as item not found. GET only |
| Records (X1) | `inventory_location` per returned item × scope location: `ext_id` `<item_id>:<location_id>`, `item_ref`, `location_ref`, `qty` = exact `location_stock_on_hand` (string or number); `""` or no row for the location → `qty` NULL, `state` `unknown` |
| Result | new `stock_check_lines.result` `qty_unknown` (after `discrepancy` + `item_not_found`, before `equal`): target quantity NULL, no case. `counts` gains `qty_unknown` |
| Migration `20261201235000_zoho_wf04` | `stock_check_lines.result` CHECK += `qty_unknown`. Down deletes those lines first |
| Case text | "The mapped Zoho item was not found." / "On hand: Odoo <q>, Zoho <q>." (NetSuite pairs unchanged) |
| Job | `wf04_stock_check` unchanged; concurrency key stays `netsuite:<target connection>` |
| Fake mode | the check fails with `validation` ("Stock checks need a live Zoho Inventory connection.") |
| Office | pair dialog offers Zoho targets for "Inventory check" (label "Compared connection (NetSuite or Zoho)"); the stock screen names Zoho (`stockChecks.zoho.*`) |

### 12.11 ZW7: Zoho Inventory as WF-01 target (`SinkClient::Zoho`)

| Item | Frozen value |
|---|---|
| Pair | `wf01_purchase` pair Odoo source → `zoho_inventory` target (two systems). `POST …/integrations/pairs` accepts a Zoho target for `wf01_purchase` and `wf04_stock` only |
| Mappings | as WF-01; `company` maps to the Zoho `organization_id` of the target connection (Zoho has no subsidiary); a NewPo whose company maps elsewhere is `Rejected` (`validation`) before any call. `currency` maps to the Zoho `currency_id` the PO reads back with (Zoho takes the vendor's currency; no currency argument on create) |
| Create | `POST /purchaseorders?ignore_auto_number_generation=true`, body `purchaseorder_number` = correlation id (`vz-<32hex>`), `vendor_id`, `location_id?`, `line_items[{item_id, quantity, purchase_rate, unit?}]` (exact number tokens). 201 `code: 0` + `purchase_order.purchaseorder_id` → `Created`; 4xx → `Rejected` (429 `transient`); 5xx, timeout after connect, 2xx without a readable id → `Ambiguous`; connect failure → `Rejected`. A 401 refreshes the token and resends once (Zoho refused before handling it) |
| Read-back | `GET /purchaseorders/{id}` → `TargetPo`: `external_id` = `purchaseorder_number`, `vendor_id`, `subsidiary_id` = the organization, `currency_id`, lines (`item_id`, `quantity`, `purchase_rate` else `rate`, `unit`), `untaxed` = `sub_total`, `tax` = `tax_total` |
| Find by external id | list scan `GET /purchaseorders` (≤ 100 pages) for `purchaseorder_number == eid`; miss after the whole list = None; a capped scan = `unknown` (absence not proven); >1 hit = `conflict` |
| Refs | `target_ref` = `zoho_inventory:<connection>:purchaseorder:<purchaseorder_id>`; link `target_type` stays `purchaseOrder` |
| Gates | Z-L14 (duplicate number, number filter), Z-L19 (required fields/tax defaults on a real org), Z-L20 (create reply 201 body, `purchase_rate` vs `rate` on read), write scope `purchaseorders.CREATE` |

### 12.12 ZW6: WF-06 replenishment with Zoho Inventory (D-Z12)

| Item | Frozen value |
|---|---|
| Pair | single-system `wf06_replenish` pair (target = source, §12.8); `integration_pairs_distinct` already allows it (`20261201220000_office_wf06`). No migration |
| Scan reads | `GET /items?filter_by=Status.Active` (≤ 5 pages) → `product_policy` (`uom_ref` = `unit`, `amount` = `purchase_rate`); per item `GET /items/{item_id}/locations/replenishments` → one `orderpoint` per `replenishment_configurations.locations[].replenishment_configuration` (`ext_id` = `replenishment_configuration_id`, `location_ref` = `location_id`, raw rule); `GET /itemdetails` (batches of 25) → `inventory_location` per rule's item × location (`qty` = exact `location_stock_on_hand`; `""` or no row = no number). Whole read ≤ 100 calls (`partial(page_limit)` beyond, then nothing is superseded); the daily call budget is checked first (spent → transient, as §12.10) |
| Need (SQL, `numeric`) | rules with `status = active`, `type = manual`, `order_type = purchase_order`, a known `on_hand ≤ reorder_level` and `max_stock_level > on_hand`: qty = `max_stock_level − on_hand`, rounded up to `order_multiple` (0/absent = none), raised to `min_order_quantity`, capped at `max_order_quantity` (0/absent = none). `unit_price` = item `purchase_rate`; `est_cost` = `round(unit_price × qty, 2)` (org `price_precision` not read: Z-L19) |
| Proposal refs | `orderpoint_ref` `zoho_inventory:<conn>:replenishment:<id>`, `product_ref` `…:item:<id>`, `location_ref` `…:location:<id>`, `supplier_ref` `…:vendor:<preferred_vendor_id>`, `uom_ref` `…:unit:<unit>`, `currency_ref` NULL (Zoho takes the vendor's). No vendor or no purchase rate → `blocked` `missing_supplier` |
| Execute | WF-06 contract (§11.10) with the ZW7 sink: fresh read of the item (`GET /items/{id}`, its rules, its stock) recomputed in the same SQL; a different qty, rate or vendor → `cancelled` `source_changed`. Then attempt row + expectation (`target_kind` `purchaseorder`, `target_external_id` = correlation id), one `POST /purchaseorders` (number = correlation id, `vendor_id`, `location_id`, one line `item_id`, `quantity`, `purchase_rate`), read back; equal → `succeeded`, `result_rfq_ref` `zoho_inventory:<conn>:purchaseorder:<id>`. Ambiguous/conflict → `awaiting_reconciliation`; 4xx → `failed` `validation_rejected` (Auth/Permission block) |
| Reconcile | reads only: find by number (§12.11 list scan); found and equal → `succeeded`; else another check, then a human. Never a second POST |
| Open PO guard | before proposing, each need whose newest `done` proposal sent a Zoho PO reads `GET /purchaseorders/{id}`; status (case-insensitive) not in `received`, `closed`, `cancelled`, `billed`, or a failed read → no proposal (and an open draft for that rule is superseded). The calls count toward the run. `ReplenishProposal.source_provider` = the pair source connection's provider |
| Gates | Z-L14, Z-L18 (rule fields and `type` meaning on a real org: `auto` rules are left to Zoho), Z-L19, Z-L20; POs not sent by Sayla are not subtracted from the need (Zoho stock has no on-order figure) |

### 12.13 ZW8: WF-07 read steps on Zoho Inventory (D-Z15, first sub-wave)

| Item | Frozen value |
|---|---|
| Pair | single-system `wf07_custom` pair (target = source, §12.8). Migration `20261202010000_zoho_wf07` re-states `integration_pairs_distinct` with `wf07_custom` added (`wf02_match`, `wf05_report`, `wf06_replenish`, `wf07_custom`, `wf08_dispatch`) |
| Library | no new keys: `sales_order_created` and `wait_fulfillment` take `params.system = "zoho_inventory"` (gates `Z-L7`, `Z-L13`; never passed, so the steps show "documented contract only"). `manual_handoff` and `approval` as before. Package, shipment and invoice writes are later sub-waves (not offered) |
| Trigger | per definition at most every 15 minutes (cursor stream `wf07-zoho-poll:<definition>`) and within the daily call budget: `GET /salesorders` ≤ 2 pages as a counted read run (no modified filter or sort documented, Z-L7). Rows with `status` (case-insensitive) not `draft`/`void`/`pending_approval` and `last_modified_time` after publishing and after the cursor (`wf07:<definition>`) start runs, oldest first. `trigger_ref` `zoho_inventory:<conn>:salesorder:<salesorder_id>`; output `order_id`, `name` = `salesorder_number`, `amount` = `total` (exact; tax included, the list has no untaxed figure), `currency` = `currency_code`. `last_modified_time` parses RFC 3339 or `±hhmm` offsets |
| Wait | `GET /salesorders/{id}` at most every 15 minutes per order (a `sales_order` snapshot record newer than that skips the read) and within the budget; done when every line has `quantity_shipped ≥ quantity` (SQL `numeric`); output `done_deliveries` = shipped lines. Skipped reads are transient (the run waits; its deadline still raises the late incident) |
| Gates | Z-L7 (list order, modified filter), Z-L13 (shipped vs delivered). Writes: Z-L21, Z-L22, Z-L23 |

### 12.14 ZW9: WF-08 dispatch on Zoho Inventory (D-Z17, D-Z18; read and options)

| Item | Frozen value |
|---|---|
| Pair | single-system `wf08_dispatch` pair on a `zoho_inventory` connection (target = source; `integration_pairs_distinct` already lists `wf08_dispatch`). `POST …/workflows/dispatch/check` picks `Erp::Zoho` for it; the fake provider refuses (`not live`) |
| Read | daily budget checked first (spent → 422 `erp_unreachable` "Zoho Inventory could not answer: …"). `GET /salesorders` ≤ 5 pages, exactly one row with `salesorder_number` = the typed number (none, several or beyond the pages → 422 `order_not_found` "No sales order with that number in Zoho Inventory.", Z-L24); `GET /salesorders/{id}` (> 200 lines → `order_too_large`); `GET /itemdetails` (batches of 25) for the lines' items → `product_stock` per item × line location (`location_id` of the line, else the order's) with `qty` = exact `location_available_stock` (`""` = unknown, Z-L25). Records: `sales_order` (`state` = lower-case `status`, `event_at` = `shipment_date` midnight UTC), `delivery_move` per line (`qty` = `quantity`, `location_ref`) |
| Plan (SQL) | `order_ref` `zoho_inventory:<conn>:salesorder:<id>`; per line open = `quantity − quantity_packed`; free now = the location's available stock handed to the order's open lines of that item and location in line order (unknown = 0); ship now = free now; backorder = open − ship now; reserved 0. Blocked: `order_not_confirmed` (`draft`, `pending_approval`, `void`), `no_open_delivery`, `multi_location` (open lines at more than one location; migration `20261202020000_zoho_wf08` adds it to the CHECK). Options as WF-08 (`ship_all` / `split, wait` / `wait`) |
| Write | none yet: `ship_all` / `split` → 422 `gate_not_passed` "Preparing Zoho Inventory orders is not verified yet." until Z-L27 proves one picklist create (`POST /picklists`, number = correlation, re-find by `picklist_number`). `wait` works |
| Screen | `order_not_confirmed` reads "The order is not confirmed in {erp}."; `multi_location` has its own text; the ERP name comes from the `order_ref` prefix |
| Gates | Z-L12, Z-L17, Z-L24, Z-L25, Z-L27 |

## 15. Sayla Office native provider frozen names (N-CW0, 2026-11-30)

Plan: [PLAN-OFFICE-NATIVE.md](PLAN-OFFICE-NATIVE.md) (approved 2026-11-30, D-N1..D-N8 defaults). The deck's "CONTROL" is this repo's Office module. The legacy PHP CONTROL 360 names drafted here earlier were never built (WIP `347bac7a8`, reverted in `0025f7492`). Each wave adds only its own rows.

### 15.1 Provider (N1)

| Item | Frozen value |
|---|---|
| Provider key | `office` (`integration_connections.provider`, `connections::dto::PROVIDERS`) |
| Config | `{}`; any key → 422 `config.<key>` "The config.<key> field is not allowed." |
| Secret | none: `secret_name("office") = ""`; any secret → 422 `secrets.<name>` "The selected secret is invalid." |
| Host-bound key | none |
| One per workspace | partial unique index `integration_connections_office_one (workspace_id) WHERE provider = 'office'`; a second create → 422 `provider` "This workspace already has its Sayla Office connection." |
| Transport | in-process: no HTTP, same Postgres, calls `modules::<m>::port` only |

### 15.2 Migrations

| Wave | File | Change |
|---|---|---|
| N1 | `20261201200000_office_provider.{up,down}.sql` | `integration_connections_provider_check` += `'office'`; index `integration_connections_office_one`. Down drops the index and restores the CHECK (fails while Office rows exist) |
| N2 | `20261201210000_purchase_external_ref.{up,down}.sql` | `purchase_orders.external_ref text NULL CHECK (char_length BETWEEN 1 AND 100)`; unique index `purchase_orders_external_ref (workspace_id, external_ref) WHERE external_ref IS NOT NULL`; `integration_poll_cursors.cursor_id` bigint → text (`USING cursor_id::text`, default `'0'`; D-N7). Down fails while a cursor holds a uuid |
| N5 | `20261201220000_office_wf06.{up,down}.sql` | `integration_pairs_distinct` single-system list (ZW3) += `'wf06_replenish'`. Down fails while such pairs exist |

### 15.3 Capability keys

`OFFICE_CAPABILITIES` (N1) = `[PURCHASE_REQUEST_LIST, PURCHASE_ORDER_FIND, PURCHASE_ORDER_CREATE]`; `keys_of("office")` returns it explicitly. Probe: each key runs its port read with `LIMIT 0` in the workspace (proves tables and port reachable); always passes unless the database errors. Later waves append `purchase_match.read`, `stock_on_hand.read`, `sales_order.list`, `dispatch.read`, `dispatch.prepare`.

### 15.4 Ports (Rust)

- Path `modules/<m>/port.rs`; plain types only (`ws: Uuid`, `&mut PgConnection`, `Actor`), no axum, no `Command`, no `WorkspaceAccess`.
- `pub struct Actor { pub user_id: Uuid, pub execution_id: Option<Uuid> }` in `modules/permissions/port.rs`, with `pub async fn require(conn, ws, actor, permission) -> Result<(), PortError>`: inside the caller's transaction, the user must be an active member of `ws` whose grants allow `permission` (`Granted::allows`). Refusal → `PortError::Forbidden`.
- `PortError { NotFound, Forbidden, Invalid(BTreeMap<field, Vec<message>>), Conflict(String), Db }`.
- Rule (test `ports_only_workflows_never_touch_repo_or_service`): code under `src/workflows/**` and `src/integrations/providers/office/**` never names `modules::<m>::repo` or `modules::<m>::service`.
- N1/N2 `purchasing::port`: `find_by_external_ref(conn, ws, ext) -> Option<PoView>`; `get(conn, ws, id) -> Option<PoView>`; `create_draft_in(conn, ws, &Actor, NewDraft) -> Result<Uuid, PortError>` (requires `purchaseorder.create`; validates like `POST /purchase-orders`; `external_ref` unique → `Conflict`); `list_drafts_changed(conn, ws, after: &Cursor, limit)`; `read_requests(conn, ws, ids)`.

### 15.5 WF-01 with Office (N2)

| Item | Frozen value |
|---|---|
| Sink | `SinkClient::Office(office::wf01::Sink)`; actor = the approval's `decided_by` (`SinkClient::acting_as`) with `purchaseorder.create`, re-checked inside the create transaction. No actor → `Rejected` (`permission`, not `auth`: `auth` would mark the Office connection unauthorized) "The approver can't create purchase orders in Sayla Office." |
| Create | one transaction: actor check + PO draft with `external_ref = correlation_id` + lines; returns `Created { id: <po uuid>, location: None }`; unique hit → `Conflict`. Never `Ambiguous` unless the commit itself fails |
| Mapped ids | vendor → `supplier_id` (relation uuid), currency → `currency_id`, product → `product_id`, uom → `purchase_unit_id`, or `base` for the product's base unit (no purchase unit), location → `default_warehouse_id`. Company must map to the workspace id, else `Rejected` (`validation`) "The company must map to this Sayla Office workspace."; read-back reports the workspace id as subsidiary |
| Read-back | `untaxed` = sum of line extensions / 10^decimals in SQL; `tax` = `None` (Office POs carry no tax), so V3 reports `succeeded_with_variance` when the source had tax |
| Pairs | `wf01_purchase` source ∈ {`odoo`, `office`}, target ∈ {`netsuite`, `office`}; source ≠ target for now (422 `target_connection_id` "The target connection must differ from the source."); other workflow keys stay Odoo → NetSuite. The Office-only pair (D-N3) is **target = source** (the Office connection on both sides, as Zoho ZW3 relaxes `integration_pairs_distinct`, §12.8), never a NULL target; it opens with its `confirm_in` step after ZW3 merges, since a plain WF-01 run on it would copy the draft into a second draft |
| Source | `SourceClient::Office(office::Source)`; a request = a **draft** PO; `company_id` = the workspace id; `SourceState::Draft` (confirmed/cancelled map to `Confirmed`/`Cancelled`); line uom = purchase unit uuid or `base`; `amount_tax` = 0; amounts from SQL; changed = `(updated_at, id::text)`, full scan = `id::text` order (uuidv7 text sorts by creation); `read_controls` returns `two_step = true, threshold_zero = true` (Office has no separate approval settings) |
| Cursor (D-N7) | `Cursor { ts, id: String }` (was `i64`); `list_eligible_ids(company_id, after_id: &str, limit)` (was `i64`). Odoo/fake keep numeric ids as decimal text (empty = from the start); `Cursor::key()` orders by (ts, id length, id text), so decimal ids order numerically and uuids by text; `integration_poll_cursors.cursor_id` becomes text in the N2 migration |

### 15.6 Errors

No new `AppError::Reason` codes. Port refusals map to `ProviderError`: `NotFound` → `not_found`, `Forbidden` → `permission`, `Invalid` → `validation` (first field + message), `Conflict` → `conflict`, `Db` → `transient`.

### 15.7 UI

Settings → Integrations: "Sayla Office (this workspace)" card; one button "Use Sayla Office in workflows" creates the connection (`provider = 'office'`, label "Sayla Office"). User-facing text says "Sayla".

### 15.8 WF-04 stock with Office (N3)

| Item | Frozen value |
|---|---|
| Pairs | `wf04_stock` source ∈ {`odoo`, `office`}, target ∈ {`netsuite`, `office`}; source ≠ target |
| Port | `stock::port::{products, warehouses, on_hand}`; on hand = `sum(stock_lvl)` over the warehouse, bin and lot rows of (product, warehouse), `deleted_at IS NULL`, in SQL |
| Office as source | Writes Odoo's record kinds: `product_policy` per live mapped product (`uom_ref = 'base'`, so the pair maps uom `base`), `stock_location` per live scope warehouse (`state = 'internal'`), `stock_quant` per (product, warehouse) with a stock row (`ext_id = '<product>:<warehouse>'`). No move explanations (Odoo only) |
| Office as target | `inventory_location` per live mapped product × live scope warehouse, `qty` 0 without a stock row; a product unknown to Office stores nothing (`item_not_found`) |
| Scopes | `odoo_location_ids` takes Odoo digits or Office warehouse uuids; `netsuite_location_id` takes a NetSuite id or an Office warehouse uuid. 422 text: "Give 1 to {n} location ids (Odoo numbers or Sayla Office warehouse ids)." |
| Columns | `stock_check_lines.odoo_qty` / `netsuite_qty` keep their names: source side / target side |

### 15.9 WF-06 replenishment with Office (N5)

| Item | Frozen value |
|---|---|
| Pairs | `wf06_replenish` with an `office` source has target = source (Office alone); 422 on `target_connection_id` for any other target: "A Sayla Office-only pair has no other target connection." |
| Port | `stock::port::replenish_needs(conn, ws, only)`: per product × warehouse, `available = Σ(stock_lvl − reserved)`, `minimum`/`maximum` = Σ row levels; a need when `available < minimum` and `qty = maximum − available − on_order > 0`; `on_order` = Σ(base − received − closed) over draft and confirmed PO lines (line warehouse, else the order's default). Supplier, base-unit price `round(unit_price / ratio, 8)` and currency from the product's last confirmed order (D-N5); `est_cost = round(qty × price, currency decimals)`. All in SQL |
| Proposals | `orderpoint_ref = office:<conn>:stock:<product>:<warehouse>`; `product_ref`, `location_ref`, `supplier_ref` = `office:<conn>:{product,warehouse,relation}:<id>`; `uom_ref = office:<conn>:uom:base`; `currency_ref` = currency code. No supplier → `blocked` (`missing_supplier`). A need gone on the next scan → `superseded` |
| Execute | One transaction: pre-check (same qty, supplier and price, else `cancelled` `source_changed`), `purchasing::port::create_draft_in` as the approver (`purchaseorder.create` re-checked; missing → `blocked` `approver_revoked`), `external_ref` = proposal id, execution `succeeded` with `target_ref = office:<conn>:purchase_order:<id>`, proposal `done`. No attempt, expectation or reconcile; a refused draft → `failed` (`validation_rejected`) |

### 15.10 WF-05 `shipped_not_invoiced` with Office (reports wave)

| Item | Frozen value |
|---|---|
| Pairs | `wf05_report` with an `office` source has target = source (Office alone, same rule and 422 as §15.9). No migration: `wf05_report` is already in the ZW3 distinct list |
| Template fit | `shipped_not_invoiced` fits a `zoho_inventory` or `office` source; the other templates fit neither (422 `template_key`) |
| Port | `shipments::port::unbilled(conn, ws, (from, to))`: shipment recognitions (`sales_recognitions.source_kind = 'shipment'`) with `accounting_date` in `from..=to` and no `invoice_recognition_links` row (a draft invoice already holds it); `net` (after discount, before tax) in major units `round(net / 10^decimals, decimals)` in SQL; label = order number (the row shows the accounting date) |
| Snapshot | `ext_records.kind = 'delivery'` (same kind as Zoho shipments), `ext_id` = shipment id, `amount` = net, `currency_ref` = currency code, `doc_date` = accounting date |
| Rows | One `unmatched` row per record, amount copied in SQL; totals per currency as for every run. "By shipment", not by line (Office has no per-line invoiced quantity). Exceptions email basis: "Sayla Office net per shipment, before tax" |

---

## 16. Wave 2 frozen names (V0a, 2026-12-01)

Status: **frozen** for build children V1a..V5 (WF-09..WF-22). Source: [WAVE2-PLAN.md](WAVE2-PLAN.md) rev 0, approved by the user 2026-12-01 on all defaults D-W01..D-W20. The §1 conventions K1..K25, the change rule at the top of this file, and the §11 header rules (money, tables, paths, permissions) apply unchanged and are not repeated. Where the plan is silent or conflicts with §1..§15, the choice is listed in §16.16 ("Parent defaults taken").

- **Version:** `contracts v1.3 (2026-12-01)`: v1.2 plus §12..§16.
- **Scope rule:** one Sayla workspace = one group (plan §2, §7). Every wave-2 table has `workspace_id` + composite FKs; nothing crosses workspaces; no supply link is involved. Every route gets a cross-workspace 404 test (K11).
- **Money rule:** as §11. Provider amounts are `numeric` (exact, parsed as decimal text); stored limits and approval amounts are `bigint` `_minor`. Every sum, difference, tolerance, ageing bucket, exposure, rate normalisation and rounding is SQL. No FX conversion anywhere (D-W04, D-W09, D-W19 defaults).
- **Read-only rule:** WF-09, 10, 11, 12, 14, 17, 18, 19, 20, 21 never write to an ERP. WF-13, 15, 16, 22 write only after an approval, only drafts or documents a person can still change in the ERP (D-W12), at most once per target (W1).
- **Wording rule:** until a workflow's W2-L gate passes, screens and voice say "checked against documented API", never "integrated with" (plan §2.2).

### 16.1 Workflow keys and where each is added

| key | WF | child | `ext_read_runs.purpose` | `group_runs.workflow_key` | `review_cases.workflow_key` | the four + `exchange_expectations` (X6) | `integration_pairs` |
|---|---|---|---|---|---|---|---|
| `wf09_ic_recon` | WF-09 | V1a | yes | yes | yes | no | no |
| `wf11_customer_view` | WF-11 | V1b | yes | yes | no | no | no |
| `wf10_in_transit` | WF-10 | V2a | yes | yes | yes | no | no |
| `wf12_close_pack` | WF-12 | V2b | yes | yes | no | no | no |
| `wf14_vendor_dedupe` | WF-14 | V2c | yes | yes | yes | no | no |
| `wf17_credit_exposure` | WF-17 | V2d | yes | yes | no | no | no |
| `wf13_ic_bill` | WF-13 | V3a | yes | no | no | yes | yes (two-system or same connection) |
| `wf15_item_onboard` | WF-15 | V3b | yes | no | no | yes | no |
| `wf18_bank_change` | WF-18 | V3c | yes | yes | yes | no | no |
| `wf19_access_review` | WF-19 | V3d | yes | yes | yes | no | no |
| `wf16_ic_order` | WF-16 | V4a | yes | no | no | yes | yes (two-system or same connection) |
| `wf20_group_ar` | WF-20 | V4b | yes | yes | yes | no | no |
| `wf21_fx_rates` | WF-21 | V4c | yes | yes | yes | no | no |
| `wf22_return` | WF-22 | V5 | yes | no | no | yes | no |

- "The four" = `integration_pairs`, `approval_policies`, `approval_requests`, `workflow_executions` (X6), plus `exchange_expectations` for writers. For WF-15 and WF-22 `integration_pairs` and `approval_policies` are not widened (no pair, no policy); for WF-13 and WF-16 `approval_policies` is not widened (no policy, §16.10).
- **Widening technique (all CHECK lists):** the WF-08 OR technique (`20261201230000_wf08_dispatch.up.sql`): each migration creates a helper `<workflow_key>_widen(tbl, con, extra)`, OR-s its own values onto whatever definition is there, writes the previous definition into the constraint comment as `<workflow_key> prev: <def>`, and drops the helper. The down migration restores exactly that previous definition. So merge order between parallel children is free and nobody hand-unions lists. Two children OR-ing the same value (e.g. `partner`, §16.3) is harmless.
- `integration_pairs_distinct` (§12.8): V3a and V4a OR on `workflow_key = '<key>'`, because two entities can sit in one connection (Odoo companies in one database, NetSuite subsidiaries in one account).

### 16.2 Migrations (one per child, reversible, K8)

Base: the merged tip's latest is `20261202020000_zoho_wf08`. Timestamps below are **reserved** so parallel children never collide. If the tip has a later migration when the child starts, the child keeps its reserved stamp only if it is still later; otherwise the parent renumbers at merge, keeping this order.

| child | file | creates | widens / alters |
|---|---|---|---|
| V1a | `20261203010000_wf09_ic_recon.{up,down}.sql` | `group_entities`, `group_entity_counterparties` (Y1); `group_runs`, `group_run_sources` (Y4); `ic_recon_runs`, `ic_recon_lines` | `ext_records.kind` += `gl_line`, `account`, `partner`; purpose, group run, case keys += `wf09_ic_recon`; `review_cases.reason` += §16.6 WF-09 reasons; **`review_cases`**: `pair_id` DROP NOT NULL, + `entity_id`, + `group_run_id`, + CHECK `review_cases_one_anchor` (§16.6) |
| V1b | `20261203020000_wf11_customer_view.{up,down}.sql` | `group_parties`, `group_party_links` (Y2) | `ext_records.kind` += `partner`; purpose += `wf11_customer_view`; `group_runs.workflow_key` += `wf11_customer_view` (OR onto V1a's CHECK; V1b's migration timestamp is after V1a's, so the table exists) |
| V2a | `20261204010000_wf10_in_transit.{up,down}.sql` | `in_transit_rules`, `in_transit_lines` | purpose, group run, case keys += `wf10_in_transit`; reasons += WF-10 |
| V2b | `20261204020000_wf12_close_pack.{up,down}.sql` | `group_accounts`, `group_account_maps` (Y5); `close_packs`, `close_pack_entities`, `close_pack_lines` | `ext_records.kind` += `tb_line`; purpose, group run += `wf12_close_pack` |
| V2c | `20261204030000_wf14_vendor_dedupe.{up,down}.sql` | `group_hash_salts`, `vendor_bank_snapshots` (Y7); `dup_bill_candidates` | `ext_records.kind` += `partner_bank`; purpose, group run, case keys += `wf14_vendor_dedupe`; reasons += WF-14 |
| V2d | `20261204040000_wf17_credit_exposure.{up,down}.sql` | `group_credit_limits`, `credit_exposure_lines` | purpose, group run += `wf17_credit_exposure` |
| V3a | `20261205010000_wf13_ic_bill.{up,down}.sql` | `ic_bill_proposals` | `ext_records.kind` += `invoice_line`; X6 four (not policies) + expectations += `wf13_ic_bill`; purpose; `integration_pairs_distinct` OR `wf13_ic_bill`; `integration_mappings.entity` += `account` |
| V3b | `20261205020000_wf15_item_onboard.{up,down}.sql` | `item_templates`, `item_proposals`, `item_proposal_targets` | `ext_records.kind` += `item`; X6 requests, executions + expectations += `wf15_item_onboard`; purpose; **Y6** on shared tables (§16.9) |
| V3c | `20261205030000_wf18_bank_change.{up,down}.sql` | `bank_change_callbacks` | purpose, group run, case keys += `wf18_bank_change`; reasons += WF-18 |
| V3d | `20261205040000_wf19_access_review.{up,down}.sql` | `access_rights`, `access_right_grants`, `access_conflict_rules`, `access_review_lines` | `ext_records.kind` += `user_grant`; purpose, group run, case keys += `wf19_access_review`; reasons += WF-19 |
| V4a | `20261206010000_wf16_ic_order.{up,down}.sql` | `ic_order_proposals` | X6 four (not policies) + expectations += `wf16_ic_order`; purpose; `integration_pairs_distinct` OR `wf16_ic_order` |
| V4b | `20261206020000_wf20_group_ar.{up,down}.sql` | `group_ar_matches` | `ext_records.kind` += `payment`; purpose, group run, case keys += `wf20_group_ar`; reasons += WF-20; `scheduled_reports.report` += `group_customer_statement` |
| V4c | `20261206030000_wf21_fx_rates.{up,down}.sql` | `fx_tolerances`, `fx_rate_lines` | `ext_records.kind` += `currency_rate`; purpose, group run, case keys += `wf21_fx_rates`; reasons += WF-21 |
| V5 | `20261207010000_wf22_return.{up,down}.sql` | `return_proposals`, `return_proposal_steps` | `ext_records.kind` += `return_doc`; X6 requests, executions + expectations += `wf22_return`; purpose; `approval_requests_pair_required` OR `wf22_return` |

V0b (facts) and V6 (sandbox) have no migration.

### 16.3 Snapshot kinds (Y3, `ext_records.kind`)

| kind | child | one row per | columns used (X1, §11.2) |
|---|---|---|---|
| `gl_line` | V1a | posted ledger line | `ext_id` line id, `parent_ext_id` move/entry id, `item_ref` = account ext id, `currency_ref`, `amount` = signed balance in transaction currency (debit positive), `doc_date` posting date, `state`; raw keeps company-currency balance, partner id, ref |
| `account` | V1a | chart account | `ext_id`, `state` = account type as read; raw keeps code, name |
| `partner` | V1a, V1b | customer / vendor / IC partner master | `ext_id`, `source_modified_at`; raw keeps only name, tax id, email, roles (G5) |
| `tb_line` | V2b | trial-balance report row (ERPNext report, Office port) | `item_ref` = account ext id, `currency_ref`, `amount` = closing debit − credit; raw keeps debit, credit |
| `partner_bank` | V2c | vendor bank record | `ext_id` bank record id, `parent_ext_id` partner id; **raw never holds an account number or IBAN** (allow-list: bank name, currency, active flag); masked values go to `vendor_bank_snapshots` (Y7) |
| `invoice_line` | V3a | customer invoice line | `parent_ext_id` invoice id, `item_ref`, `uom_ref`, `qty`, `amount` untaxed, `currency_ref`; raw keeps the line account id |
| `item` | V3b | item master | `ext_id`, `item_ref` = item code, `uom_ref` |
| `user_grant` | V3d | user × group/role | `ext_id` `<user id>:<group id>`, `parent_ext_id` user id, `state` = active / inactive |
| `payment` | V4b | customer payment | `amount` total, `qty` = unapplied amount (G9, exact), `currency_ref`, `doc_date` |
| `currency_rate` | V4c | rate row | `item_ref` = `<base>/<quote>` as read, `amount` = rate as read (exact text), `doc_date`; raw keeps orientation fields (G10) |
| `return_doc` | V5 | return or credit document read back | `ext_id`, `parent_ext_id` = original invoice / delivery, `qty`, `amount`, `state` |

Reused kinds: `invoice`, `sales_order`, `delivery`, `fulfillment`, `delivery_move` (shipped line, §14/§12.14), `receipt`, `receipt_line`, `bill`, `bill_line`, `purchase_order`, `purchase_order_line`.

### 16.4 Y1 entity registry and Y4 group runs (V1a)

**`group_entities`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| connection_id | uuid | no | composite FK → `integration_connections` |
| scope_ref | text(1..140) | no | Odoo `res.company` id (digits), NetSuite subsidiary id (digits), ERPNext Company name (must equal the connection's `config.company`), Zoho `organization_id` (must equal the connection's), Office `office`. Checked in Rust per provider |
| legal_name | text(1..200) | no | |
| functional_currency_ref | text(1..64) | no | ISO code as the customer enters it; display and per-currency grouping only |
| status | text | no | `CHECK IN ('active','paused')`, default `'active'` |
| created_by | uuid | no | `REFERENCES users (id)` |
| created_at, updated_at | timestamptz | no | |

Index: `UNIQUE (workspace_id, connection_id, scope_ref)` (`group_entities_scope_key`).

**`group_entity_counterparties`** ("in entity A's books, entity B is partner P on accounts R/P"; customer-declared, never guessed)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| entity_id | uuid | no | composite FK → `group_entities` ON DELETE CASCADE |
| counterparty_entity_id | uuid | no | composite FK → `group_entities`; `CHECK (entity_id <> counterparty_entity_id)` |
| partner_ext_id | text(1..100) | no | partner / customer / vendor id in A's ERP |
| receivable_account_ref, payable_account_ref | text(1..100) | yes | account ext ids in A's ERP |
| created_by, updated_by | uuid | no / yes | `REFERENCES users (id)` |
| created_at, updated_at | timestamptz | no | |

Indexes: `UNIQUE (workspace_id, entity_id, counterparty_entity_id)`; `UNIQUE (workspace_id, entity_id, partner_ext_id)`.

**`group_runs`** (Y4)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| workflow_key | text | no | `CHECK IN ('wf09_ic_recon')`, widened per §16.1 |
| status | text | no | `CHECK IN ('running','succeeded','partial','failed')`, default `'running'` |
| as_of | date | yes | the business date asked about (period end, statement date); NULL = "now" |
| params | jsonb | no | object ≤ 4 KiB, validated per workflow in Rust |
| params_hash | text | no | `CHECK (~ '^[0-9a-f]{64}$')`, sha256 in SQL over `workflow_key` + `params` |
| requested_by | uuid | yes | `REFERENCES users (id)`; NULL = scheduled |
| error_class | text | yes | executions list; `CHECK ((status = 'failed') = (error_class IS NOT NULL))` |
| finished_at | timestamptz | yes | `CHECK ((status = 'running') = (finished_at IS NULL))` |
| created_at, updated_at | timestamptz | no | |

Indexes: `UNIQUE (workspace_id, workflow_key, params_hash) WHERE status = 'running'` (one live run per question, §11.17 B1.2-H precedent: a second request answers with the running run); `(workspace_id, workflow_key, created_at DESC)`.

**`group_run_sources`** (one read run per entity; never updated after `finished`)
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| group_run_id | uuid | no | composite FK → `group_runs` ON DELETE CASCADE |
| entity_id | uuid | no | composite FK → `group_entities` |
| read_run_id | uuid | yes | composite FK → `ext_read_runs` |
| status | text | no | `CHECK IN ('running','succeeded','partial','failed','skipped')` |
| reason | text | yes | `CHECK IN ('entity_paused','connection_inactive','not_supported','row_ceiling','page_limit','read_failed')`; `CHECK ((status IN ('partial','failed','skipped')) = (reason IS NOT NULL))` |
| fetched_at | timestamptz | yes | = the read run's finish; shown as the entity's data age |

Index: `UNIQUE (group_run_id, entity_id)`.

Group run status (SQL at finish): every source `succeeded` → `succeeded`; at least one `succeeded` or `partial` and at least one not → `partial`; none → `failed`. A screen and a voice answer always show each entity's `fetched_at` and any `reason` (plan test `wf09_each_entity_as_of_shown`). `not_supported` = the provider has no such data (e.g. Zoho GL, D-W01); its label is "documents, not ledger" where documents are read instead.

### 16.5 Y2 group master keys (V1b)

**`group_parties`**: `kind text CHECK IN ('customer','vendor','item','person')`, `label text(1..200)`, `created_by uuid NULL REFERENCES users (id)` (NULL = scan), `created_at`, `updated_at`. Extra `UNIQUE (workspace_id, id, kind)` (FK target below).

**`group_party_links`**
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| party_id | uuid | no | FK `(workspace_id, party_id, kind) → group_parties (workspace_id, id, kind)` ON DELETE CASCADE |
| kind | text | no | same CHECK as `group_parties.kind` |
| entity_id | uuid | no | composite FK → `group_entities` |
| ext_id | text(1..100) | no | the record id in that entity's ERP |
| match_basis | text | no | `CHECK IN ('manual','tax_id','bank_hash','code','email')` |
| match_key | text(1..200) | yes | the normalised equal value (tax id, code, email domain + name, or the Y7 hash); never a bank number; `CHECK ((match_basis = 'manual') = (match_key IS NULL))` |
| status | text | no | `CHECK IN ('suggested','confirmed','rejected')`, default `'suggested'` |
| decided_by | uuid | yes | `REFERENCES users (id)` |
| decided_at | timestamptz | yes | `CHECK ((status IN ('confirmed','rejected')) = (decided_by IS NOT NULL AND decided_at IS NOT NULL))` |
| reason | text(1..2000) | yes | required on reject |
| created_at, updated_at | timestamptz | no | |

Indexes: `UNIQUE (workspace_id, entity_id, kind, ext_id) WHERE status = 'confirmed'` (`group_party_links_one_confirmed`, plan Y2); `UNIQUE (workspace_id, party_id, entity_id, ext_id)` (no duplicate suggestion; a rejected row is never suggested again).

Suggestion rule (SQL only, never fuzzy, never auto-confirmed, D-W08): one `INSERT … SELECT` per basis over the latest `partner` / `item` / `user_grant` records of active entities; order tax id, then bank hash (vendors, after V2c), then code (items), then email domain + normalised name (customers, persons). A party is created only for a key group that spans at least two entities. Normalisation: upper case, strip spaces, dots, dashes; emails lower case; done in SQL.

### 16.6 X3 review cases for wave 2 (V1a widens; each child adds its reasons)

V1a alters `review_cases`:
- `pair_id` DROP NOT NULL; new `group_run_id uuid NULL` (composite FK → `group_runs`) and `entity_id uuid NULL` (composite FK → `group_entities`, the entity that must act);
- `CHECK ((pair_id IS NOT NULL) <> (group_run_id IS NOT NULL))` (`review_cases_one_anchor`): wave-1 cases keep a pair, wave-2 cases a group run. `read_run_id` stays NOT NULL = the read run of `entity_id` in that group run.
- Rust reading `pair_id` keeps its type with the sqlx override `pair_id AS "pair_id!"` in wave-1 queries (V1a edits those call sites only).

Reasons (`review_cases.reason` +=):
| WF | reasons | subject_ref |
|---|---|---|
| WF-09 | `ic_unmatched`, `ic_currency_differs`, `ic_unverifiable` | `ic:<entity_id>:<counterparty_entity_id>:<record ext_id>` |
| WF-10 | `in_transit_late`, `in_transit_over_received` | `transit:<ship entity_id>:<shipment ext_id>` |
| WF-14 | `duplicate_bill` | `dupbill:<vendor party_id>:<normalized_ref>:<currency_ref>` |
| WF-18 | `bank_details_changed` | `bank:<entity_id>:<partner ext_id>:<bank ext_id>` |
| WF-19 | `access_conflict` | `access:<person party_id>:<conflict_rule_id>` |
| WF-20 | `payment_other_entity` | `pay:<entity_id>:<payment ext_id>` |
| WF-21 | `fx_rate_differs` | `fx:<base>/<quote>:<rate_date>` |

WF-11, WF-12, WF-17 open no cases (their outputs are lists and lines). Timing differences (WF-09 `timing`), ambiguous / unlinked shipments (WF-10) and missing rates (WF-21) are listed, not cased.

**Case state machine:** §11.3 unchanged (open, awaiting_correction, accepted, resolved_verified, superseded; same decide route, same `snapshot_stale` rule with `snapshot_seen` = the case's `read_run_id`). Wave-2 system moves: `resolved_verified` when a later group run of the same workflow no longer shows the subject; `superseded` when the entity is removed, the counterparty row or the party link it rests on is removed or rejected. Extra rules:
- WF-18: `accept` needs a `bank_change_callbacks` row with `outcome = 'confirmed'` recorded by **another** user than the decider (409 `callback_required` when none; 403 `four_eyes_required` when the only one is the decider's own).
- Visibility: rows with `workflow_key = 'wf18_bank_change'` appear in `review_cases_list` only for callers with `integration.reconcile`; `wf19_access_review` rows only for `integration.manage`. A filter on those keys without the permission → 403.

### 16.7 Per-workflow tables (read workflows)

General: line tables are filled by one `INSERT … SELECT` and never updated (as §11.6 `match_lines`); counts and totals are SQL `GROUP BY` at read time, never stored.

**WF-09 (V1a)**
- `ic_recon_runs`: `group_run_id` (FK, UNIQUE), `entity_id`, `counterparty_entity_id` (FKs → `group_entities`, `CHECK (entity_id <> counterparty_entity_id)`), `period_end date NOT NULL`, `window_days smallint NOT NULL DEFAULT 5 CHECK (window_days BETWEEN 0 AND 31)` (D-W05).
- `ic_recon_lines`: `run_id` (FK → `ic_recon_runs` ON DELETE CASCADE), `side text CHECK IN ('a','b')`, `record_id uuid NOT NULL` (FK → `ext_records`), `currency_ref text(1..64)`, `amount numeric NOT NULL` (signed, as booked; side b negated in SQL for comparison), `ref text(0..200) NULL` (normalised in SQL), `doc_date date`, `result text CHECK IN ('matched','timing','unmatched','currency_differs','unverifiable')`, `match_no integer NULL` (lines matched together share it; `CHECK ((result IN ('matched','timing')) = (match_no IS NOT NULL))`). `UNIQUE (run_id, record_id)`.
- Matching (SQL): 1) currency + amount + normalised ref; 2) currency + amount + `doc_date` within `window_days`, across the period end = `timing`; rest `unmatched`; a counterpart in another currency = `currency_differs`; a Zoho/unsupported side = `unverifiable`. Net difference per currency = `SUM` at read time.

**WF-10 (V2a)**
- `in_transit_rules`: `entity_id`, `counterparty_entity_id` (FKs, distinct), `link_rule text CHECK IN ('erpnext_reference','ref_template','sayla_link')`, `template text(1..200) NULL` (`CHECK ((link_rule = 'ref_template') = (template IS NOT NULL))`, `CHECK (template IS NULL OR template LIKE '%{shipment}%')`), `window_days smallint NOT NULL DEFAULT 7 CHECK (BETWEEN 1 AND 365)` (D-W07). `UNIQUE (workspace_id, entity_id, counterparty_entity_id)`.
- `in_transit_lines`: `group_run_id` (FK, CASCADE), `rule_id` (FK), `ship_record_id uuid` (FK → `ext_records`, a `delivery_move` / `fulfillment` line), `receipt_record_ids uuid[] NOT NULL DEFAULT '{}'`, `item_party_id uuid NULL` (FK → `group_parties`), `shipped_on date`, `shipped_qty`, `received_qty`, `open_qty numeric` (all three in the one `INSERT … SELECT`), `days_in_transit integer` (SQL, against `group_runs.as_of`), `state text CHECK IN ('open','partly_received','received','over_received','unlinked','ambiguous')`, `CHECK (state <> 'ambiguous' OR cardinality(receipt_record_ids) > 1)` (an `open` line with no receipt yet and an `unlinked` line both have none; only the link rule tells them apart). `UNIQUE (group_run_id, ship_record_id)`.
- Read snapshot (`ext_records`): `delivery` / `receipt` header raw `{name, ref, icr, order}`; line raw `{item}`. `order` = the sales order a shipment fulfils / the purchase order a receipt receives, in WF-16's `external_links` id form (Odoo picking `sale_id` / `purchase_id` record id; ERPNext items' `against_sales_order` / `purchase_order` name, null when a document spans several; NetSuite SuiteQL `createdfrom` internal id, UNVERIFIED W2-L4).
- `sayla_link` (SQL, in the one `INSERT … SELECT`): a receipt links when `external_links` holds a row of the workspace with `state = 'linked'`, `source_model = 'purchase_order'`, `source_connection_id` = receiving entity's connection, `target_connection_id` = shipping entity's connection, `source_id` = receipt `order`, `target_id` = shipment `order`. Shipment without `order` = `unlinked`; `pending` / `conflict` links link nothing.

**WF-11 (V1b):** no own table; a run's lines are its sources' `ext_records` filtered by the party's confirmed links (SQL view at read time).

**WF-12 (V2b)**
- `group_accounts` (Y5): `code text(1..32)`, `name text(1..200)`, `class text CHECK IN ('asset','liability','equity','income','expense')`, `active boolean NOT NULL DEFAULT true`. `UNIQUE (workspace_id, code)`.
- `group_account_maps` (Y5): `entity_id` (FK CASCADE), `account_ext_id text(1..100)`, `group_account_id` (FK). `UNIQUE (workspace_id, entity_id, account_ext_id)`.
- `close_packs`: `group_run_id` (FK, UNIQUE), `period_end date NOT NULL`, `status text CHECK IN ('collecting','ready','stale')`, default `'collecting'`.
- `close_pack_entities`: `pack_id` (FK CASCADE), `entity_id` (FK), `read_run_id uuid NULL` (FK), `status text CHECK IN ('fetched','missing','unbalanced','unmapped')`. `UNIQUE (pack_id, entity_id)`. `unbalanced` = SQL `sum(debit) <> sum(credit)`; shown, not used in totals.
- `close_pack_lines`: `pack_id` (FK CASCADE), `entity_id`, `account_ext_id text(1..100)`, `group_account_id uuid NULL` (FK), `currency_ref text(1..64)`, `debit numeric NOT NULL`, `credit numeric NOT NULL` (`CHECK (debit >= 0 AND credit >= 0)`). `UNIQUE (pack_id, entity_id, account_ext_id, currency_ref)`. Group totals = `GROUP BY group_account_id, currency_ref` at read time; unmapped rows listed (NULL group account), never dropped. Elimination list = WF-09 `matched` lines of the same period (read, never posted, D-W10). Pack label: "management pack; not audited consolidation".

**WF-14 (V2c)** — Y7 lives here (§16.8).
- `dup_bill_candidates`: `group_run_id` (FK CASCADE), `vendor_party_id` (FK → `group_parties`, kind `vendor`), `normalized_ref text(1..100)`, `currency_ref text(1..64)`, `amount numeric`, `record_ids uuid[] NOT NULL CHECK (cardinality(record_ids) >= 2)`, `entity_count smallint CHECK (entity_count >= 2)`. Filled by `GROUP BY … HAVING count(DISTINCT entity) > 1` over non-cancelled bills of confirmed vendor links. `UNIQUE (group_run_id, vendor_party_id, normalized_ref, currency_ref, amount)`.

**WF-17 (V2d)**
- `group_credit_limits`: `party_id` (FK → `group_parties`, kind `customer` via `(workspace_id, party_id, kind)` FK with `kind text NOT NULL DEFAULT 'customer' CHECK (kind = 'customer')`), `currency_ref text(1..64)`, `limit_minor bigint NOT NULL CHECK (limit_minor >= 0)`, `currency_decimals smallint CHECK (BETWEEN 0 AND 6)`, `updated_by uuid REFERENCES users (id)`. `UNIQUE (workspace_id, party_id, currency_ref)`. Lives in Sayla only (D-W16).
- `credit_exposure_lines`: `group_run_id` (FK CASCADE), `party_id`, `entity_id` (FKs), `currency_ref`, `open_invoices numeric NOT NULL`, `open_orders numeric NOT NULL`, `fresh boolean NOT NULL` (source `succeeded`; a stale or failed entity is shown, never assumed zero). `UNIQUE (group_run_id, entity_id, currency_ref)`. Exposure vs limit: SQL, per currency, `(open_invoices + open_orders) × 10^decimals` vs `limit_minor`.

**WF-18 (V3c)**
- `bank_change_callbacks` (AO): `case_id` (FK → `review_cases`), `recorded_by uuid NOT NULL REFERENCES users (id)`, `called_at timestamptz NOT NULL`, `number_source text CHECK IN ('previous_master_data')` (the only allowed source), `contact_name text(1..200)`, `outcome text CHECK IN ('confirmed','refused','no_answer')`, `note text(1..2000) NULL`, `created_at clock_timestamp()`.
- Change detection (SQL): for each `(entity, partner, bank record)` the newest `vendor_bank_snapshots.number_hash` differs from the previous one → case; first snapshot of a vendor → no case. Evidence: `last4` before / after and other entities' `last4` for the same vendor party.

**WF-19 (V3d)**
- `access_rights`: `label text(1..200)`. `UNIQUE (workspace_id, lower(label))`.
- `access_right_grants`: `right_id` (FK CASCADE), `entity_id` (FK), `grant_ext_id text(1..100)` (Odoo group id, ERPNext role, Zoho role, NetSuite role). `UNIQUE (workspace_id, entity_id, grant_ext_id)`.
- `access_conflict_rules`: `right_a_id`, `right_b_id` (FKs → `access_rights`, `CHECK (right_a_id < right_b_id)`), `label text(1..200)`. `UNIQUE (workspace_id, right_a_id, right_b_id)`.
- `access_review_lines`: `group_run_id` (FK CASCADE), `person_party_id` (FK, kind `person`), `rule_id` (FK), `record_ids uuid[]` (the `user_grant` rows), `entity_ids uuid[]`. `UNIQUE (group_run_id, person_party_id, rule_id)`. Inactive users are excluded in SQL.

**WF-20 (V4b)**
- `group_ar_matches`: `group_run_id` (FK CASCADE), `payment_record_id` (FK → `ext_records`), `invoice_record_ids uuid[] NOT NULL CHECK (cardinality >= 1)`, `customer_party_id` (FK), `state text CHECK IN ('single','ambiguous')`, `CHECK ((state = 'ambiguous') = (cardinality(invoice_record_ids) > 1))`. `UNIQUE (group_run_id, payment_record_id)`. A case opens only for `single`. Statement: open items per entity and currency, ageing buckets `0-30`, `31-60`, `61-90`, `91+` days against `as_of`, all SQL at read time. Sayla books no journal (D-W18).

**WF-21 (V4c)**
- `fx_tolerances`: `base_ref`, `quote_ref` (`text(1..64)`, `CHECK (base_ref <> quote_ref)`), `tolerance_pct numeric NOT NULL DEFAULT 0 CHECK (>= 0)`. `UNIQUE (workspace_id, base_ref, quote_ref)`. No row = exact.
- `fx_rate_lines`: `group_run_id` (FK CASCADE), `entity_id` (FK), `base_ref`, `quote_ref`, `rate_date date`, `record_id uuid NULL` (FK → `ext_records`), `rate numeric NULL` (normalised to "1 base = rate quote" in SQL per G10), `state text CHECK IN ('equal','within_tolerance','differs','missing')`, `CHECK ((state = 'missing') = (rate IS NULL))`. `UNIQUE (group_run_id, entity_id, base_ref, quote_ref, rate_date)`. Spread = SQL `(max − min) / min × 100` per pair and date. Sayla never picks or pushes a rate (D-W19).

### 16.8 Y7 masked sensitive values (V2c; V3c reuses)

- **`group_hash_salts`**: `workspace_id uuid PRIMARY KEY REFERENCES workspaces (id) ON DELETE CASCADE`, `key_id text CHECK (~ '^[0-9a-f]{16}$')`, `sealed bytea CHECK (octet_length BETWEEN 40 AND 200)`, `created_at`. The 32-byte random salt is sealed with `CredentialKey::seal(workspace_id, "group:bank_hash_salt", salt)` (K18); created on first use; never returned by any route.
- **`vendor_bank_snapshots`** (never updated): `entity_id` (FK), `partner_ext_id text(1..100)`, `bank_ext_id text(1..100)`, `read_run_id` (FK), `last4 text CHECK (last4 ~ '^[0-9A-Z]{1,4}$')`, `number_hash text CHECK (number_hash ~ '^[0-9a-f]{64}$')`, `fetched_at timestamptz`. `UNIQUE (read_run_id, bank_ext_id)`; index `(workspace_id, entity_id, partner_ext_id, bank_ext_id, fetched_at DESC)`.
- Hash = `sha256(salt ‖ normalized)` in Rust (`integrations::masking::bank_hash`); normalized = account number or IBAN upper-cased with spaces and dashes removed. The full number lives only in the provider reply buffer: never stored, never in `raw`, never logged (the adapter's bank structs implement `Debug` as `****<last4>`), never spoken. Voice and screens show `last4` only (plan WF-18 risk).

### 16.9 Y6 one approval → N executions (V3b, shared tables)

V3b's migration alters shared tables (V3a does not need any of this):
- `workflow_executions`: + `target_entity_id uuid NULL` (composite FK → `group_entities`), + `target_step text NULL CHECK (target_step ~ '^[a-z][a-z0-9_]{0,31}$')`; drop `UNIQUE (approval_request_id)`, add `UNIQUE NULLS NOT DISTINCT (approval_request_id, target_entity_id, target_step)`. Wave-1 rows keep both NULL, so they keep one execution per request. V3b updates every `ON CONFLICT (approval_request_id)` and "the execution of this request" read to the new key.
- `approval_requests`: `pair_id` DROP NOT NULL; `CHECK (pair_id IS NOT NULL OR workflow_key IN ('wf15_item_onboard'))` named `approval_requests_pair_required` (V5 ORs `wf22_return`). Wave-1 reads use `pair_id AS "pair_id!"`.
- Expectation target connection (extends B1.1-B, B3-Q2): an execution with `target_entity_id` → that entity's `connection_id`; otherwise the existing pair rule. V3b edits the one resolver in `workflows/recovery/`.
- Approve hook: `dispatch::enqueue_execution` arm `"wf15_item_onboard"` inserts the remaining target executions (the decide already inserted one) in the same transaction and enqueues each; arm `"wf22_return"` (V5) inserts only the first step's execution (§16.10).

### 16.10 Write workflows: proposals, approvals, executions

**Shared rules (WF-13, 15, 16, 22)**
- Approval request: `subject_ref = '<key prefix>:<proposal_id>'` (`wf13:`, `wf15:`, `wf16:`, `wf22:`), revision 1, `required_permission = 'integration.approve'`, no threshold policy (WF-06/08 precedent). `amount_minor` = `round(amount × 10^currency_decimals)` in SQL, with `blocked` `amount_not_exact` when not integral; WF-15 uses `0`, `'XXX'`, `0`. Snapshot `{"v":1,"proposal":{…row, lines, decimal strings…}}`, fingerprint sha256 in SQL. Resubmit refused (409 `approval_not_resubmittable`); a changed source makes a new proposal.
- Requester = the person who submitted; four eyes as §3.1 (plan tests `*_requester_cannot_approve`). No other eligible approver → 422 `no_eligible_approver` on submit.
- Execution: W1 at-most-once per target (attempt row = write intent, reconcile by correlation id, human grant to retry), X4 expectation per execution, reason codes §3.2 reused. `correlation_id` `vz-<32hex>` as today.
- Gates: submit checks `wf07_custom::library::passed(Some(<gate>))` for every target's provider gate (README gate table, rows added by V0b); not passed → 422 `gate_not_passed`, proposal stays `draft`. Odoo bill targets wait for W2-L5 (plan "propose + hand-off": the proposal shows the lines to key by hand).
- Submit confirmation body (voice and UI): the caller repeats what it saw; any difference from the row (SQL equality) → 409 `proposal_state_changed`.

**Proposal state machine (WF-13 `ic_bill_proposals`, WF-16 `ic_order_proposals`; WF-06 shape)**
| from | to | trigger | writer |
|---|---|---|---|
| (new) | `draft` / `blocked` | scan finds a posted IC invoice (WF-13) / confirmed IC PO (WF-16) | `wf13_scan` / `wf16_scan` |
| `blocked` | `draft` | reasons cleared on rescan | scan |
| `draft` | `pending_approval` | submit (creates the approval request) | submit route |
| `pending_approval` | `approved` → `executing` | approve (execution row + job, same tx) | approvals decide + dispatch arm |
| `pending_approval` | `rejected` | reject or return (R-34) | approvals decide |
| `executing` | `done` | target read back and matches (`finish_succeeded`), or the target already holds a document with this correlation id (linked, no create) | `wfNN_execute` / `wfNN_reconcile` |
| `executing` | `failed` | permanent rejection (B3-Q1) | execute |
| `draft`, `blocked`, `pending_approval` | `superseded` | source changed, cancelled or gone (`snapshot_stale` rule on rescan) | scan |

Terminal: `done`, `failed`, `rejected`, `superseded`. Index `UNIQUE (workspace_id, source_entity_id, source_record_ext_id) WHERE status IN ('draft','blocked','pending_approval','approved','executing')` (plan "partial unique on open statuses").

**`ic_bill_proposals`** (V3a) / **`ic_order_proposals`** (V4a), same columns:
| column | type | null | rule |
|---|---|---|---|
| id, workspace_id | uuid | no | |
| pair_id | uuid | no | composite FK → `integration_pairs` (`workflow_key` `wf13_ic_bill` / `wf16_ic_order`; source = invoice / PO side connection, target = bill / SO side) |
| source_entity_id, target_entity_id | uuid | no | composite FKs → `group_entities`; distinct; a `group_entity_counterparties` row must exist both ways |
| source_record_ext_id | text(1..100) | no | invoice / PO id in the source ERP |
| source_read_run_id | uuid | no | composite FK → `ext_read_runs` |
| lines | jsonb | no | array ≤ 256 KiB: `[{source_line_ext_id, item:{source_id,target_id,label}, uom:{…}, account:{…}, qty, price_unit, subtotal}]`, decimal strings; `target_id` NULL only while blocked |
| currency_ref | text(1..64) | no | |
| currency_decimals | smallint | no | `BETWEEN 0 AND 6` |
| amount | numeric | no | untaxed source total, copied exactly (plan `wf13_amount_copied_exact_numeric`) |
| status | text | no | machine above |
| blocked_reasons | text[] | no | default `'{}'`; `unmapped:<item\|uom\|account\|currency>:<source_id>`, `counterparty_not_set`, `currency_not_allowed`, `amount_not_exact`; `CHECK ((status = 'blocked') = (cardinality(blocked_reasons) > 0))` |
| approval_request_id, execution_id | uuid | yes | composite FKs |
| result_ext_id | text(1..100) | yes | `CHECK (status <> 'done' OR result_ext_id IS NOT NULL)` |
| created_at, updated_at | timestamptz | no | |

Credit notes in the source are listed, never mirrored (D-W11). Mirror bill = draft only (D-W12). WF-16 price = buyer PO price (D-W15). Pair mappings used: `product`, `uom`, `currency`, `account` (new entity, V3a: source revenue account → target expense account). The target partner is the counterparty row's `partner_ext_id` in the target entity.

Target create and idempotency handle (all UNVERIFIED until the gate; fakes are doc-copied):
| platform | WF-13 draft bill | WF-16 draft SO | handle (= correlation id) | gate |
|---|---|---|---|---|
| NetSuite | `POST /vendorBill` | `POST /salesOrder` | `externalId`, find `q=externalId IS` | W2-L6 / W2-L11 |
| ERPNext | `POST /api/resource/Purchase Invoice` (docstatus 0) | `POST /api/resource/Sales Order` (docstatus 0) | customer-created Custom Field `verzo_correlation_id` (as §13.8) | W2-L7 / W2-L11 |
| Zoho | `POST /bills` | `POST /salesorders?ignore_auto_number_generation=true` | bill `reference_number` / `salesorder_number` (ZW7 style) | W2-L8 / W2-L11 |
| Odoo | hand-off only (W2-L5, G4) | `sale.order` create draft, `client_order_ref` (G8) | `client_order_ref` | W2-L5 / W2-L11 |
| Office | payables port draft bill, `external_ref` | orders port draft, `external_ref` | `external_ref` | Office-native gap 2 |

`target_ref` = `<provider>:<connection_id>:<record type>:<id>`; expectation `target_kind` = the record type, `target_external_id` = correlation id.

**WF-15 (V3b) and WF-22 (V5): multi-target proposals**
| from | to | trigger |
|---|---|---|
| (new) | `draft` / `blocked` | create route (WF-15) / create route (WF-22); per-target dry-run read checks required fields and finds existing records |
| `blocked` | `draft` | reasons cleared (edit or rescan) |
| `draft` | `pending_approval` | submit |
| `pending_approval` | `approved` → `executing` | approve (Y6) |
| `pending_approval` | `rejected` | reject or return |
| `executing` | `done` | every target `done` or `linked` |
| `executing` | `partially_done` | at least one target `failed`, at least one `done`/`linked`, none in flight |
| `partially_done` | `done` | the failed target retried through the existing execution routes and done |
| `executing` | `failed` | every target failed |
| `draft`, `blocked` | `superseded` | WF-22: source invoice changed or credited elsewhere |

Terminal: `done`, `failed`, `rejected`, `superseded`. `partially_done` stays open until every target is terminal-good or a person closes the failed execution (`close_no_po` → target `failed` kept, proposal stays `partially_done`, label "closed by hand").

- **`item_templates`**: `entity_id` (FK CASCADE), `defaults jsonb` (object ≤ 16 KiB: code rule, uom, tax, category per provider), `updated_by`. `UNIQUE (workspace_id, entity_id)`.
- **`item_proposals`**: `label text(1..200)`, `fields jsonb` (object ≤ 16 KiB), `status CHECK IN ('draft','blocked','pending_approval','approved','executing','done','partially_done','failed','rejected')`, `requested_by uuid REFERENCES users (id)`, `approval_request_id`, `item_party_id uuid NULL` (FK, set after verify). Prices are not set (D-W14).
- **`item_proposal_targets`**: `proposal_id` (FK CASCADE), `entity_id` (FK), `fields jsonb` (resolved per entity), `status CHECK IN ('pending','blocked','executing','done','linked','failed')`, `blocked_reasons text[]` (`missing_field:<name>`, `connection_inactive`), `execution_id uuid NULL` (FK), `result_ext_id text(1..100) NULL`. `UNIQUE (proposal_id, entity_id)`. After verify: Y2 `item` link (`match_basis 'code'`, `confirmed`, `decided_by` = approver) and a pair `product` mapping for each existing pair between two targeted entities. Execution `target_step = 'item_create'`. Handle: the per-entity item code (NetSuite also `externalId` = correlation id); an existing code is linked, not created.
- **`return_proposals`**: `sale_entity_id`, `stock_entity_id` (FKs, distinct), `invoice_ext_id text(1..100)`, `source_read_run_id`, `lines jsonb` (`[{invoice_line_ext_id, item, qty, amount}]`), `currency_ref`, `currency_decimals`, `amount numeric` (credit total, SQL from line qty × invoiced price), `status` (WF-15 list + `superseded`), `requested_by`, `approval_request_id`. `UNIQUE (workspace_id, sale_entity_id, invoice_ext_id) WHERE status IN ('draft','blocked','pending_approval','approved','executing')`.
- **`return_proposal_steps`**: `proposal_id` (FK CASCADE), `step text CHECK IN ('return_receipt','credit_note')`, `entity_id`, `status CHECK IN ('waiting','pending','executing','done','linked','failed','skipped')`, `execution_id`, `result_ext_id`. `UNIQUE (proposal_id, step)`. On approve only `return_receipt` gets an execution; `credit_note` stays `waiting` and gets its execution (and job) in the same transaction as the receipt's `finish_succeeded`; receipt `failed` → credit `skipped`, proposal `failed` (D-W20: no credit without goods). Execution `target_step` = the step name.

### 16.11 Routes

Paths are relative to `/v1`, `{workspace}` per R-1; update is `POST` (R-2); list paging K10; async creates answer 202 with the id (R-36). Permission shorthand as §11. A second create with the same params while one runs returns 202 with that run's id.

**Registry and keys**
| method + path | perm | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/group/entities` | view | — | `{"data":[Entity]}` | | `group_entities_list` |
| POST `/workspace/{workspace}/group/entities` | manage | `{"entities":[EntityInput]}` full replace by `(connection_id, scope_ref)`; absent ones deleted | `{"message":"ok"}` | 422 fields (`scope_ref` per provider), 409 `entity_in_use` | `group_entities_update` |
| GET `/workspace/{workspace}/group/entities/{entity}/counterparties` | view | — | `{"data":[Counterparty]}` | 404 | `group_counterparties_get` |
| POST `/workspace/{workspace}/group/entities/{entity}/counterparties` | manage | `{"counterparties":[CounterpartyInput]}` full replace | `{"message":"ok"}` | 404, 422 | `group_counterparties_update` |
| GET `/workspace/{workspace}/group/parties?kind=&q=&status=&page=&page_size=` | view | — | list of `Party` (links included; `q` matches label and linked ext ids) | 422 unknown kind | `group_parties_search` |
| POST `/workspace/{workspace}/group/parties` | reconcile | `{"kind","label","links":[{"entity_id","ext_id"}]}` (manual, `confirmed`) | 201 `{"data":{"party_id"}}` | 409 `party_link_taken`, 422 | `group_parties_create` |
| POST `/workspace/{workspace}/group/parties/{party}/links` | reconcile | `{"entity_id","ext_id"}` (manual, `confirmed`) | 201 `{"data":{"link_id"}}` | 404, 409 `party_link_taken` | `group_party_links_create` |
| POST `/workspace/{workspace}/group/parties/{party}/links/{link}/decide` | reconcile | `{"decision":"confirm\|reject","ext_id","reason"?}` + `Idempotency-Key` (`ext_id` must equal the link's, else 422 `ext_id`; reason required for reject) | `{"data":Party}` | 404, 409 `party_link_taken`, 409 `party_link_already_decided`, 422 reason / ext_id | `group_party_links_decide` |
| POST `/workspace/{workspace}/group/parties/scan` | reconcile | `{"kind"}` | 202 `{"message":"ok"}` | 422 kind | `group_parties_scan` |
| GET / POST `/workspace/{workspace}/group/accounts` | view / manage | — / `{"accounts":[GroupAccount]}` full replace | `{"data":[GroupAccount]}` / `{"message":"ok"}` | 409 `entity_in_use` (account mapped) | `group_accounts_get` / `group_accounts_update` |
| GET / POST `/workspace/{workspace}/group/entities/{entity}/account-map` | view / manage | — / `{"maps":[{"account_ext_id","group_account_id"}]}` full replace | `{"data":[AccountMap]}` / ok | 404, 422 | `group_account_map_get` / `group_account_map_update` |

A confirmed link whose `(entity, kind, ext_id)` is already confirmed elsewhere → 409 `party_link_taken`. `decide reject` on a `confirmed` link unlinks it (status `rejected`).

**Read workflows** (all: GET list `…/runs?page=&page_size=` is `internal`; run GET answers `{"data":<Run>}` while running too)
| method + path | perm | body | success | errors | operation_id |
|---|---|---|---|---|---|
| POST `/workspace/{workspace}/workflows/ic-recon/runs` | view | `{"entity_id","counterparty_entity_id","period_end"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 entity, 422 `entity_not_active`, 422 `counterparty_not_set` | `workflows_ic_recon_runs_create` |
| GET `/workspace/{workspace}/workflows/ic-recon/runs/{group_run}?result=` | view | — | `{"data":IcReconRun}` | 404 | `workflows_ic_recon_runs_get` |
| GET `/workspace/{workspace}/workflows/ic-recon/runs` | view | — | list | | `workflows_ic_recon_runs_list` |
| POST `/workspace/{workspace}/workflows/customer-view/runs` | view | `{"party_id","date_from","date_to"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 party, 422 dates (≤ 366 days) | `workflows_customer_view_runs_create` |
| GET `/workspace/{workspace}/workflows/customer-view/runs/{group_run}` | view | — | `{"data":CustomerView}` | 404 | `workflows_customer_view_runs_get` |
| GET / POST `/workspace/{workspace}/group/in-transit-rules` | view / manage | — / `{"rules":[InTransitRule]}` full replace | list / ok | 422 | `group_in_transit_rules_get` / `group_in_transit_rules_update` |
| POST `/workspace/{workspace}/workflows/in-transit/runs` | view | `{"entity_id"?,"as_of"?}` (none = every rule) + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 422 | `workflows_in_transit_runs_create` |
| GET `/workspace/{workspace}/workflows/in-transit/runs/{group_run}?state=` | view | — | `{"data":InTransitRun}` | 404, 422 state | `workflows_in_transit_runs_get` |
| POST `/workspace/{workspace}/workflows/close-packs` | view | `{"period_end"}` + `Idempotency-Key` | 202 `{"data":{"close_pack_id"}}` | 422 | `workflows_close_packs_create` |
| GET `/workspace/{workspace}/workflows/close-packs/{close_pack}` | view | — | `{"data":ClosePack}` | 404 | `workflows_close_packs_get` |
| GET `/workspace/{workspace}/workflows/close-packs/{close_pack}/csv` | view | — | `text/csv` (same rows as the screen) | 404 | `workflows_close_packs_csv` |
| POST `/workspace/{workspace}/workflows/vendor-dedupe/runs` | view | `{}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | | `workflows_vendor_dedupe_runs_create` |
| GET `/workspace/{workspace}/workflows/vendor-dedupe/runs/{group_run}` | view | — | `{"data":VendorDedupeRun}` | 404 | `workflows_vendor_dedupe_runs_get` |
| GET / POST `/workspace/{workspace}/group/parties/{party}/credit-limits` | view / manage | — / `{"limits":[{"currency_ref","limit_minor","currency_decimals"}]}` full replace | list / ok | 404, 422 (party not a customer) | `group_credit_limits_get` / `group_credit_limits_update` |
| POST `/workspace/{workspace}/workflows/credit-exposure/runs` | view | `{"party_id"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 | `workflows_credit_exposure_runs_create` |
| GET `/workspace/{workspace}/workflows/credit-exposure/runs/{group_run}` | view | — | `{"data":CreditExposure}` | 404 | `workflows_credit_exposure_runs_get` |
| POST `/workspace/{workspace}/review-cases/{case}/callbacks` | reconcile | `{"called_at","contact_name","outcome","note"?}` + `Idempotency-Key` (WF-18 cases only) | 201 `{"data":{"callback_id"}}` | 404 (not a WF-18 case), 409 `review_case_already_decided` | `review_cases_callbacks_create` |
| GET / POST `/workspace/{workspace}/group/access-rights` | manage | — / `{"rights":[AccessRight],"rules":[ConflictRule]}` full replace | `{"data":{"rights","rules"}}` / ok | 422 | `group_access_rights_get` / `group_access_rights_update` |
| POST `/workspace/{workspace}/workflows/access-review/runs` | manage | `{}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | | `workflows_access_review_runs_create` |
| GET `/workspace/{workspace}/workflows/access-review/runs/{group_run}` | manage | — | `{"data":AccessReviewRun}` | 404 | `workflows_access_review_runs_get` |
| POST `/workspace/{workspace}/workflows/group-ar/runs` | view | `{"party_id"?,"as_of"?}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 | `workflows_group_ar_runs_create` |
| GET `/workspace/{workspace}/workflows/group-ar/runs/{group_run}` | view | — | `{"data":GroupArRun}` | 404 | `workflows_group_ar_runs_get` |
| GET `/workspace/{workspace}/workflows/group-ar/statements/{party}?as_of=` | view | — | `{"data":Statement}` (latest finished run) | 404 | `workflows_group_ar_statement_get` |
| GET / POST `/workspace/{workspace}/group/fx-tolerances` | view / manage | — / `{"tolerances":[FxTolerance]}` full replace | list / ok | 422 | `group_fx_tolerances_get` / `group_fx_tolerances_update` |
| POST `/workspace/{workspace}/workflows/fx-rates/runs` | view | `{"rate_date","pairs":[{"base_ref","quote_ref"}]?}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 422 | `workflows_fx_rates_runs_create` |
| GET `/workspace/{workspace}/workflows/fx-rates/runs/{group_run}` | view | — | `{"data":FxRatesRun}` | 404 | `workflows_fx_rates_runs_get` |

Each `…/runs` GET list route (`workflows_<slug>_runs_list`) exists for the Office history panel, `internal`. Review cases use the existing `review_cases_list` / `review_cases_decide` with the new keys (§16.6 visibility).

**Write workflows**
| method + path | perm | body | success | errors | operation_id |
|---|---|---|---|---|---|
| GET `/workspace/{workspace}/workflows/ic-bills?status=&page=&page_size=` | view | — | list of `IcProposal` | 422 status | `workflows_ic_bills_list` |
| GET `/workspace/{workspace}/workflows/ic-bills/{proposal}` | view | — | `{"data":IcProposal}` | 404 | `workflows_ic_bills_get` |
| POST `/workspace/{workspace}/workflows/ic-bills/scan` | approve | `{"pair_id"}` | 202 `{"message":"ok"}` | 404 | `workflows_ic_bills_scan` |
| POST `/workspace/{workspace}/workflows/ic-bills/{proposal}/submit` | approve | `{"target_entity_id","amount"}` + `Idempotency-Key` | `{"data":IcProposal}` | 409 `proposal_state_changed`, 422 `gate_not_passed`, 422 `no_eligible_approver` | `workflows_ic_bills_submit` |
| same four under `/workflows/ic-orders` | same | same | same | same | `workflows_ic_orders_{list,get,scan,submit}` |
| POST `/workspace/{workspace}/workflows/item-onboarding` | approve | `{"label","fields","target_entity_ids":[uuid]}` + `Idempotency-Key` | 201 `{"data":ItemProposal}` | 404 entity, 422 | `workflows_item_onboarding_create` |
| GET `/workspace/{workspace}/workflows/item-onboarding[/{proposal}]` | view | — | list / `{"data":ItemProposal}` | 404 | `workflows_item_onboarding_list` / `_get` |
| POST `/workspace/{workspace}/workflows/item-onboarding/{proposal}/submit` | approve | `{"target_entity_ids":[uuid]}` + `Idempotency-Key` | `{"data":ItemProposal}` | as ic-bills | `workflows_item_onboarding_submit` |
| GET / POST `/workspace/{workspace}/group/entities/{entity}/item-template` | view / manage | — / `{"defaults":{…}}` | `{"data":ItemTemplate}` / ok | 404, 422 | `group_item_template_get` / `group_item_template_update` |
| POST `/workspace/{workspace}/workflows/returns` | approve | `{"sale_entity_id","stock_entity_id","invoice_ext_id","lines":[{"invoice_line_ext_id","qty"}]}` + `Idempotency-Key` | 201 `{"data":ReturnProposal}` | 404, 422 (qty above invoiced, SQL) | `workflows_returns_create` |
| GET `/workspace/{workspace}/workflows/returns[/{proposal}]` | view | — | list / `{"data":ReturnProposal}` | 404 | `workflows_returns_list` / `_get` |
| POST `/workspace/{workspace}/workflows/returns/{proposal}/submit` | approve | `{"target_entity_ids":[uuid]}` + `Idempotency-Key` | `{"data":ReturnProposal}` | as ic-bills | `workflows_returns_submit` |

Pairs: `POST …/integrations/pairs` accepts `workflow_key: "wf13_ic_bill"` / `"wf16_ic_order"` with any two of `odoo`, `netsuite`, `erpnext`, `zoho_inventory`, `office`, or the same connection on both sides; activation checks only that both connections are active (B1.2-F precedent). Approve / reject stay the existing approvals routes; retry and resolve stay the existing execution routes.

**JSON (decimal strings per K25; `as_of` = rfc3339 of the source's `fetched_at`)**
```jsonc
// Entity / EntityInput (input has no id, status optional)
{ "id", "connection_id", "provider": "odoo|netsuite|erpnext|zoho_inventory|office", "scope_ref": "3", "legal_name",
  "functional_currency_ref": "KES", "status": "active|paused" }
// Counterparty / CounterpartyInput
{ "id", "counterparty_entity_id", "partner_ext_id", "receivable_account_ref": "…|null", "payable_account_ref": "…|null" }
// Party
{ "id", "kind": "customer|vendor|item|person", "label",
  "links": [ { "id", "entity_id", "entity_label", "ext_id", "match_basis", "status": "suggested|confirmed|rejected",
               "decided_by": { "user_id","name" } | null, "decided_at": "…|null" } ] }
// GroupRunSource (in every run below)
{ "entity_id", "entity_label", "status": "running|succeeded|partial|failed|skipped", "reason": "code|null", "as_of": "rfc3339|null" }
// IcReconRun
{ "group_run_id", "status", "entity_id", "counterparty_entity_id", "period_end", "window_days": 5, "sources": [GroupRunSource],
  "net": [ { "currency_ref", "side_a": "41200.00", "side_b": "-39950.00", "difference": "1250.00" } ],
  "counts": { "matched": 0, "timing": 0, "unmatched": 0, "currency_differs": 0, "unverifiable": 0 },
  "lines": [ { "side": "a|b", "record_id", "ext_id", "label", "doc_date", "currency_ref", "amount", "ref", "result", "match_no": 1, "case_id": "uuid|null" } ] }
// CustomerView
{ "group_run_id", "status", "party": Party, "date_from", "date_to", "sources": [GroupRunSource],
  "totals": [ { "entity_id", "currency_ref", "kind": "sales_order|delivery|invoice", "amount", "count" } ],
  "timeline": [ { "entity_id", "kind", "record_id", "ext_id", "label", "doc_date", "state", "currency_ref", "amount", "link": "url|null" } ] }
// InTransitRule
{ "id", "entity_id", "counterparty_entity_id", "link_rule": "erpnext_reference|ref_template|sayla_link", "template": "…|null", "window_days": 7 }
// InTransitRun
{ "group_run_id", "status", "as_of", "sources": [GroupRunSource], "counts": { "open": 0, "partly_received": 0, "received": 0, "over_received": 0, "unlinked": 0, "ambiguous": 0 },
  "lines": [ { "entity_id", "counterparty_entity_id", "shipment_label", "item_label", "shipped_on", "shipped_qty", "received_qty", "open_qty",
               "days_in_transit": 9, "late": true, "state", "case_id": "uuid|null" } ] }
// ClosePack
{ "id", "group_run_id", "period_end", "status": "collecting|ready|stale", "label": "management pack; not audited consolidation",
  "entities": [ { "entity_id", "entity_label", "status": "fetched|missing|unbalanced|unmapped", "as_of", "unmapped_accounts": ["…"] } ],
  "totals": [ { "group_account_id": "uuid|null", "code": "…|null", "name": "…|null", "currency_ref", "debit", "credit" } ],
  "eliminations": [ { "ic_recon_run_id", "entity_id", "counterparty_entity_id", "currency_ref", "amount" } ], "open_ic_cases": 3 }
// GroupAccount / AccountMap
{ "id", "code", "name", "class": "asset|liability|equity|income|expense", "active": true }  /  { "account_ext_id", "group_account_id" }
// VendorDedupeRun
{ "group_run_id", "status", "sources": [GroupRunSource], "suggested_links": 4,
  "candidates": [ { "vendor_party_id", "vendor_label", "normalized_ref", "currency_ref", "amount",
                    "bills": [ { "entity_id", "record_id", "ext_id", "label", "state" } ], "case_id": "uuid|null" } ] }
// CreditExposure
{ "group_run_id", "status", "party_id", "sources": [GroupRunSource],
  "per_currency": [ { "currency_ref", "limit_minor": 5000000 | null, "decimals": 2, "exposure": "41200.00", "over": true | false | null,
                      "entities": [ { "entity_id", "open_invoices", "open_orders", "fresh": true, "erp_limit": "…|null" } ] } ] }
// DispatchPlan (§14) gains, V2d:
"credit": { "party_id", "state": "within|over|unknown|no_limit", "group_run_id": "uuid|null", "per_currency": [ … as above … ] } | null
// Bank-change case evidence (WF-18; inside ReviewCase.evidence)
{ "record_ids": [], "summary", "before_last4": "0912", "after_last4": "4471", "others": [ { "entity_id", "last4" } ],
  "callbacks": [ { "recorded_by": { "user_id","name" }, "called_at", "contact_name", "outcome" } ] }
// AccessRight / ConflictRule / AccessReviewRun
{ "id", "label", "grants": [ { "entity_id", "grant_ext_id" } ] }  /  { "id", "right_a_id", "right_b_id", "label" }
{ "group_run_id", "status", "sources": [GroupRunSource], "ns_roles_label": "documented contract only|null",
  "lines": [ { "person_party_id", "person_label", "rule_id", "rule_label", "grants": [ { "entity_id", "grant_ext_id", "user_ext_id" } ], "case_id" } ] }
// GroupArRun / Statement
{ "group_run_id", "status", "sources": [GroupRunSource],
  "matches": [ { "payment": { "entity_id","record_id","ext_id","amount","unapplied","currency_ref" }, "invoices": [ { "entity_id","record_id","ext_id","open" } ], "state": "single|ambiguous", "case_id" } ] }
{ "party": Party, "as_of", "group_run_id", "per_currency": [ { "currency_ref", "buckets": { "0-30": "…", "31-60": "…", "61-90": "…", "91+": "…" }, "total",
  "items": [ { "entity_id", "ext_id", "label", "doc_date", "due_date": "…|null", "open", "days": 12 } ] } ] }
// FxTolerance / FxRatesRun
{ "base_ref", "quote_ref", "tolerance_pct": "0.5" }
{ "group_run_id", "status", "rate_date", "sources": [GroupRunSource],
  "pairs": [ { "base_ref", "quote_ref", "spread_pct": "0.80|null", "state": "equal|within_tolerance|differs|missing",
               "rates": [ { "entity_id", "rate": "…|null", "state" } ], "case_id": "uuid|null" } ] }
// IcProposal (ic-bills, ic-orders)
{ "id", "pair_id", "source_entity_id", "target_entity_id", "source_record_ext_id", "source_label", "target_provider",
  "status", "blocked_reasons": [ { "code", "entity": "…|null", "source_id": "…|null" } ], "lines": [ … ], "currency_ref", "amount",
  "gate": { "id": "W2-L6", "passed": false }, "approval_request_id": "uuid|null", "execution": ExecutionSummary | null,
  "result_ext_id": "…|null", "as_of", "created_at", "updated_at" }
// ItemProposal / ReturnProposal
{ "id", "label", "fields": {}, "status", "approval_request_id", "requested_by": { "user_id","name" },
  "targets": [ { "entity_id", "entity_label", "status", "blocked_reasons": [], "gate": { "id","passed" }, "execution": ExecutionSummary | null, "result_ext_id" } ] }
{ "id", "sale_entity_id", "stock_entity_id", "invoice_ext_id", "lines": [ … ], "currency_ref", "amount", "status", "approval_request_id",
  "steps": [ { "step": "return_receipt|credit_note", "entity_id", "status", "gate": { "id","passed" }, "execution": ExecutionSummary | null, "result_ext_id" } ] }
```

### 16.12 Jobs (`src/jobs/kinds.rs`; each child adds only its own kinds)

Run jobs are workspace jobs. Scheduled kinds are system jobs that fan out one workspace job of the same kind per workspace with at least one active entity (R-20 style; payload `{}`), or per active pair for the scans.

| kind const | name | child | enqueue | keys |
|---|---|---|---|---|
| `WF09_RUN` | `wf09_run` | V1a | `POST …/ic-recon/runs` | `dedupe_key = <group_run_id>`, `concurrency_key = "group:<workspace_id>"` |
| `GROUP_PARTY_SCAN` | `group_party_scan` | V1b | `SCHEDULES` `Every::DailyAt` 02:00 UTC, fan-out; `POST …/group/parties/scan` | `dedupe_key = "group_party_scan:<kind>"`, `concurrency_key = "group:<workspace_id>"` |
| `WF11_RUN` | `wf11_run` | V1b | `POST …/customer-view/runs` | `dedupe_key = <group_run_id>` (no concurrency key: voice latency) |
| `WF10_RUN` | `wf10_run` | V2a | `SCHEDULES` `DailyAt` 05:00, fan-out; POST | `dedupe_key = <group_run_id>` (scheduled: `"wf10_run:daily"`), `concurrency_key = "group:<workspace_id>"` |
| `WF12_RUN` | `wf12_run` | V2b | `POST …/close-packs` | `dedupe_key = <group_run_id>`, `concurrency_key = "group:<workspace_id>"` |
| `WF14_RUN` | `wf14_run` | V2c | `SCHEDULES` `DailyAt` 03:00, fan-out; POST | as WF10 (`"wf14_run:daily"`) |
| `WF17_RUN` | `wf17_run` | V2d | POST; WF-08 dispatch check for a party with a limit | `dedupe_key = <group_run_id>` |
| `WF13_SCAN` | `wf13_scan` | V3a | `SCHEDULES` `Every::Minutes(15)`, fan-out per active pair; `…/ic-bills/scan` | `dedupe_key = "wf13_scan:<pair>"`, `concurrency_key = "wf13:<pair>"` |
| `WF13_EXECUTE` / `WF13_RECONCILE` | `wf13_execute` / `wf13_reconcile` | V3a | dispatch arm `"wf13_ic_bill"` / execute | `<execution_id>`, `max_attempts = 5` / `"wf13_reconcile:<execution_id>"`, 10 |
| `WF15_EXECUTE` / `WF15_RECONCILE` | `wf15_execute` / `wf15_reconcile` | V3b | dispatch arm `"wf15_item_onboard"` (one per target execution) | as WF13 |
| `WF18_RUN` | `wf18_run` | V3c | `SCHEDULES` `DailyAt` 04:00, fan-out | `dedupe_key = "wf18_run:daily"`, `concurrency_key = "group:<workspace_id>"` |
| `WF19_RUN` | `wf19_run` | V3d | POST | `dedupe_key = <group_run_id>`, `concurrency_key = "group:<workspace_id>"` |
| `WF16_SCAN`, `WF16_EXECUTE`, `WF16_RECONCILE` | `wf16_scan`, `wf16_execute`, `wf16_reconcile` | V4a | as WF-13 | as WF-13 with `wf16` |
| `WF20_RUN` | `wf20_run` | V4b | POST; scheduled report `group_customer_statement` queues one | `dedupe_key = <group_run_id>`, `concurrency_key = "group:<workspace_id>"` |
| `WF21_RUN` | `wf21_run` | V4c | POST | same |
| `WF22_EXECUTE` / `WF22_RECONCILE` | `wf22_execute` / `wf22_reconcile` | V5 | dispatch arm `"wf22_return"`; credit step queued by the receipt's `finish_succeeded` | as WF13 |

`SCHEDULES` grows by 1 each in V1b, V2a, V2c, V3a, V3c, V4a (17 → 23). `group:<workspace_id>` serialises one workspace's group reads (K17 keys are global; the workspace id makes it unique), so a group's ERPs are never hit by two wave-2 runs at once. Provider budgets still apply (Zoho daily budget, §12).

### 16.13 Error codes (`AppError::Reason`, K14) and readable messages

| status | code | where | message |
|---|---|---|---|
| 422 | `entity_not_active` | run creates, proposals | `This entity is paused. Turn it on in group settings first.` |
| 422 | `counterparty_not_set` | ic-recon runs, ic-bills / ic-orders scan | `Set up how these two entities appear in each other's books first.` |
| 409 | `entity_in_use` | entities, accounts update | `This entity or account has history and cannot be removed. Pause it instead.` |
| 409 | `party_link_taken` | party create, link create, decide confirm | `This record is already linked to another group customer, vendor, item or person.` |
| 409 | `party_link_already_decided` | link decide | `This link was already decided.` |
| 409 | `callback_required` | review case decide `accept` on WF-18 | `Record a confirming call-back by another person before closing this case.` |
| 403 | `four_eyes_required` (reused) | WF-18 accept by the callback's recorder; approvals | `Another person must close this case.` (WF-18 text) |
| 409 | `proposal_state_changed` (reused) | submit (state or confirmation differs) | `This proposal changed. Reload and check it again.` |
| 422 | `gate_not_passed` (reused) | submit | `Writing to <ERP> for this workflow is not verified yet.` |
| 422 | `no_eligible_approver` (reused) | submit | as §14.5 |
| 409 | `snapshot_stale`, `review_case_already_decided`, `approval_*`, `execution_state_changed`, `retry_*` (reused) | as §5.6, §11.13 | unchanged |

Provider errors keep `ErrorClass` and the per-provider detail tables (§12.5, §13.5). The UI maps every code to its sentence; raw codes never show on screen.

### 16.14 Sayla tools (`apps/office/lib/voice/operation-policy.json`)

Shape as §11.12 / §14.6: `authorization.allOf` = the route's permission, `boundary: "workspace"`, `reason` names the workflow and "quantities and amounts come from the API (computed in SQL), never from the assistant". Run creates are `risk: "read"` with `effects: []`: they save only a Sayla run row and read the ERPs (WF-05 / WF-08 check precedent). Writes are approval-gated: the tool only sends a proposal for another person's approval; the ERP write runs after that approval (`effects: ["record"]`, `retry.mode: "idempotency_key"`, `reconciliation: [<get>]`).

| operation_id | disposition | risk | allOf | confirmationFields | other |
|---|---|---|---|---|---|
| `group_entities_list` | execute | read | `integration.view` | | |
| `group_parties_search` | execute | read | `integration.view` | | |
| `group_party_links_decide` | execute | write | `integration.reconcile` | `["decision","ext_id"]` | `reconciliation: ["group_parties_search"]`; the party is named from the path (plan `["party","ext_id"]`) |
| `workflows_ic_recon_runs_create`, `_get` | execute | read | `integration.view` | | `retry.mode: "reconcile_only"` |
| `workflows_customer_view_runs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_in_transit_runs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_close_packs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_vendor_dedupe_runs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_credit_exposure_runs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_access_review_runs_create`, `_get` | execute | read | `integration.manage` | | same (D-W17) |
| `workflows_group_ar_runs_create`, `_get`, `workflows_group_ar_statement_get` | execute | read | `integration.view` | | same |
| `workflows_fx_rates_runs_create`, `_get` | execute | read | `integration.view` | | same |
| `workflows_ic_bills_get`, `workflows_ic_orders_get`, `workflows_item_onboarding_get`, `workflows_returns_get` | execute | read | `integration.view` | | |
| `workflows_ic_bills_submit`, `workflows_ic_orders_submit` | execute | write | `integration.approve` | `["target_entity_id","amount"]` | approval-gated |
| `workflows_item_onboarding_create` | execute | write | `integration.approve` | `["label","target_entity_ids"]` | saves a Sayla draft only |
| `workflows_item_onboarding_submit` | execute | write | `integration.approve` | `["target_entity_ids"]` | approval-gated |
| `workflows_returns_create` | execute | write | `integration.approve` | `["invoice_ext_id","lines"]` | saves a Sayla draft only |
| `workflows_returns_submit` | execute | write | `integration.approve` | `["target_entity_ids"]` | approval-gated |

Every other wave-2 operation is `disposition: "internal"`, explicitly: all `group_*_update`, `group_parties_create`, `group_party_links_create`, `group_parties_scan`, `review_cases_callbacks_create` (WF-18 never in voice beyond last 4), every `…_runs_list`, `workflows_close_packs_csv`, `workflows_*_scan`, the `…_list` routes of proposals. Approve / reject stay internal approvals routes; the Flow review card and the Office approvals screen offer them to a person who can decide (§14.6). Each child edits only its own entries and regenerates the catalog in its branch; the parent re-runs regeneration on the merged tip.

### 16.15 Rust module paths, UI, and ownership

Module paths (layers per K21, created as needed):
- `src/integrations/entities/` (Y1 routes, service, repo), `src/integrations/group_runs.rs` (Y4 helpers: `start`, `add_source`, `finish_source`, `finish`) — V1a.
- `src/integrations/parties/` (Y2, suggestion SQL, scan) — V1b. `src/integrations/group_accounts/` (Y5) — V2b. `src/integrations/masking.rs` (Y7) — V2c. `src/workflows/fanout.rs` (Y6 helpers) — V3b.
- `src/workflows/wf09_ic_recon/`, `wf10_in_transit/`, `wf11_customer_view/`, `wf12_close_pack/`, `wf13_ic_bill/`, `wf14_vendor_dedupe/`, `wf15_item_onboard/`, `wf16_ic_order/`, `wf17_credit_exposure/`, `wf18_bank_change/`, `wf19_access_review/`, `wf20_group_ar/`, `wf21_fx_rates/`, `wf22_return/` — one per child.
- Provider reads/writes for a workflow live in that workflow's folder (`read.rs`, `fake_<provider>.rs` cfg(test)) calling the provider clients; new provider client methods go in `providers/<p>/` files named after the workflow (`providers/odoo/wf09.rs`), so two children never edit one provider file.
- Office pages (`apps/office/app/(app)/…`): `settings/integrations/entities` (V1a), `integrations/intercompany` (V1a), `customers/group/[party]` (V1b), `integrations/in-transit` (V2a), `finance/group-close` (V2b), `integrations/vendors` (V2c), `integrations/credit` (V2d), `integrations/ic-bills` (V3a), `integrations/items` (V3b), `integrations/bank-changes` (V3c), `integrations/access` (V3d), `integrations/ic-orders` (V4a), `finance/group-receivables` (V4b), `integrations/fx-rates` (V4c), `integrations/returns` (V5). Shared components `packages/ui/src/components/group/<file>.tsx` (V1a creates the folder with `entity-age.tsx` for "data as of" per entity; each child adds only its own files). Playwright spec names as in the plan §4 (`wf09-intercompany.spec.ts` …).

**Ownership (so parallel children never collide)**
| file / area | owner | others |
|---|---|---|
| migration in §16.2 | that child only | — |
| `review_cases` alteration (anchor, `entity_id`, `group_run_id`) and wave-1 `pair_id!` overrides on it | **V1a** | later children only OR their reasons/keys |
| `group_runs` / `group_run_sources` tables + `integrations/group_runs.rs` | **V1a** | V1b and later OR `group_runs.workflow_key` only |
| `group_parties`, `group_party_links`, `integrations/parties/**` | **V1b** | V2c (vendor + bank-hash basis), V3b (item links after verify), V3d (person) add one suggestion arm each in `parties/scan.rs` |
| `group_accounts`, `group_account_maps`, `integrations/group_accounts/**` | V2b | — |
| `group_hash_salts`, `vendor_bank_snapshots`, `integrations/masking.rs` | V2c | V3c reads only |
| WF-08 dispatch credit line (`workflows/wf08_dispatch/{dto,mod}.rs` one field + one call) | V2d | — |
| Y6 shared-table changes (`workflow_executions`, `approval_requests`, recovery target resolver, `modules/approvals/repo.rs::insert_execution` call sites) and `workflows/fanout.rs` | **V3b** | V5 ORs `approval_requests_pair_required` and uses `fanout.rs` |
| `integration_mappings.entity` += `account` | V3a | V4a reads |
| `src/workflows/dispatch.rs` | each write child adds its own arm | parent merges |
| `src/jobs/kinds.rs` (`KINDS`, `SCHEDULES`, `dispatch` arms) | each child adds only its own kinds | parent merges; `SCHEDULES` length set on the merged tip |
| `src/workflows/mod.rs`, `src/integrations/mod.rs`, `src/openapi.rs`, `tests/api/main.rs` | each child adds its own lines | parent merges |
| `apps/office/lib/voice/operation-policy.json` + generated catalog | each child its own entries | parent regenerates on merged tip |
| `apps/api/openapi.json`, `packages/api-client/src/generated/**` | regenerated in each branch | parent regenerates on merged tip, never hand-merges |
| Office nav, shared approvals screen cards (B3-Q8 style) | each child its own entry / card file | parent merges |
| `docs/integrations/README.md` gate rows W2-L1..L14 | V0b creates; V6 marks passed | — |
| `modules/permissions/catalog.rs`, `tests/api/permissions.rs` | **nobody** (no new keys, D-W02) | — |
| `docs/integrations/contracts.md` | parent | children propose changes in their plan |

### 16.16 Parent defaults taken (plan silent or in conflict)

| # | item | choice | reason |
|---|---|---|---|
| W-1 | Section number | §16 (plan §6 said §13, already taken) | §13–§15 exist; WAVE2-PLAN §6 corrected |
| W-2 | Path form `/workspace/{ws}` and `GET\|PUT` in the plan | `/workspace/{workspace}` with resource-named params; `GET` + `POST` full replace | R-1, R-2 (K9) |
| W-3 | Which lists each key widens | only where used (§16.1); read-only workflows do not widen approval or execution lists, so plan §4.1's "widen pairs, policies, requests, executions" for WF-09 is dropped | nothing reads or writes those rows for a read-only workflow; lists stay meaningful |
| W-4 | Union-list merge conflicts | WF-08 OR-widening with previous definition in the comment, per child | merge order free (§14.1 precedent); plan §6 expected manual unions |
| W-5 | Reserved migration timestamps | §16.2 table | plan names files without stamps; parallel children must not collide |
| W-6 | Cases without a pair | `review_cases.pair_id` nullable + `group_run_id` / `entity_id`, exactly one anchor (CHECK), by V1a | wave-2 cases span entities, not pairs; §12.8 avoided nullable types, so wave-1 queries keep `pair_id!` |
| W-7 | Approvals without a pair | WF-13/16 use `integration_pairs` (WF-01 shape, plan "WF-01 shape exactly"); only WF-15/22 need `pair_id` NULL, done by V3b with a named CHECK | keeps WF-13 independent of Y6; pair mappings reused |
| W-8 | One approval → N executions key | `target_entity_id` + `target_step` with `UNIQUE NULLS NOT DISTINCT` | WF-22 may write twice to one entity's ERP; wave-1 rows unchanged (both NULL) |
| W-9 | Approval threshold for proposals | `integration.approve`, no policy (WF-06 D-64, WF-08) | plan names no policy for wave 2 |
| W-10 | Odoo bill target before W2-L5 | submit → 422 `gate_not_passed`; proposal shown for manual keying | plan "propose + hand-off"; §14 precedent |
| W-11 | Gate check | `wf07_custom::library::passed` against the README gate table | one passed-gates list already pinned to README by a test |
| W-12 | Submit confirmation | body repeats target entity and amount (or target set); mismatch → 409 `proposal_state_changed` | voice `confirmationFields` need body fields (no path-param precedent) |
| W-13 | WF-11 view route | `POST …/customer-view/runs` + `GET …/runs/{group_run}` instead of `GET …/customer-view/{party}` | a GET must not start reads; same pattern as every other read workflow |
| W-14 | Run de-duplication | `group_runs.params_hash` unique while running; second request gets the running run | B1.2-H precedent |
| W-15 | Group run status rule | succeeded / partial / failed from sources (§16.4); each source's reason shown | plan "each entity's data age" |
| W-16 | Party creation | the scan creates a party only for key groups spanning ≥ 2 entities; people create manual parties and links (`confirmed`, `match_basis 'manual'`) | plan lists `manual` basis but no route |
| W-17 | Link decide permission | `integration.reconcile` | a link is a matching decision, like a case |
| W-18 | Cases for WF-12, WF-17 | none | their §4 sections define lists and a dispatch credit line, not cases (plan §2.1 table lists them loosely) |
| W-19 | WF-18 four eyes | callback table + `accept` needs a `confirmed` callback by another user | plan "recorded callback … by a second person"; decisions table unchanged |
| W-20 | WF-18 / WF-19 case visibility | reconcile / manage | plan "`integration.reconcile` to view" (WF-18); D-W17 |
| W-21 | Y7 salt home | `group_hash_salts`, sealed with `CredentialKey` path `group:bank_hash_salt` | `PATHS` is a pinned list (O-1); an unsealed salt makes bank numbers guessable from a DB copy |
| W-22 | Extra snapshot kinds | `tb_line` (ERPNext TB report rows), `invoice_line` (WF-13 lines); WF-10 reuses `delivery_move` | plan Y3 list has no row for these |
| W-23 | WF-13 line accounts | pair mapping entity `account` (source revenue → target expense) | plan "accounts via counterparty config" covers only the partner and payable account |
| W-24 | Zoho / Odoo SO handles | Zoho `salesorder_number` via `ignore_auto_number_generation` (ZW7), Zoho bill `reference_number`, Odoo `client_order_ref` | UNVERIFIED; G6, G8, W2-L8, W2-L11 decide |
| W-25 | Proposal failure state | `failed` for WF-13/16, `failed` + `partially_done` for WF-15/22 | B3-Q1 precedent; plan lists `partially_done` |
| W-26 | WF-22 second write timing | credit execution created when the receipt execution succeeds, not at approve | a `queued` execution would be picked up by the tick backstop early |
| W-27 | Scheduled runs | WF-10 daily 05:00, WF-14 daily 03:00, WF-18 daily 04:00, party scan 02:00, WF-13/16 scans every 15 min; WF-09, 11, 12, 17, 19, 20, 21 on demand | plan "nightly" (WF-14), "every snapshot" (WF-18), "past the window" (WF-10) |
| W-28 | Group read concurrency | `concurrency_key = "group:<workspace_id>"` for heavy runs; WF-11 / WF-17 none | protects customer ERPs; voice answers stay fast |
| W-29 | WF-20 ageing buckets | 0-30, 31-60, 61-90, 91+ days vs `as_of`, from `doc_date` when no due date | plan names buckets, not bounds |
| W-30 | Approve / reject by voice | stay internal; voice reads the proposal and opens the review card | §14.6 precedent; plan §4.5 voice example becomes "open the review card" |
| W-31 | Item and return creates by voice | `create` tools save a Sayla draft (write, confirmation); submit is a second confirmed tool | two steps keep the approval request explicit |
