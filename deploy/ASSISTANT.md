# Office assistant deployment

The assistant ships disabled in both environments. Production provisioning, provider configuration and deployment need their own review. The commands below are operator instructions; local deployment tests use stubs.

Use each environment's own ElevenLabs agent, credentials and database login. The API owns business rules, approvals and the action ledger. Office uses a restricted PostgreSQL login for task checkpoints. Neither service runs a Node worker or an internal resume endpoint.

## Secrets and role setup

Keep `deploy/<environment>/secrets/` at mode `700`. Place these files inside it:

| File | Consumer | Contents |
| --- | --- | --- |
| `elevenlabs_api_key` | API and Office | Same environment-specific provider key; API uses it for cleanup |
| `elevenlabs_webhook_secret` | Office only | HMAC signing secret from this environment's ElevenLabs transcription webhook, at least 16 characters |
| `assistant_bridge_secret` | API and Office | Same random bridge signing secret |
| `assistant_checkpoint_password` | Operator helper only | Password for `assistant_checkpoint_<environment>` |
| `assistant_checkpoint_url` | Office only | PostgreSQL URL for that restricted login, host `db`, database `genesy` |
| `langsmith_api_key` | Office only | Optional tracing key; use an empty file while tracing is off |

Mounted files use mode `444`, matching existing secret files: containers run as different non-root users, and the mode `700` parent directory prevents other host users from reading them. Keep the unmounted `assistant_checkpoint_password` at mode `600`. Percent-encode the password when constructing the URL. Never use the API's administrator URL as the checkpoint URL.

Provision `elevenlabs_webhook_secret` before running the new release's Compose pull, migration or startup commands. Both assistant overlays require this file, including when `ASSISTANT_ENABLED=false` leaves the overlay mounted for cleanup. Copy the provider's webhook signing secret through a private channel; do not generate an unrelated local value or set the plaintext `ELEVENLABS_WEBHOOK_SECRET` alongside its mounted file. The API, Flow and browser receive no webhook secret.

Configure separate ElevenLabs transcription webhooks for each environment: staging uses `https://staging-office.genesy.app/api/voice/history-webhook`; production uses `https://office.genesy.app/api/voice/history-webhook`. Bind each environment's own agent to its webhook and matching signing secret. Enable HMAC authentication, JSON `post_call_transcription` delivery, retries and `exclude_transcript: false`; leave audio delivery and recording disabled. Verify the provider's settings after saving. The provider must be able to reach the callback through the environment's ingress rules. Before accepting the release, prove a complete native transcript commits to the same environment and a duplicate receipt causes no duplicate dialogue or business action. History has no separate rollout switch; use overall assistant admission to pause new sessions if this check fails.

With the database running and `ASSISTANT_ENABLED=false`, bootstrap the role before the release migration:

```bash
bash deploy/assistant-role.sh production bootstrap
```

Use `staging` for staging. The helper reads the password from its file and sends SQL through stdin. It creates `assistant_checkpoint_runtime` as a NOLOGIN group and grants it to one environment login; it never resets another environment's password. Repeating the command is safe. SQLx migrations own schema creation and DDL. The pinned checkpointer is `@langchain/langgraph-checkpoint-postgres@1.1.2`, schema `assistant_checkpoint`, migration version `5`; runtime code must never call `.setup()`.

After applying migrations through the normal reviewed release, verify grants:

```bash
bash deploy/assistant-role.sh production verify
```

Verification requires checkpoint DML, read-only checkpoint migration metadata, and denies business-table access and persistent DDL. A failure leaves the assistant disabled. Provisioning after migrations also works: `bootstrap` grants the existing checkpoint tables before verification.

Each environment login has `CONNECTION LIMIT 10`: two overlapping Office instances during a blue/green release, each with one process-wide pool of four connections and one separate readiness connection. At most two graph writers may hold advisory-lock connections per instance, leaving two pool slots for checkpoint reads and writes. Budget these ten connections per environment alongside the existing Rust pools and PostgreSQL administrator reserve. Additional Office replicas require a reviewed capacity change; do not create a pool per route bundle. Re-run `bootstrap` for an existing role before enabling this release; `verify` rejects the old four-connection limit.

