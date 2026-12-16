# Surveys and vouchers

An admin authors a survey. A farmer answers it once per household and receives a single-use voucher for a fixed cash incentive, paid face to face at the office. A voucher is not a payment instrument: no balance, no transfer. Code: `src/modules/farm_surveys/`, `src/modules/farm_vouchers/`, migration `farm_surveys`.

Money is always `{minor, currency, decimals, currency_id}`: integer minor units of a workspace currency. TZS 10,000.00 at 2 decimals is `minor: 1000000`. Every total is summed in the database as `bigint`.

## Authoring (`/v1/workspace/{workspace}/farm/surveys`)

Only a farm **admin** authors: `POST /surveys`, `PATCH /surveys/{survey}`, and `POST`, `PUT` or `DELETE` on `/surveys/{survey}/questions[/{question}]`. ops and officers get `403`.

Every survey starts at `revision: 1`. Send the revision you loaded as `?revision=N` on every existing survey or question write, including publish, close, copy, delete and reorder. Each successful edit increments the revision once. A stale write returns 409. Reload and review the changes before retrying.

- Admins set the maximum per household with `PUT /surveys/incentive-caps/{currency}` and `{"max_minor": …, "expected_minor": …}`. Omit the expected value on first configuration. A conflicting change returns 409. Each workspace and currency has its own limit, with no default. Existing live surveys keep their rewards.
- `POST /surveys/{survey}/swap-questions` takes `first` and `second` question UUIDs. The positions change together. Removing, editing or moving a source cannot invalidate a dependent question.
- `POST /surveys/{survey}/copy` creates a new draft with its own question IDs, remapped conditions, no responses and no closing date. `DELETE /surveys/{survey}` hides a draft and never removes a published survey.

| Survey field | Rule |
|---|---|
| `id` | create only, optional client-made UUID. A retry with an id this workspace already has answers `200` with the stored survey (the body is not compared); an id used by another workspace is `409 This id is already in use.`; new is `201`. PATCH ignores it. |
| `title_en` | required, ≤ 200 |
| `starter_questions` | Optional on create only. Submit 1–1000 question bodies in order, with positions from 1. The draft and its questions are saved together at revision 1. Add conditions once question IDs exist. |
| `title_sw`, `description_en`, `description_sw` | optional |
| `reward_minor` | required integer > 0 |
| `currency_id` | required, a currency of this workspace |
| `village_id` | optional; null = every village |
| `max_households` | optional cap on answering households |
| `audit_percent` | 0–100, default 15: share of vouchers held for an ops audit |
| `closes_at` | optional future RFC 3339 time |

Questions have `position`, `kind` (`single_choice`, `multi_choice`, `number`, `text`, `yes_no`, `date`, `location`, `photo`), `prompt_en`, `prompt_sw`, `required` (default true) and, for choice kinds, `options [{value, label_en, label_sw}]`.

A photo is always optional. An optional `show_if: {question_id, value}` condition can reference an earlier question. Use an option value for single or multiple choice and `yes` or `no` for yes/no. Edits and publication reject invalid references. Option values and English labels must be nonblank. Values and displayed labels must be unique in each language, ignoring case and outside whitespace. Hidden answers are ignored, including nested follow-ups.

- **Status** moves `draft → live → closed` only (`POST /surveys/{survey}/publish`, `/close`). A closed survey never reopens.
- **Publishing** checks that the survey has a question, that every choice question has two or more options, that every option has a value and an English label, and that the closing date is in the future. Publication requires a configured `incentive_cap_minor` at least as large as the reward. Drafts expose `publish_blockers` for the checklist. Publication stamps `published_by` and `published_at`.
- **Frozen once live.** Edits get `a live survey cannot be edited`; question changes get `questions can only change while the survey is a draft`. A database trigger enforces both, and the status machine too.

**Who sees surveys:** ops and admin see all of them. Everyone else sees live and closed surveys that are for every village or for one of their own; drafts are `404` to them.