Local disposable databases can run `assistant-role.sql` with psql variables `checkpoint_role=assistant_checkpoint_local` and `checkpoint_mode=identities|bootstrap|verify`. `identities` creates role identities and membership without a password or table grants. Set the local login password separately through a private connection before runtime use.

## Enable and verify

`assistant-agent.template.json` records a sanitized, read-only development agent snapshot. `assistant-validation.json` pins its observed provider version and SHA256 digest. Neither file is loaded by Office or grants access: the Rust API and generated operation policy remain authoritative, and readiness checks the actual provider configuration. The snapshot contains the shared prompt, native model/fallback chain, five client tool definitions, English/Dutch/Swahili settings, file limits, privacy settings and override/auth flags. It omits environment agent/tool/voice IDs, origins, private URLs, knowledge bases, webhooks and credentials.

For a new environment, configure the voice, origins, call limits and signed-session bindings in the dashboard; `deploy/assistant-agent.sh <env> --apply` creates and attaches any template client tool the agent lacks. Keep the native planner and shared tools; do not replace them with a custom LLM or a webhook executor.

### Publishing the template

`deploy/assistant-agent.sh` is the only script that changes a provider agent. It governs every field under the template's `configuration` (except `platform_settings.auth.require_origin_header`), plus every field of the template's `clientTools`, matched by name among the agent's `prompt.tool_ids`. A template tool the agent lacks (for example `open_flow_view`, P4) shows in the dry run as `tool <name>: create + attach`; `--apply` creates it for that agent alone (a new tool per environment, never shared between Development, Staging and Production), appends its id to `prompt.tool_ids` without touching the others, reads it back and records the name under `applied.<env>.createdTools`. Otherwise it never sends the voice, tool IDs, origins/allowlist, call limits (Development's daily limit stays 150) or the agent name. It never prints the key or IDs; long text such as the prompt shows as length and hash.

1. Dry run (GET only), then review the printed `field: old → new` lines:

   ```bash
   bash deploy/assistant-agent.sh development
   ```

   For Staging and Production, run from the laptop checkout so the record lands in the repo, not in the VPS checkout; the key and agent ID come over ssh through file descriptors, never argv or the screen:

   ```bash
   ASSISTANT_AGENT_KEY_FILE=<(ssh genesy cat /srv/genesy-staging/deploy/staging/secrets/elevenlabs_api_key) ASSISTANT_AGENT_ENV_FILE=<(ssh genesy grep '^ELEVENLABS_AGENT_ID=' /srv/genesy-staging/deploy/staging/.env.staging) bash deploy/assistant-agent.sh staging
   ```

   Production is the same with `/srv/genesy-prod/deploy/production/…`, `.env.production` and `production`. On the VPS itself the defaults read `deploy/<env>/secrets/elevenlabs_api_key` and `deploy/<env>/.env.<env>` under `/srv/genesy-<staging|prod>`; use that for dry runs only.
2. Apply in order Development → Staging → Production, each with the same command plus `--apply`. It PATCHes only the changed governed fields, reads back, and fails non-zero if a governed field still differs or if the voice, tool IDs, origins, `require_origin_header`, call limits or name changed (the provider does not document whether a partial update keeps unsent fields; this read-back is the guard). Other fields that moved, such as server-filled defaults, print as warnings.
3. Production `--apply` needs `ASSISTANT_AGENT_CONFIRM=production` on every run. A change to a tool used by other agents prints a `SHARED TOOL` banner and needs the same confirmation, even from Staging: `execute_genesy_tool` is shared by Production and Staging, so changing it from either changes both. Development has its own copy.
4. On success it writes `provider.applied.<env>` (version, previous version, governed-field digest, template digest) and the legacy `versionId`/`stagingVersionId`/`productionVersionId` into `assistant-validation.json`, and narrows `pendingGates.agentTemplateAhead` to the environments still behind (removed once all three match). Commit that file. Re-running is a no-op that re-records.

Staging publishing is a follow-up to `deploy.sh staging <sha>`, not part of it: the provider change is independent of the image, may touch the shared tool, and its record belongs in the repo. Tests: `bash deploy/assistant-agent-publish.test.sh` (fake provider on 127.0.0.1; no live calls).

For Staging or Production, supply `ASSISTANT_AGENT_WEBHOOK_ID` to bind the existing workspace webhook during the same reviewed publication. Store its ID privately per environment; keep IDs out of the template and repository. For example, with local private credential files:

```bash
ASSISTANT_AGENT_WEBHOOK_ID="$(cat /absolute/private/staging-webhook-id)" \
ASSISTANT_AGENT_KEY_FILE=/absolute/private/staging-provider-key \
ASSISTANT_AGENT_ENV_FILE=/absolute/private/staging.env \
  bash deploy/assistant-agent.sh staging
```

Review this dry run, then repeat it with `--apply`. Use Production's own files and `ASSISTANT_AGENT_CONFIRM=production` for its apply. The publisher looks up the selected webhook through the [workspace webhook inventory](https://elevenlabs.io/docs/api-reference/webhooks/list) and requires the exact environment Office HTTPS callback, HMAC authentication and both disabled flags set to false. It refuses an empty, malformed, missing or cross-environment ID before changing the agent. Development does not accept this option.

The runtime binding adds exactly five governed leaves under `platform_settings.workspace_overrides.webhooks`: `post_call_webhook_id`, `events: ["transcript"]`, `transcript_format: "json"`, `exclude_transcript: false` and `send_audio: false`. The delivered event type is `post_call_transcription`. Read-back verifies these fields and the webhook inventory; the diff hides the ID. Evidence records `webhookConfigured: true` and includes these leaves in `governedSha256`; `templateSha256` continues to hash the sanitized source template. Without the option, existing webhook bindings remain outside the governed patch. Configure retries separately on the workspace webhook and prove native delivery/retry against the environment callback; the inventory does not expose retry configuration.