Every survey carries `total_minor`: `reward_minor × max_households` in minor units of the reward currency, computed in SQL (`numeric`); null with no household cap, or when the product passes bigint. It also carries `created_by` and `published_by` (`{id, name}` or null) and `summary`: for staff (field officers, ops, admin) the voucher sums of `/results` (`issued`, `redeemed`, `outstanding` as `{count, minor}`, `expired_count`, `void_count`), for farmers `null`.

## Answering

`GET /surveys/eligibility` lists every live or closed survey with `{survey_id, eligible, reason, response_id, voucher_id}`. The reason is the same text a submit would refuse with. The first reason that applies wins:

1. `survey not found` / `this survey is closed`
2. `your account is not linked to a registered farmer`
3. `set your own password before answering surveys` (still on the temporary password)
4. `your household record needs checking by an officer` (not exactly one household)
5. `this survey is not open in your village`
6. `your household has already answered this survey`
7. `your household has not been verified yet`
8. `your household must be verified by a second staff member`
9. `this survey opened before your household was registered`
10. `this survey has reached its limit`

`POST /surveys/{survey}/responses {answers: {<question id>: value}, client_ref}`:

An assigned field officer can submit the same form with `assisted_person_id` and `farmer_consented: true`. The farmer is the respondent and the officer is the recorded actor. The server timestamps the attestation in `assisted_consent_at`. The officer must have a field assignment in that village and cannot assist their own household. The usual household checks and limits apply. The receipt and replays return `code: null` for the officer. A different staff member must redeem the voucher.

Dates use `YYYY-MM-DD`. Locations contain numeric `latitude` and `longitude` within geographic bounds. Photos contain a base64 `jpeg` of up to 300,000 decoded bytes, RFC 3339 `captured_at` and optional `location`. Field re-encodes images locally to remove file metadata. The farmer chooses whether to add GPS. These answers are stored with the survey response and excluded from summary results. The combined JSON request, including base64 encoding, must fit within 2 MiB. Oversized requests return `413` and Field keeps the draft for editing.

- **Answer checks:**
  - `question N is required`
  - `question N: choose one of the listed options` (single choice) / `choose from the listed options` (multi choice)
  - `question N: enter a number` (numbers as numbers or numeric text)
  - `question N: answer in at most 2000 characters`
  - `question N: answer yes or no`
  - `an answer does not match any question in this survey`
- **One transaction:** the survey row is locked so the cap can't race. It writes the response (`farmer_reported`, captured by the farmer or assisting officer), the answers, the voucher and an `issued` event:
  - code: 10 Crockford characters;
  - expiry: 30 days;
  - amount: copied from the survey;
  - `audit_required`: drawn at random with `audit_percent`.
- **Replies:** `201 {response_id, voucher_id, code, amount, expires_at, replayed: false}`.
  - The same `client_ref` again: `200` with the first result and `replayed: true`.
  - Someone else's `client_ref`: `this answer reference belongs to someone else`.
  - The household answers once (`farm_survey_responses_one_per_household`).

`GET /surveys/{survey}/results` is for staff: response count, issued/redeemed/outstanding `{count, minor}`, expired and void counts, a per-option tally, and number summaries. `GET /surveys/{survey}/vouchers` is for ops and admin and has **no codes**.

## Checking and reviewing answers

An assigned officer can use `GET /surveys/eligibility?assisted_person_id={person}` to check a farmer before recording consent. The same household, assignment and independence rules apply at submission. The assisted check returns no response or voucher IDs.

Only the registered respondent can read `GET /surveys/{survey}/responses/{response}`, including answers an officer recorded with consent. It returns the submission time, answers keyed by question ID and any correction reason. It never returns a voucher code. Field fetches these private answers only on demand.