The observed agent disables voice recording and sets retention to zero days with audio/transcript deletion. ElevenLabs documents zero days as immediate deletion; the separate `zero_retention_mode` flag is false, so this snapshot makes no Enterprise Zero Retention Mode claim. See [ElevenLabs privacy settings](https://elevenlabs.io/docs/eleven-agents/customization/privacy). Authentication is enabled; origin requirements and allowlists still need environment review. Verify the offline snapshot with `bash deploy/assistant-agent.test.sh`.

Talk-back and idle settings: the agent's prompt has the four-beat script and the silence check-in, and its turn settings take the turn after 20 s of silence and end the call after 60 s (`turn_timeout` 20, `silence_end_call_timeout` 60). The template also records `force_pre_tool_speech: true` on `execute_genesy_tool`, so the agent always speaks before running a business tool. That flag lives on the client tool itself, and one `execute_genesy_tool` tool is shared by the Production, Staging and Development agents. Flipping it changes all three at once. The Development agent uses its own copy of `execute_genesy_tool`, with the same name, description and schema and the flag on. The shared tool used by Production and Staging was switched to force pre-tool speech on 2026-11-08, with the owner's explicit approval, and a read-only re-fetch confirmed it. Staging has these prompt and turn settings since 2026-11-08 (version `agtvrsn_3701m6wsz4ybfyqtqgp25d3n5yjx`). Production has them too since 2026-11-08 (version `agtvrsn_0401m6wvyhz4f80sgpf0vwt57c33`). For a new environment, set Agent settings → Conversational behavior → "Take turn after silence" 20 s and "End conversation after silence" 60 s, publish, and compare the prompt with this template.

Template ahead of the live agents (2026-11-08, not applied yet): the conversation limit goes from 600 s to 1800 s, "End conversation after silence" from 60 s to 180 s, and `execute_genesy_tool` no longer forces pre-tool speech. Instead the prompt acknowledges once per user turn, before its first tool call, and stays quiet between tool calls (Office shows progress on screen). Long tool chains then finish instead of hitting the 10-minute limit or the silence hang-up. These reach Development, Staging and Production only through `deploy/assistant-agent.sh --apply` (see "Publishing the template"), which reads each agent back and records the new versions in `assistant-validation.json`. The pre-tool flag is on the shared tool, so it changes Production and Staging together. The prompt also ends with a "Pacing and language" block: the narration and the answer use the language of the current user message, and each sentence is said once.

Natural talk-back and greeting (2026-11-12, published to Development, Staging and Production the same day; Office greeting flag passed through compose, default off): the talk-back beats are style guidance with example lines the agent must not repeat word for word, instead of fixed phrases; every approval rule is unchanged. The template now allows the `first_message` override, and its own first message is a short neutral fallback. Office's varied greeting (time of day in the workspace time zone, the member's first name, a count of things needing attention, a different phrasing from that member's last session) is sent only when `ASSISTANT_GREETING_OVERRIDE=on`. ElevenLabs refuses a conversation whose override the agent does not allow, so per environment: first publish the template with `deploy/assistant-agent.sh --apply`, confirm the read-back shows `first_message: true`, then set `ASSISTANT_GREETING_OVERRIDE=on` for that environment's Office and restart it. To roll back, set the flag off first, then publish the earlier template.

Integration checks by voice (2026-11-30, template pending publication): WF-02 matching, WF-03 sync problems and WF-04 stock checks became catalog tools (reads, plus `review_cases_decide`, `workflows_incidents_verify` and `workflows_incidents_resolve` as review cards on the same routes, permissions and four-eyes rule as Office). The graph, tools and saver are unchanged; tool guidance lives in the OpenAPI field descriptions. The prompt gains one sentence: Odoo and NetSuite checks are verified against documented contracts, so the agent never claims a live integration and says what a check found and as of when. `assistant-validation.json` records the new template digest as pending; publish with `deploy/assistant-agent.sh` Development → Staging → Production.

### Guides and retrieval

Office answers `discover_genesy_tools` queries of the form `help: <question>` or `help: <static topic ID>`. The server checks catalog permissions, screen rights and separate Field memberships before returning steps, a static link and any permitted read. The model can use `ask_flow_source` and `ask_flow_topic` to interpret a contextual request. Neither value grants access. `ask_flow_questions` can collect missing inputs but cannot approve a change. Set `ASSISTANT_SUPPORT_EMAIL` on both the Office and Flow servers to override the default `romeo@cotit.eu`. Only one plain email address is accepted.

Maintain the registry in `packages/voice/src/lib/help.ts` and the reviewed English, Dutch and Swahili guides and module assignments in `packages/i18n/messages/voice/help/`. The Office help test compares static routes with destinations and named exclusions. Dynamic record pages require authorized lookups. When adding a page, supply a tested guide or document its exclusion in that test.

The publisher builds 21 documents from seven modules and three languages. Shared search material contains approved module summaries, stable guide IDs, question variants and an explicit allowlist of public answers. The publisher enables semantic search through the agent’s knowledge base tool and retains other search strategies. Protected setup steps, account data, live results and support addresses stay out of the index. The agent must still call Office for authorization and current data. Review the [ElevenLabs RAG limits](https://elevenlabs.io/docs/eleven-agents/customization/knowledge-base/rag), including the 500-byte minimum and workspace quota, before publication.

The default dry run reads the [document inventory](https://elevenlabs.io/docs/api-reference/knowledge-base/list), compares stored content and checks index status. Only `--apply` creates missing text documents, [starts multilingual indexing](https://elevenlabs.io/docs/api-reference/knowledge-base/compute-rag-index) and polls readiness for up to three minutes. A failed or incomplete index prevents the agent update. Resolve the reported problem, review the dry run and retry. Documents are named by module, language and content SHA256. Reserve the `Sayla-guides-` prefix for this publisher. It replaces managed bindings, preserves other bindings, checks the resulting agent configuration and records only the document count and aggregate digest in validation evidence. The provider can retain detached documents and charge for their storage.

For a guide rollback, republish the previously reviewed guide files through the same dry-run and apply procedure. For emergency detachment, set `ASSISTANT_AGENT_KNOWLEDGE=detach` for both runs. This removes managed guide bindings without deleting documents, disables retrieval when no other bindings remain and keeps the knowledge gate pending. This is still a full template publication, so review other pending changes first. Rerun normally to reattach. The template and knowledge gates remain pending until all three environments read back the intended versions.

The validation record remains **pending**. Local standalone packaging and disposable PostgreSQL restore checks passed. Public image fetching recovered; a preliminary Linux build and two-instance 384/512 MiB upload/read/admission-restart checks passed. That image predates final batch and money-review changes. Final source, checkpoint-pool saturation and postcommit acknowledgement fault checks remain required. Final acceptance must pin the release commit, image digest and provider version together and complete container load, real-stack and paid multilingual checks before enablement.

Set `ELEVENLABS_AGENT_ID` and `ASSISTANT_WORKSPACE_ALLOWLIST` in the environment file. The allowlist contains one through 100 comma-separated workspace UUIDs; an empty, malformed or wildcard list fails closed. Every new session, upload, tool preparation, secure handoff and confirmation checks the authenticated workspace. Batch controllers recheck admission before each later step. Removing a workspace preserves authenticated status, cancellation and cleanup. This limits initial rollout without dropping any capability inside an admitted workspace. Keep `LANGSMITH_TRACING=false` unless tracing is required; inputs and outputs remain hidden, and callback work is awaited. After the existing repository checks, queued safety regressions, packaging and runtime readiness pass, use the normal reviewed deploy command for the admitted workspace. The user's later scope correction defers exhaustive model/capability benchmarking and extended load experiments; those results must remain unverified. Physical-device checks belong to the user after deployment.

The assistant overlay supplies runtime secret files; credentials never enter Docker build args. Once `elevenlabs_api_key` exists, the overlay remains selected while paused so Rust cleanup can finish. An installation that has never run the assistant release can still omit the overlay while disabled. Enabled deployments verify role privileges after migrations, then require Office's `/api/voice/readiness` to return exactly `200` from inside its container. This check makes no paid vendor request. Office's Docker `/healthz` probe also requires exactly `200`; a `404` fails.

Stage with the same 384 MiB Office limit used in staging and the 512 MiB production ceiling. Before wider enablement, check concurrent bounded uploads, task requests and shutdown during an active request; confirm no OOM restart, no lost checkpoint acknowledgment and no duplicate business action. Readiness alone does not prove these load properties.

## Monitoring failed requests

Every voice request that fails carries labels on its LangSmith trace (project from `LANGSMITH_PROJECT`, default `genesy-office-assistant`). Inputs, outputs and record data stay hidden. Filter runs by metadata:

- `failure_reason`: `invalid`, `forbidden`, `missing`, `conflict`, `expired`, `size`, `format`, `busy`, `unverified`, `unavailable` or `unsupported`.
- `failure_category`: `user_fixable` (a refusal the user can correct), `platform_error` (`unverified`/`unavailable`: worth a bug check) or `out_of_scope_candidate` (`unsupported`).
- `http_status`: the backend status, when there was one.
- `unsupported_query`: only on `unsupported`, the agent's short phrase for what was asked (at most 120 characters), e.g. "book a delivery truck for Friday". The agent sends it as `discover_genesy_tools` query `unsupported: <request>` when no Sayla tool fits. Review these to decide whether it is a gap Sayla should cover or outside its scope.

The agent explains each failure to the user in one plain sentence from the result's `reason`, `message` and `fields`; the Office chat shows the matching localized `requestErrors` text. After a completed create or update of an order, invoice, product or lot, the result carries `links` (record number or name and its Office page); the chat shows them as links that open in a new tab, and the agent hears only the record names.

## Rollback and recovery

First set `ASSISTANT_ENABLED=false`. Restart the affected services through the reviewed deployment procedure to stop new sessions. Keep provider cleanup credentials until all outstanding remote deletion attempts finish. Preserve ledgers and checkpoints. Existing native invoice delivery jobs continue while assistant admission is disabled, so retain the Rust invoice worker and its mail/PDF configuration too.

For the conversation continuity migration `20261113121048`, pause admission on the new binaries and fix forward. Keep the new Office webhook and Rust ingestion, retention and deletion workers running with their secret files. Older binaries cannot archive or purge the new dialogue correctly, so this migration remains outside the compatible rollback allowlist. Do not reverse it or restore an older database for routine rollback. A binary rollback needs a separate review of retained history and pending provider sources.

For a schema change consisting entirely of the reviewed additive assistant migrations, use:

```bash
bash deploy/deploy.sh production rollback --compatible-assistant
```

The first assistant release freezes nine migration checksums in `assistant-compatibility.json`: `20261106184342` checkpoints, `20261106184359` actions, `20261106185501` upload limits, `20261106190652` upload metadata, `20261106192623` approval events, `20261106200256` review facts, `20261106204413` invoice delivery, `20261106210133` delivery indexes and `20261107000925` reviewed batches. Never edit these applied files. A new migration needs its own reviewed checksum entry; no filename pattern automatically approves it. Reviewed since: `20261110120000` assistant gap demand (Phase 5; `CREATE FUNCTION` only, no table, index or data change, so an older assistant binary runs unchanged).

This explicit path requires the assistant to be disabled. It compares every newer applied SQLx migration with the committed SHA384 allowlist, verifies checkpointer schema version `5`, and checks graph `office-assistant-v1` / workflow `2` / saver `1.1.2` / invoice delivery protocol `1` / batch protocol `1`. Both the running release and rollback target must declare the same fingerprint and contain the invoice delivery module and both worker dispatch paths, batch controller admission and batch cleanup. These checks also run when the schema version is unchanged. It records that fingerprint in deployment state. Unlisted migrations, checksum changes, a different fingerprint, missing worker support or incomplete evidence stop rollback before changing the running version. No business database restore occurs on this path.

The first assistant release cannot use compatible rollback to a pre-assistant or unversioned release: those APIs cannot finish the new durable invoice jobs. Pause admission and deploy a reviewed fix that retains worker support. Keep ordinary unchanged-schema rollback limited to reviewed worker-capable revisions as well.

Assistant releases require `--compatible-assistant` even when the schema is unchanged. Ordinary rollback remains available for releases without the assistant fingerprint. `--restore-db` remains disaster recovery: it replaces the whole database and loses writes since the selected dump. Do not use it for routine assistant rollback.

Reinstall the ops kit after deploying these scripts so restore drills use its root-owned copy of the role SQL. Both restore paths create role identities before restoring ACLs, then verify checkpoint privileges when that schema exists. Fresh disaster-recovery clusters still need private login passwords and runtime secret files; `pg_dump` contains neither role passwords nor cluster-wide role definitions. Reauthorize users before resuming any retained task.

## Flow and Office usage controls

Apply migration `20261215165420_assistant_usage_limits` and deploy the API before Office. Provision the restricted runtime login with `deploy/assistant-role.sql`. Missing verified identity or unavailable quota storage stops new work. Roll back Office before removing the function. Run `apps/api/scripts/test-assistant-usage.sql` on a disposable migrated database.

Both apps share fixed UTC windows. New sessions, tool requests and approval attempts count toward both request limits. A write proposal and its approval count separately. Status checks and cancellation remain available. Reservations precede dispatch and count even if later work fails. HTTP 429 includes Retry-After in seconds.

| Environment variable | Default | Scope |
| --- | ---: | --- |
| ASSISTANT_MEMBER_PER_MINUTE | 30 | Member in one workspace |
| ASSISTANT_WORKSPACE_PER_MINUTE | 300 | Workspace |
| ASSISTANT_WRITES_PER_MINUTE | 20 | Member in one workspace |
| ASSISTANT_DAILY_SESSIONS | 100 | Workspace |
| ASSISTANT_MONTHLY_SESSIONS | 1500 | Workspace |

These are starting limits without usage history. Session counts do not cap minutes or monetary spend. The counter table holds hashed subjects and window counts. Hiding the transcript leaves chat retention unchanged. Muting replies only controls playback.

Speech can confirm only the operations reviewed in `canApproveByVoice`, with a session-bound challenge. Every batch item must qualify. Financial posting and tax verification require on-screen review. High-risk assistant approvals, including mixed batches, also require an original login within 15 minutes. A new Flow browser token does not renew that window. If blocked, cancel the review and sign out, sign back in, then prepare a fresh review. This check does not add MFA or change the authorization policy on native forms. Keep credentials in Office. Before rollout, verify provider limits, retention, microphone teardown, and real calls in English, Dutch and Swahili. The Development voice is Talia. Publication preserves each environment’s voice selection.