The respondent can file one request using `POST /surveys/{survey}/responses/{response}/correction` with a nonblank `reason` of up to 1,000 characters. An identical retry returns 204. A different reason conflicts. Ops and admin can read requests at `GET /surveys/{survey}/corrections`. Filing a request leaves answers and vouchers unchanged.

## Vouchers

- **`GET /vouchers/mine`**: the household's vouchers **with their codes**. A farmer submitting their own response also receives the code in the receipt. Optional [SMS reminders](farm-logins.md#optional-sms) use a generic, approved message. The API never includes the voucher code in a reminder. The audit flag is not shown. A voided voucher carries `void_reason` (the reason ops gave); it is `null` otherwise.
- **`POST /vouchers/lookup {code}`**: field staff only (`403` otherwise).
  - Case, spaces and dashes don't matter; O reads as 0, I and L as 1, and a `PREFIX:` from a QR code is dropped.
  - Every lookup is logged:
    - a code in the caller's villages writes a `scanned` event;
    - a real code elsewhere answers `found: false` and writes a `refused` event, which only ops see.
  - **At most 30 lookups a minute per account**, unknown codes included, then `429`.
  - The reply shows status, amount, the household and respondent, `needs_ops`, `can_redeem` and `blocked_reason`.
- **`POST /vouchers/find {query}`** accepts a complete respondent name or phone. It shares the scan limit and returns up to ten outstanding unexpired vouchers in scope, newest first. Each match records a scan. Neither phone nor voucher code is returned.
- **Handover after search.** Supply `voucher_id` instead of `code` within ten minutes of that officer's own search. Confirm the matching name and ID type in person. An unchanged retry by the same redeemer returns the original receipt. All other attempts recheck scope and independence under the voucher lock.
- **Audit.** Known-voucher refusals during redemption record actor, time, action and reason. Ops and admin can review these events. Never include codes, phone numbers or ID numbers in event details.
- **`POST /vouchers/redeem {code, id_type, name_confirmed}`**: field staff of the voucher's village (`404` elsewhere). Refusals, in order:
  - `voucher already redeemed on DD Mon YYYY HH:MI by NAME` (Tanzanian time)
  - `this voucher was voided: REASON`
  - `this voucher expired on DD Mon YYYY`
  - `you assisted with this survey, so another staff member must redeem this voucher`
  - `you registered this household, so another staff member must redeem this voucher`
  - `you verified this household, so another staff member must redeem this voucher`
  - `you cannot redeem a voucher for your own household`
  - `the household needs verification before redemption` after a correction. The original registrar, verifier and subsequent correctors and verifiers remain excluded through the household audit history.
  - `this voucher is held for an audit: ops or admin must redeem it in person`
  - then `record which ID document you checked` (`nida`, `voter`, `driving_licence`, `village_letter`: the type only, never a number) and `confirm that the name on the ID matches the household`.

  The voucher row is locked: parallel redeems pay once and write one `redeemed` event. The same officer retrying gets their redemption back with `replayed: true`.
- **`POST /vouchers/{voucher}/void {reason}`**: ops and admin only (`only ops or admin may void a voucher`). The voucher must be unredeemed and a reason is required. Writes a `voided` event.
- **`GET /vouchers/{voucher}/timeline`**: one ordered trail, filtered by who asks:
  - the household sees `answered`, `issued`, `redeemed`, `voided` (with the reason);
  - field staff of the village also see household registration and verification, the survey's publication and scans, but no refusals or audit flags;
  - ops and admin see everything, including refused scans and the respondent's login issues.

  `farm_voucher_events` is append-only, with the actor's name and role as they were at the time.

## Cash reconciliation (ops and admin)

- `GET /redemptions?from=YYYY-MM-DD&to=YYYY-MM-DD`: each redemption on those Tanzanian calendar days, with the officer, village, household, survey, amount and ID type.
- `GET /redemptions/totals?from&to`: per day, officer and currency, `{vouchers, minor}` summed as `bigint`.
