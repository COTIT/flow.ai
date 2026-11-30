# Sayla wave 2: workflows for groups that run several ERPs at once (plan rev 0)

Status: **RESEARCH + PLAN ONLY, waiting for parent and user approval.** No product code. Wave 2 starts only after wave 1 (WF-01..WF-08, Zoho, ERPNext, Office-native, Flow voice) ships. Written 2026-11-30 on branch `claude/wave2-research-9652f1`.

**Inputs**
- Evidence: [research/wave2-sources.md](research/wave2-sources.md) — 91 sourced rows (`F-xx` finance, `M-xx` master data, `O-xx` operations) and an official API-surface check (`A-Q1..A-Q10`).
- Wave 1 plans: [PLAN.md](PLAN.md) (WF-01), [PLAN-WF02-07.md](PLAN-WF02-07.md), [PLAN-ZOHO.md](PLAN-ZOHO.md), [contracts.md](contracts.md) §11–§12; sibling branches read with `git show`: `PLAN-ERPNEXT.md` + `facts/erpnext.md` (`claude/erpnext-e5118b`), `PLAN-WF08-DISPATCH.md` (`claude/dispatch-wf-b2f261`), `PLAN-OFFICE-NATIVE.md` (`claude/control-provider-51a362`); notes `flow-wf-voice-plan.md`, `zoho-zw3-zw4-handover.md`.
- Facts packs: [facts/odoo-19.md](facts/odoo-19.md) (O1..O6), [facts/odoo-19-ops.md](facts/odoo-19-ops.md) (R2-O1..O11, R3-F1..F4, L11/L12 live), [facts/netsuite-rest.md](facts/netsuite-rest.md) (N1..N6), [facts/netsuite-rest-ops.md](facts/netsuite-rest-ops.md) (R2-N1..N11), [facts/zoho-inventory.md](facts/zoho-inventory.md) (§0..§17), `facts/erpnext.md` (§1..§12, sibling branch).
- Code read: `apps/api/src/integrations/{capability.rs, providers/*, mappings/*}`, `apps/api/src/workflows/{executions,recovery/*,wf01..wf05}`, migrations `20261121130000_wf05_reports`, `20261130130000_wf04_stock`, `20261130140000_zoho_provider`, `apps/api/src/modules/{accounting,payables,sales_returns,supply_links,matching,cross_reports}`.

**Rules this plan obeys** (CLAUDE.md, PLAN-WF02-07 header)
- Money is exact: integer cents or Postgres `numeric`. **Every sum, difference, tolerance, ageing bucket, exposure, translation and rounding is SQL.** Rust parses provider numbers as exact decimal text (`serde_json` arbitrary_precision → `rust_decimal`) and binds them; frontends only display.
- One Sayla workspace = one group. All entities of the group are connections **inside that workspace**; nothing in wave 2 crosses workspaces, so no supply link is involved. Every table has `workspace_id` with composite FKs; every route has a cross-workspace refusal test.
- Business rules live in `apps/api`. Shared UI in `packages/ui`. Pre-release: no feature flags.
- Strict TDD; Playwright at desktop + 375px for every screen (no console errors, no failed requests).
- Facts only. A call is **VERIFIED** only when a pack, the official docs check (`A-Qn`) or the code states it. Otherwise it is a facts gap (`G-n`, a docs/source read) or a live gate (`W2-Ln`). Inferences are marked **INFERENCE**.
- Sayla never releases, creates or approves a payment; never edits a bank account; never PATCHes a record another system owns.

---

## 0. Ranked result (one screen)

| Rank | Id | Workflow | Key | Kind | Score /40 |
|---|---|---|---|---|---|
| 1 | WF-09 | Intercompany balance reconciliation (due to / due from) | `wf09_ic_recon` | read + cases | 26 |
| 2 | WF-10 | Intercompany in-transit tracker (shipped by A, not received by B) | `wf10_in_transit` | read + cases | 25 |
| 3 | WF-11 | Customer view across every ERP ("what did we ship and bill to X?") | `wf11_customer_view` | read, voice-first | 25 |
| 4 | WF-12 | Group close pack: trial balances, chart mapping, elimination list | `wf12_close_pack` | read + report | 23 |
| 5 | WF-13 | Intercompany invoice → draft mirror bill in the other ERP | `wf13_ic_bill` | approved write | 22 |
| 6 | WF-14 | Group vendor dedupe + duplicate bill check across entities | `wf14_vendor_dedupe` | read + cases | 22 |
| 7 | WF-15 | New item onboarding into every ERP | `wf15_item_onboard` | approved writes (N targets) | 20 |
| 8 | WF-16 | Intercompany order mirror (buyer PO → seller draft SO) | `wf16_ic_order` | approved write | 19 |
| 9 | WF-17 | Group credit exposure check | `wf17_credit_exposure` | read + gate | 19 |
| 10 | WF-18 | Vendor bank-detail change control | `wf18_bank_change` | read + cases | 19 |
| 11 | WF-19 | Access review across ERPs | `wf19_access_review` | read + cases | 18 |
| 12 | WF-20 | Group receivables: cross-entity cash + one customer statement | `wf20_group_ar` | read + cases | 17 |
| 13 | WF-21 | Exchange-rate consistency across ERPs | `wf21_fx_rates` | read (write = alt) | 17 |
| 14 | WF-22 | Customer return when sale and stock sit in different ERPs | `wf22_return` | approved writes (2 targets) | 14 |

Not ranked (evidence gap or out of scope, §7): landed cost across entities (O-10, O-11: mostly single-ERP), AP payment runs (O-27: one snippet; paying is a non-goal), cycle counts in several systems (no first-hand source), price-list propagation (M-16 snippet only; folded into WF-15 as alt D-W14).

---

## 1. What the evidence says

### 1.1 Recurring pains (counts are source rows in wave2-sources.md, not market statistics)

| Cluster | Rows | Strongest first-hand rows | What people do by hand |
|---|---|---|---|
| One IC deal keyed twice (mirror entries) | 8 | F-02, F-07, F-08, F-09, F-15, O-06 | seller's invoice re-keyed as buyer's bill in another org/ERP; export→import (O-07) |
| Due to / due from mismatches, settlement | 13 | F-13, F-14, F-17 | controllers agree differences by email (F-26); spreadsheets for months (F-23) |
| Consolidation, eliminations, chart mapping outside the ERP | 15 | F-01, F-04, F-05, F-11, F-16, O-22 | export trial balance per entity, Excel macros / 25 tabs (F-20), re-map monthly (O-22) |
| Stock moving between entities on different ERPs | 7 | O-01, O-04, O-05 | CSV export/import or manual adjustment; in-transit invisible (O-01) |
| One customer, many records; service and AR blind across entities | 6 | (mostly vendor) O-15..O-19, M-06 | switch ERPs to answer a customer (O-18); merge ageing each morning (O-15) |
| One vendor, many records; duplicate payments | 7 | (mostly vendor/builder blogs) M-04, M-26 | export vendor lists, match by tax id / bank by hand (M-01..M-05) |
| One item, many part numbers; onboarding per system | 8 | M-07, M-08, M-10, M-11, M-12 | key each item into each system; custom scripts (M-10..M-12) |
| Credit limit cannot span group companies | 4 | M-13, M-14 | split the limit by hand per company (M-13) |
| Bank-detail change fraud at subsidiaries | 3 | M-19 (SEC 8-K), M-21 (peer group) | callback or email per entity; suppliers rarely reply (M-21) |
| Access across many ERPs | 2 | M-22, M-23 | per-system reviews miss cross-system conflicts (M-23) |
| FX differences across entities | 6 | F-06, F-13, F-14, F-18 | residual IC differences after revaluation (F-14, F-19) |
| Returns when sale and stock live apart | 4 | O-09, O-12 | every return entered twice (O-12); double restock risk (O-13) |

**Numbers sources state** (quoted, with type): a Deloitte webcast poll ranked "disparate software systems" first among IC problems at 21.4% (O-24/F-22, trade press, 2016); a Zoho community post: reconciliation "takes 5-7 days each quarter" (F-01, forum feature request; may be illustrative); close "went from 8 days to 17 days" after a third acquired entity on separate books (O-23, consultancy); IC settlement from more than half a day to "a 30-minute process" (F-21, **vendor**); "96%… ERP systems only partially solve intercompany challenges" (F-27, **vendor-sponsored survey**). Sayla's own gains below are stated as steps and hand-offs removed, never as minutes.

### 1.2 What the platforms do and don't give (A-Q1..A-Q10)

| Gap | Why it matters for Sayla |
|---|---|
| Odoo inter-company rules (`account_inter_company_rules`) and Trial Balance (`account_reports`) are **Enterprise-only**; Community shows upgrade toggles (A-Q3, A-Q10) | Odoo CE customers have no mirror bills and no TB report; Sayla builds TB from `account.move.line` in SQL. Enterprise mirror works only *inside one database*; across ERPs nothing exists |
| Odoo external API only on Odoo Online **Custom** plan; self-hosted unaffected; XML-RPC removed in Odoo 22 (A-cross-cutting) | onboarding check; Sayla already uses `/json/2` |
| Zoho Inventory: no inter-org feature, transfer orders only between locations of one org, no chart of accounts, no bank details, no credit limit, no rate history (A-Q2..A-Q10); Zoho **Books** has several of these | GL-based workflows (WF-09, WF-12) see a Zoho entity only through invoices/bills unless a Zoho Books provider is added (D-W01) |
| Zoho list endpoints have no modified-since filter (A-cross-cutting, facts §13) | full sorted scans, bounded by Zoho call budget (PLAN-ZOHO §4) |
| NetSuite intercompany JE / intercompany transfer order are REST records but **OneWorld only** (A-Q3, A-Q4); system notes are search-only; vendor bank details live in a SuiteApp custom record (A-Q2) | NetSuite bank-change control is gated (W2-L9); history comes from Sayla's own snapshots, never from system notes |
| ERPNext has inter-company invoice/JE/delivery-note links, Bank Account + `Version` history, per-company credit limits, Trial Balance via `frappe.desk.query_report.run` (A-Q2..A-Q10) | best-covered platform for wave 2 |

### 1.3 The illustrative group used in every walkthrough (INFERENCE, built from F-11, F-23, O-01, O-22)

"Kilimo Group": **HQ + finance** on NetSuite OneWorld; **manufacturing subsidiary** on Odoo 19 Community; **distribution subsidiary** on Zoho Inventory (books in Zoho Books); **acquired regional entity** on ERPNext; **retail entity** on Sayla Office. Every walkthrough names which of these a person hops between. The shape (parent on NetSuite, acquired child elsewhere) mirrors F-11, O-01, O-22; the names are invented.

---

## 2. What exists, what wave 2 adds once

### 2.1 Reused as is (wave 1)

| Piece | Path / contract | Used by |
|---|---|---|
| Connections, sealed secrets, probes, 4 providers + Office-native port | `integrations/connections/*`, `providers/{odoo,netsuite,zoho}`, ERPNext + Office branches | all |
| Read snapshot X1 `ext_records`, read runs X2 `ext_read_runs`, fetch helpers X7 | contracts §11.2 | all reads |
| Review cases X3 (open once per subject+reason; append-only decisions; `snapshot_stale` 409) | contracts §11.3 | WF-09, 10, 12, 14, 17..21 |
| Incidents + expectations X4 (late/failed writes, verified close) | contracts §11.3, `workflows/recovery/*` | WF-13, 15, 16, 22 |
| Approvals (policies, four-eyes, fingerprint) | `modules/approvals/*` | every write |
| At-most-once executions (W1: write intent before HTTP, reconcile by external id, human grant to retry) | `workflows/executions.rs`, PLAN P-1/P-2 | every write |
| Capability keys + probe | `integrations/capability.rs` | all |
| Mappings (`company, vendor, product, uom, currency, user, location, stock_location`) | `integrations/mappings/*`, migration `20261130130000` | pairs |
| WF-05 reads of `sales_order`, `delivery`, `invoice`, `fulfillment` + join rules | `workflows/wf05_report/*` | WF-10, 11, 17, 20 |
| WF-02 reads of `purchase_order`, `receipt`, `bill` (+ Zoho/ERPNext triads) | `workflows/wf02_match/*` | WF-10, 14, 16 |
| WF-04 stock reads | `workflows/wf04_stock/*` | WF-22 |
| WF-08 dispatch check (order → options → approval) | `PLAN-WF08-DISPATCH.md` | WF-17 adds a credit line to it |
| Voice tool policy (`operation-policy.json`, `disposition`/`risk`/`confirmationFields`), Flow review card, `resultView` pictures | contracts §11.12, `flow-wf-voice-plan.md` §0 | every workflow |
| Scheduled reports mailer | `modules/scheduled_reports/*` | WF-12, 20 |

### 2.2 New cross-cutting pieces (built once, by the first child that needs them)

| Id | Piece | Shape | First user |
|---|---|---|---|
| Y1 | **Entity registry** | `group_entities(connection_id, scope_ref, legal_name, functional_currency_ref, status CHECK(active/paused))`, unique `(ws, connection_id, scope_ref)`. `scope_ref` = Odoo `res.company` id / NetSuite subsidiary id / ERPNext Company name / Zoho `organization_id` / `office`. Plus `group_entity_counterparties(entity_id, counterparty_entity_id, partner_ext_id, receivable_account_ref NULL, payable_account_ref NULL)`: "in entity A's books, entity B is partner P on accounts R/P". Customer-declared; Sayla never guesses an IC partner | WF-09 |
| Y2 | **Group master keys (N-way)** | `group_parties(kind CHECK(customer/vendor/item/person), label)` + `group_party_links(party_id, entity_id, ext_id, match_basis CHECK(manual/tax_id/bank_hash/code/email), status CHECK(suggested/confirmed/rejected), decided_by)`. Unique `(ws, entity_id, kind, ext_id) WHERE status='confirmed'`. Suggestions come from SQL equality on normalized keys only (no fuzzy AI match); a human confirms. Pair mappings stay for pair workflows | WF-11 |
| Y3 | **Snapshot kinds** | widen `ext_records.kind` with `gl_line, account, partner, partner_bank, payment, currency_rate, item, user_grant, return_doc`. Each child widens only its kinds; the CHECK list is the union (known merge conflict, zoho handover) | each WF |
| Y4 | **Group runs** | `group_runs(workflow_key, status CHECK(running/succeeded/partial/failed), as_of)` + `group_run_sources(group_run_id, entity_id, read_run_id, fetched_at, status)`. A multi-entity answer cites one read run per entity and says each entity's data age | WF-09 |
| Y5 | **Group chart of accounts** | `group_accounts(code, name, class CHECK(asset/liability/equity/income/expense))` + `group_account_maps(entity_id, account_ext_id, group_account_id)`; unmapped accounts are listed, never silently dropped | WF-12 |
| Y6 | **One approval → N executions** | `approval_requests.subject_ref` = a wave-2 proposal; on approval one `workflow_executions` row per target entity, each with its own W1 attempt and X4 expectation; proposal status `partially_done` when some targets fail | WF-15 |
| Y7 | **Masked sensitive values** | bank numbers stored as `last4` + `sha256(workspace salt ‖ normalized number)`; never the full number, never logged, never spoken | WF-14, WF-18 |

**Permissions:** no new keys by default (D-W02). Reads `integration.view`; case decisions `integration.reconcile`; proposals/approvals `integration.approve`; registry, chart maps, access review `integration.manage`.

**Wording rule** (README): until a workflow's gates pass, Office and voice say "checked against documented API", never "integrated with".

---

## 3. Ranking method (deterministic)

Each workflow gets five 1–5 scores; **Score = 2×Pain + Users + Reuse + (6 − Effort) + (6 − Risk)** (max 40). Ties break by higher Pain, then lower Risk, then more Users, then id.
- **Pain** = recurrence in sources: 5 = ≥6 rows incl. ≥3 first-hand forum rows; 4 = 5–7 rows, ≥2 first-hand; 3 = 3–6 rows mostly consultancy/vendor or one strong primary; 2 = ≤3 rows or thin.
- **Users** = roles that touch it weekly across entities (INFERENCE from the walkthroughs).
- **Reuse** = share of reads/writes already built in wave 1. **Effort** = new reads + writes + UI (5 = largest). **Risk** = 1 read-only … 5 writes in two ERPs that must agree.

| Id | Pain | Users | Reuse | Effort | Risk | Score |
|---|---|---|---|---|---|---|
| WF-09 | 5 | 4 | 4 | 3 | 1 | **26** |
| WF-10 | 4 | 3 | 5 | 2 | 1 | **25** |
| WF-11 | 3 | 5 | 5 | 2 | 1 | **25** |
| WF-12 | 5 | 4 | 3 | 4 | 2 | **23** |
| WF-13 | 5 | 4 | 4 | 4 | 4 | **22** |
| WF-14 | 3 | 3 | 4 | 2 | 1 | **22** |
| WF-15 | 4 | 4 | 3 | 4 | 3 | **20** |
| WF-16 | 4 | 3 | 4 | 4 | 4 | **19** |
| WF-17 | 3 | 3 | 3 | 3 | 2 | **19** |
| WF-18 | 3 | 3 | 3 | 3 | 2 | **19** |
| WF-19 | 2 | 2 | 3 | 2 | 1 | **18** |
| WF-20 | 2 | 3 | 3 | 3 | 2 | **17** |
| WF-21 | 2 | 2 | 3 | 2 | 2 | **17** |
| WF-22 | 3 | 4 | 2 | 5 | 5 | **14** |

WF-18 has the highest single-incident severity in the sources (M-19: $46.7M, SEC filing) but few rows; the formula keeps it at rank 10. Parent may lift it (D-W03).

---

## 4. Workflows

Notation: **Odoo** = Odoo 19 CE over JSON-2; **NS** = NetSuite REST/SuiteQL; **Zoho** = Zoho Inventory v1; **ERPN** = ERPNext v16; **Office** = Sayla Office through its ports (PLAN-OFFICE-NATIVE §1). Each "Today" list is the persona's manual steps; "removed" counts are taken from those lists.

### 4.1 WF-09 Intercompany balance reconciliation — `wf09_ic_recon` (rank 1)

**Pain.** Each entity reconciles its own IC account; differences are agreed by email and sit in spreadsheets (F-17, F-23, F-25, F-26); residuals survive eliminations (F-13, F-14); disparate systems ranked the top IC problem (O-24).

**Today — group accountant, month end (NetSuite HQ ↔ Odoo manufacturing ↔ ERPNext regional).**
1. Export HQ's "due from manufacturing" ledger from NetSuite (saved search) to Excel.
2. Ask the manufacturing accountant by email for Odoo's "due to HQ" partner ledger; wait.
3. Repeat 1–2 for every entity pair (pairs grow as n(n−1)/2, F-28).
4. Match lines by amount/date/reference in a workbook; FX lines never tie (F-19).
5. Email each counterparty the unmatched list; wait for answers (F-26).
6. Book corrections in whichever ERP is wrong; re-export to check.
7. Carry unexplained residuals to next month (F-14, F-23).
Waits: group accountant ↔ every entity accountant. Errors: timing differences, wrong partner, currency.

**With Sayla.** Voice: "Do HQ and manufacturing agree on their balances for October?" → `wf09` reads both sides' IC lines as of the period end (one read run per entity), matches in SQL, answers "HQ shows 41,200.00 USD due from manufacturing; Odoo shows 39,950.00; 3 open differences, 2 are invoices in transit" with a link to Office `/integrations/intercompany`. Each unmatched line is a review case assigned to the entity that must act. Removed: steps 1–4 and 6's re-export (5 of 7); hand-offs left: one case decision per difference.

**Reuse.** X1/X2/X3, Y1 (built here), Y3 (`gl_line, account, partner`), Y4 (built here), WF-02 matcher pattern (`INSERT … SELECT`), voice `Attention` picture.

**Reads per platform.**
| Platform | Call | Fact | Verdict | Gate |
|---|---|---|---|---|
| Odoo | `account.move.line` `search_read` domain `account_id in R/P`, `partner_id = P`, `parent_state='posted'`, `date <= end`; fields `balance, amount_currency, currency_id, date, move_id, ref, reconciled` | A-Q10 (model, `formatted_read_group` exists; **we sum in SQL**), R3-F1 (`account.move.line` partial) | PARTIAL | G1, W2-L1 |
| NS | SuiteQL over transaction accounting lines filtered by account + entity + subsidiary | A-Q10 (SuiteQL, 100,000 rows), R2-N8 | UNVERIFIED (table names) | G2, L8, W2-L2 |
| ERPN | `GET /api/resource/GL Entry` filters `account`, `party_type`, `party`, `posting_date`, `is_cancelled=0` | A-Q10 (GL Entry fields `account, debit, credit, party_type, party`) | VERIFIED (source) | G3, W2-L3 |
| Zoho | no GL in Inventory (A-Q10); open invoices/bills to the IC contact only (facts §8, §11) | A-Q10 | VERIFIED absence | D-W01 |
| Office | accounting journals port | PLAN-OFFICE-NATIVE §1 | planned | Office-native merge |

**Data model** `<ts>_wf09_ic_recon.{up,down}.sql`: Y1, Y4 tables; widen `workflow_key` (pairs, policies, requests, executions, review_cases) with `wf09_ic_recon`; `ic_recon_runs(group_run_id, entity_id, counterparty_entity_id, period_end date, status)`; `ic_recon_lines(run_id, side CHECK(a/b), record_id, currency_ref, amount numeric, ref text, result CHECK(matched/timing/unmatched/currency_differs/unverifiable))`. Matching = SQL on (currency, amount, normalized ref) then (currency, amount, date window); net difference per currency = SQL `SUM`. No FX conversion (D-W04).
**Routes:** `GET|PUT /workspace/{ws}/group/entities`, `GET|PUT …/group/entities/{id}/counterparties`, `POST /workspace/{ws}/workflows/ic-recon/runs {entity_id, counterparty_entity_id, period_end}`, `GET …/ic-recon/runs/{id}`; cases via existing `/review-cases`.
**Voice tools:** `workflows_ic_recon_runs_create`, `_get` (execute/read); case decide stays the existing reviewed write.
**UI:** Office `/integrations/intercompany` (pair matrix with net difference per currency; drill to lines; case card). Flow: answer card only.

**Tests:** `wf09_matched_pair_no_case`, `wf09_amount_diff_opens_one_case_per_line`, `wf09_timing_difference_labelled_not_error` (invoice dated in period on A, next period on B), `wf09_currency_differs_never_converted`, `wf09_net_difference_sum_in_sql`, `wf09_unmapped_counterparty_refused_422`, `wf09_zoho_entity_open_docs_only_labelled`, `wf09_ns_suiteql_partial_at_ceiling`, `wf09_each_entity_as_of_shown`, `wf09_no_writes_any_side`, `wf09_duplicate_run_one_open_case`, `wf09_other_workspace_refused`, Playwright `wf09-intercompany.spec.ts`.
**Decisions:** D-W01 (Zoho entity), D-W04 (no FX), D-W05 (match window 5 days).
**Risks:** IC partner/account set wrongly by customer → every line unmatched (mitigation: setup screen previews one period before saving). SuiteQL table names unverified until G2/L8.

### 4.2 WF-10 Intercompany in-transit tracker — `wf10_in_transit` (rank 2)

**Pain.** Stock shipped from one entity's ERP to another's cannot be followed; CSV export/import or manual adjustments (O-01, O-07); in-transit booked to the wrong entity (O-02); ERPNext users ran sales→purchase invoice pairs for years (O-04, O-05); cut-off differs per ERP (O-25).

**Today — receiving warehouse lead (Odoo) and HQ controller (NetSuite).**
1. HQ ships on a NetSuite fulfillment; emails the packing list to manufacturing.
2. Manufacturing waits for the truck; keys a receipt in Odoo from the email.
3. Quantities differ (damage, short pick) → email thread back to HQ.
4. Month end: controller lists shipped-not-received by comparing NetSuite fulfillments with Odoo receipts in Excel (INFERENCE from O-25 cluster G).
5. Books an in-transit accrual by hand.
Waits: receiver waits on email; controller waits on both.

**With Sayla.** "What's on the way to manufacturing?" → list of IC shipments with quantity shipped, received so far, days in transit, and which side is late. Each shipment past the customer's transit window opens one case. Month end: one in-transit list per entity pair as of the period end (quantities in SQL; value only where the shipping document carries it). Removed: the visibility half of step 1's email and all of step 4 (2 of 5 steps); receipt keying (step 2) stays in the ERP, no write by default (D-W06).

**Reuse.** WF-05 `delivery`/`fulfillment` reads, WF-02 `receipt` reads (Odoo, Zoho, ERPNext triads), Y1 counterparties (which customer = which entity), Y2 item links (from WF-11, else pair `product` mappings), X3.

**Reads.**
| Platform | Shipping side | Receiving side | Fact | Gate |
|---|---|---|---|---|
| Odoo | `stock.picking` outgoing, `state='done'`, `partner_id` = IC partner | `stock.picking` incoming done; `stock.move` qty | R2-O1, R2-O6, R3-F3 | L11 (passed) |
| NS | `itemFulfillment` by `entity` = IC customer; `intercompanytransferorder` (OneWorld) | `itemReceipt` `createdFrom` | R2-N1, R2-N7, A-Q4 | L10, L13, W2-L4 |
| ERPN | Delivery Note `inter_company_reference` → Purchase Receipt | Purchase Receipt | A-Q4, facts §11.3/§11.7 | E-L5, E-L13 |
| Zoho | packages/shipments to IC contact (facts §11) | purchase receives (facts §7) | PARTIAL | Z-L7 |

**Link rule:** a shipment and a receipt belong together only by (a) ERPNext `inter_company_reference`, (b) a customer-declared reference template (like WF-05 D-51: e.g. receipt `origin` contains the shipment number), or (c) Sayla's own `external_links` when WF-16 created the order. Zero → `unlinked`; >1 → `ambiguous`, listed, never picked.
**Data model** `<ts>_wf10_in_transit`: `in_transit_rules(entity_id, counterparty_entity_id, link_rule CHECK(erpnext_reference/ref_template/sayla_link), template text NULL, window_days int)`; `in_transit_lines(group_run_id, ship_record_id, receipt_record_ids uuid[], item_party_id NULL, shipped_qty numeric, received_qty numeric, open_qty numeric (all three computed in one INSERT … SELECT), state CHECK(open/partly_received/received/over_received/unlinked/ambiguous))`.
**Routes/tools:** `POST /workspace/{ws}/workflows/in-transit/runs`, `GET …/runs/{id}?state=`; voice `workflows_in_transit_runs_create/_get` (read). **UI:** Office `/integrations/in-transit`.
**Tests:** `wf10_shipped_not_received_open`, `wf10_partial_receipt_open_qty_sql`, `wf10_over_receipt_opens_case`, `wf10_late_past_window_one_case`, `wf10_ambiguous_link_never_picked`, `wf10_unmapped_item_listed`, `wf10_erpnext_inter_company_reference_links`, `wf10_period_end_cutoff_uses_dates_not_fetch_time`, `wf10_no_writes`, `wf10_other_workspace_refused`, Playwright `wf10-in-transit.spec.ts`.
**Decisions:** D-W06 (no receipt write; alt = draft receipt in the receiving ERP after approval, gated W2-L4), D-W07 (window 7 days).
**Risks:** no shared reference between two ERPs → `unlinked` dominates until the customer sets a template; Sayla says so on the setup screen.

### 4.3 WF-11 Customer view across every ERP — `wf11_customer_view` (rank 3)

**Pain.** Service reps see only their entity's orders and switch between ERPs (O-16, O-18, O-19); one customer has a different id in each ERP (M-06, O-15). Mostly vendor sources (weaker), but the read is cheap and voice-native.

**Today — customer service rep, retail entity (Office), customer also buys from distribution (Zoho) and HQ (NetSuite).**
1. Customer calls: "where is my order and why two invoices?"
2. Rep searches Office; finds one order.
3. Asks a colleague with Zoho access, or logs into Zoho, searches by name (different spelling).
4. Asks finance for NetSuite invoices.
5. Assembles the answer; calls the customer back.
Waits: rep on colleagues in two other teams.

**With Sayla.** "What did we ship and bill to Duka Bora this month?" → one answer: orders, shipments, open invoices per entity, each with source link and data age. Removed: steps 3–4 and the call-back wait (3 of 5 steps, 2 hand-offs).

**Reuse.** WF-05 reads (`sales_order`, `delivery`, `invoice`, `fulfillment`) on every provider; Zoho/ERPNext/Office equivalents from their waves; builds **Y2** (customer links). Read-only.
**Reads.** Customer masters: Odoo `res.partner` (`customer_rank`), NS `customer`, Zoho `contacts` (`contact_type=customer`), ERPN `Customer`, Office contacts (A-Q1). Field lists for tax id / email: **G5**. Modified-since: Odoo `write_date` (O1), ERPN `modified` (facts §5), NS `lastModifiedDate` (filterability W2-L8), Zoho sort-scan only (A-cross-cutting).
**Link suggestions:** SQL equality on normalized tax id, then normalized email domain + name; status `suggested` until a human confirms (D-W08). Never auto-confirm.
**Data model** `<ts>_wf11_customer_view`: Y2 tables; widen `workflow_key` with `wf11_customer_view`; `ext_records.kind += partner` (if WF-09 has not merged first).
**Routes/tools:** `GET /workspace/{ws}/group/parties?kind=customer&q=`, `POST …/group/parties/{id}/links/{link}/decide`, `GET /workspace/{ws}/workflows/customer-view/{party_id}?from=&to=`; voice `group_parties_search`, `workflows_customer_view_get` (read). Confirm/reject link = write tool with `confirmationFields: ["party","ext_id"]`.
**UI:** Office `/customers/group/{party}` (one timeline across entities). Flow: answer card + link.
**Tests:** `wf11_suggest_by_tax_id_only_suggested`, `wf11_confirm_requires_permission`, `wf11_one_ext_id_one_confirmed_party`, `wf11_timeline_cites_entity_and_as_of`, `wf11_totals_per_currency_sql`, `wf11_unconfirmed_link_not_in_view`, `wf11_zoho_scan_respects_budget`, `wf11_voice_tool_read_only`, `wf11_other_workspace_refused`, Playwright `wf11-customer-view.spec.ts`.
**Risks:** personal data of customers across entities in one view — all inside one workspace (the group); access follows `integration.view`.

### 4.4 WF-12 Group close pack — `wf12_close_pack` (rank 4)

**Pain.** The strongest recurring cluster: each entity exports its trial balance, group finance chases late ones, maps charts in Excel, posts eliminations in the workbook (F-01, F-12, F-16, F-20, F-24, F-28, O-21, O-22, O-23); Odoo removed consolidation in 18 (F-04); ERPNext doesn't eliminate (F-10); charts differ (F-05).

**Today — group financial controller.**
1. Emails each entity for its trial balance after its close.
2. Waits; chases late entities (F-28).
3. Pastes each TB into the workbook's tab; maps accounts with VLOOKUP to the group chart (F-11); finds new unmapped accounts.
4. Translates foreign entities at month-end rates by hand (F-01).
5. Lists IC balances to eliminate; checks they net (F-13).
6. Posts eliminations in the workbook; reconciles back to ledgers (F-28).
Waits: controller on every entity accountant.

**With Sayla.** "Is the October group pack ready?" → per entity: TB fetched (as of), unmapped accounts, IC differences still open (from WF-09), and a group TB per group account **per currency**. Elimination list = WF-09 matched IC balances, shown as proposals. Removed: steps 1–3 and 5 (4 of 6). Translation (step 4) only under D-W09 alt. Sayla posts nothing to any ledger (D-W10).

**Reuse.** WF-09 (Y1, Y4, matched IC), Y5 built here, Office accounting reports port, scheduled reports mailer.
**Reads.**
| Platform | Call | Fact | Gate |
|---|---|---|---|
| Odoo | `account.account` list; `account.move.line` posted lines to period end, summed **in SQL** (TB report is Enterprise) | A-Q10 | G1, W2-L1 |
| NS | `account` record; balances via SuiteQL (no REST TB report found) | A-Q10 | G2, L8, W2-L2 |
| ERPN | `Account` + `frappe.desk.query_report.run` "Trial Balance" **or** GL Entry sums in SQL | A-Q10 | G3, W2-L3 |
| Zoho | none in Inventory; Zoho Books chart exists, Books TB API UNVERIFIED | A-Q10 | D-W01 |
| Office | `accounting::reports` trial balance port | `modules/accounting/reports.rs` | Office-native |

**Data model** `<ts>_wf12_close_pack`: Y5 tables; `close_packs(period_end, status CHECK(collecting/ready/stale))`; `close_pack_entities(pack_id, entity_id, read_run_id, status CHECK(fetched/missing/unbalanced/unmapped))`; `close_pack_lines(pack_id, entity_id, account_ext_id, group_account_id NULL, currency_ref, debit numeric, credit numeric)`. Group totals = SQL `GROUP BY group_account_id, currency_ref` at read time; an entity TB whose debits ≠ credits → `unbalanced` (SQL check), shown, not used.
**Routes/tools:** `GET|PUT /workspace/{ws}/group/accounts`, `GET|PUT …/group/entities/{id}/account-map`, `POST /workspace/{ws}/workflows/close-packs {period_end}`, `GET …/close-packs/{id}`, `GET …/close-packs/{id}.csv`; voice `workflows_close_packs_create/_get` (read). **UI:** Office `/finance/group-close`.
**Tests:** `wf12_tb_sum_in_sql_matches_fixture`, `wf12_unbalanced_entity_flagged`, `wf12_unmapped_account_listed_not_dropped`, `wf12_group_totals_per_currency_no_fx`, `wf12_elimination_list_from_wf09_matched_only`, `wf12_missing_entity_pack_not_ready`, `wf12_stale_when_ledger_changed_after_fetch`, `wf12_csv_export_matches_screen`, `wf12_no_ledger_writes`, `wf12_other_workspace_refused`, Playwright `wf12-close-pack.spec.ts`.
**Decisions:** D-W09 (translation: default none; alt = closing/average rates entered by group finance, translation in SQL, labelled "management translation"), D-W10 (no elimination posting).
**Risks:** users treat the pack as statutory consolidation → screen label "management pack; not audited consolidation". Odoo CE TB from move lines must equal Odoo's own figures — golden fixture test against a live L1 database (W2-L1).

### 4.5 WF-13 Intercompany invoice → draft mirror bill — `wf13_ic_bill` (rank 5)

**Pain.** One IC deal keyed twice when entities sit in separate orgs/ERPs (F-02, F-08, F-09, F-15, O-06, O-07); the native Odoo mirror can silently stop (F-07) and is Enterprise-only (A-Q3).

**Today — AP clerk in manufacturing (Odoo) receiving HQ's invoice (NetSuite).**
1. HQ AR clerk posts the IC invoice in NetSuite; emails the PDF.
2. Manufacturing AP waits for the email; keys a vendor bill in Odoo by hand (partner, lines, accounts, currency).
3. Typos → WF-09 differences at month end.
4. Audit trail between the two halves is the email (F-15).

**With Sayla.** New posted IC invoice in entity A (counterparty declared in Y1) → Sayla proposes a **draft** bill in entity B with lines mapped (items via Y2/pair mappings, accounts via counterparty config), shows it to B's approver (Office approvals, Flow card, or voice "approve HQ's invoice 2231 as a draft bill"), then creates exactly one draft bill in B carrying the correlation id. B's accountant still posts it in B's ERP. Removed: step 1's email, step 2's keying, step 4's paper trail (3 of 4); one approval remains.

**Reuse.** WF-01 shape exactly (source poll → approval → one create in target with external id → read-back verify → reconcile; W1, X4), Y1.
**Writes per platform (target side).**
| Platform | Create draft bill | Idempotency handle | Fact | Gate |
|---|---|---|---|---|
| Odoo | `account.move` `create` with `move_type='in_invoice'`, `partner_id`, `invoice_date`, `currency_id`, lines | no external id field in Odoo; candidate = `ref` + Sayla correlation in a field the customer reserves | R3-F1 (fields read), create UNVERIFIED | **G4**, **W2-L5** |
| NS | `POST /vendorBill` standalone, `externalId` = `vz-…` | `q=externalId IS` (N2) | R2-N2 (fields), N2/N3 | **W2-L6**, L2 |
| ERPN | `POST /api/resource/Purchase Invoice` draft with `verzo_correlation_id` custom field (as E-L6 for PO) | custom field lookup | facts §6, §11.4 | E-L6, **W2-L7** |
| Zoho | `POST /bills` (facts §8 lists bill operations) with `reference_number` | list by reference (UNVERIFIED) | facts §8 PARTIAL | **W2-L8** |
| Office | payables port: draft supplier bill | PLAN-OFFICE-NATIVE gap 2 (`external_ref`) | planned | Office-native |
**Source side reads:** posted customer invoices to the IC partner: Odoo `out_invoice` (R2-O6), NS `invoice` (R2-N7), ERPN Sales Invoice (facts §11.7), Zoho invoices (facts §11).
**Data model** `<ts>_wf13_ic_bill`: `ic_bill_proposals(source_entity_id, target_entity_id, source_record_id, lines jsonb, currency_ref, amount numeric, status CHECK(draft/blocked/pending_approval/approved/executing/done/rejected/superseded), blocked_reasons text[], approval_request_id, execution_id, result_ext_id)`; partial unique on open statuses per `(ws, source_entity_id, source_record_id)`.
**Blocks before any write:** unmapped item/account, currency not allowed in target, source invoice changed since proposal (`snapshot_stale`), target already has a bill with the same correlation id (found, linked, no create).
**Tests:** `wf13_posted_ic_invoice_creates_one_proposal`, `wf13_draft_invoice_ignored`, `wf13_unmapped_line_blocks_before_write`, `wf13_approved_creates_one_draft_bill`, `wf13_eight_workers_one_post`, `wf13_timeout_reconciles_by_correlation`, `wf13_existing_bill_linked_not_created`, `wf13_source_credit_note_listed_not_mirrored` (D-W11), `wf13_amount_copied_exact_numeric`, `wf13_bill_stays_draft_never_posted`, `wf13_requester_cannot_approve`, `wf13_other_workspace_refused`, Playwright `wf13-ic-bill.spec.ts`.
**Decisions:** D-W11 (credit notes: list only), D-W12 (Sayla creates **draft** only; posting stays human in the target ERP).
**Risks:** Odoo has no external id → duplicate risk until W2-L5 proves a lookup; until then Odoo target is "propose + hand-off" only.

### 4.6 WF-14 Group vendor dedupe + duplicate bill check — `wf14_vendor_dedupe` (rank 6)

**Pain.** After acquisitions one supplier sits in each ERP under different codes; per-record duplicate checks miss the same invoice paid twice; cleanup is export + manual matching (M-01..M-05, M-24, M-26 — mostly vendor sources).

**Today — AP lead, group shared service.**
1. Exports vendor lists from NetSuite, Odoo, Zoho, ERPNext to Excel.
2. Matches by name/tax id by eye.
3. When a supplier statement shows a double payment, searches each ERP's bills for the invoice number.
4. Asks each entity's AP to stop the second payment (by email).

**With Sayla.** Nightly: vendor links suggested across entities (Y2, `kind=vendor`, by tax id or bank hash Y7); "possible duplicate bill" case when the same group vendor has two non-cancelled bills with the same normalized vendor invoice number and amount (SQL) in different entities. Voice: "Any duplicate supplier bills this week?". Removed: steps 1–3 (3 of 4); step 4 stays human (Sayla never blocks payment by default, D-W13).

**Reuse.** WF-02 `bill` reads (Odoo/Zoho/ERPNext/NS), Y2, X3.
**Reads.** Vendor masters A-Q1; vendor tax id fields **G5**; bank (for hash) A-Q2 (Odoo `res.partner.bank`, ERPN Bank Account; NS SuiteApp record gated W2-L9; Zoho none). Bill `ref`/vendor invoice number: Odoo `account.move.ref` (**G4**), NS `tranId`, ERPN `bill_no`, Zoho `reference_number` — all **G6**.
**Data model** `<ts>_wf14_vendor_dedupe`: widen Y2 usage; `dup_bill_candidates(group_vendor_id, normalized_ref, currency_ref, amount numeric, record_ids uuid[])` filled by SQL `GROUP BY … HAVING count(DISTINCT entity) > 1`.
**Tests:** `wf14_same_tax_id_suggested_link`, `wf14_bank_hash_never_stores_number`, `wf14_duplicate_ref_and_amount_two_entities_case`, `wf14_same_entity_duplicates_left_to_erp`, `wf14_cancelled_bill_ignored`, `wf14_different_currency_not_duplicate`, `wf14_no_writes`, `wf14_other_workspace_refused`, Playwright `wf14-vendor-dedupe.spec.ts`.
**Decisions:** D-W13 (alt: Odoo `action_toggle_block_payment` on the later bill, R2-O4, gate L15).

### 4.7 WF-15 New item onboarding into every ERP — `wf15_item_onboard` (rank 7)

**Pain.** Each entity gets its own part number (M-07); Zoho orgs can't share items (M-08, M-09); Odoo↔Odoo and ERPNext↔ERPNext sync needs scripts (M-10..M-12); one case quotes "two to twelve weeks" for SKU setup before automation (M-25, consultancy).

**Today — product master-data owner.**
1. Fills a spreadsheet for the new item; emails each entity.
2. Each entity keys it in its ERP (NetSuite, Odoo, Zoho, ERPNext) with its own code, UoM, tax.
3. Someone notices mismatched UoM/tax weeks later.
4. Pair mappings for wave-1 workflows are added by hand.

**With Sayla.** "Create item 'Maize flour 2 kg' in all entities" → one proposal with per-entity fields (code rule, UoM, tax, category) pre-filled from the customer's templates; one approval → one create per target ERP (Y6), each W1; Sayla records the Y2 item links and pair `product` mappings automatically. Removed: steps 1, 2 (×N entities), 4; hand-offs N→1 approval.

**Writes.** Odoo `product.template` create (A-Q8: models exist; required fields **G7**); NS `POST /inventoryItem` with `externalId` (A-Q8; N2 lookup); Zoho `POST /items` (A-Q8); ERPN `POST /api/resource/Item` (A-Q8, naming by `item_code` = idempotent by name, facts §6); Office products port. Gate **W2-L10** per platform.
**Data model** `<ts>_wf15_item_onboard`: Y6; `item_templates(entity_id, defaults jsonb)`; `item_proposals(fields jsonb, status CHECK(draft/pending_approval/approved/executing/done/partially_done/rejected))`; `item_proposal_targets(proposal_id, entity_id, execution_id, result_ext_id, status)`.
**Tests:** `wf15_one_approval_n_executions`, `wf15_existing_code_found_not_created`, `wf15_partial_failure_partially_done_retry_one_target`, `wf15_eight_workers_one_post_per_target`, `wf15_links_and_mappings_written_after_verify`, `wf15_missing_required_field_blocks_target`, `wf15_requester_cannot_approve`, `wf15_other_workspace_refused`, Playwright `wf15-item-onboard.spec.ts`.
**Decisions:** D-W14 (prices not set on create; alt = price-list line per entity, the M-16 pain).
**Risks:** each ERP's required item fields differ per configuration → per-entity template validated by a dry-run read before approval.

### 4.8 WF-16 Intercompany order mirror (buyer PO → seller draft SO) — `wf16_ic_order` (rank 8)

**Pain.** Buyer's PO re-keyed as seller's SO across orgs (O-06); native one-ERP mirroring breaks one way (O-08); mismatched lines reject invoices later (O-25).

**Today — sales admin in HQ (NetSuite) receiving manufacturing's PO (Odoo).**
1. Manufacturing buyer confirms a PO in Odoo; emails it to HQ.
2. HQ sales admin keys a sales order in NetSuite.
3. Quantities/prices differ from the PO → WF-09 differences later.

**With Sayla.** Confirmed PO to an IC vendor in entity B → proposal of a draft SO in entity A (customer = B's IC partner, items via Y2) → seller's approval → one SO created with correlation id; the link feeds WF-10 (in-transit) and WF-13 (bill). Removed: steps 1–2 (2 of 3).
**Reads/writes.** Source PO reads = WF-02 reads (R2-O2, R2-N3 etc.). Target SO create: NS `POST /salesOrder` `externalId` (R2-N7 fields; create **W2-L11**), Odoo `sale.order` create draft (R3-F2 fields; create **G8**, **W2-L11**), ERPN Sales Order insert (facts §11.7; **W2-L11**), Zoho `POST /salesorders` (facts §11; **W2-L11**), Office orders port.
**Data model** `<ts>_wf16_ic_order`: `ic_order_proposals` (same shape as WF-13).
**Tests:** `wf16_confirmed_ic_po_one_proposal`, `wf16_rfq_draft_ignored`, `wf16_price_from_source_po_exact`, `wf16_one_so_eight_workers`, `wf16_existing_so_by_correlation_linked`, `wf16_link_used_by_wf10`, `wf16_po_changed_after_proposal_stale`, `wf16_other_workspace_refused`, Playwright `wf16-ic-order.spec.ts`.
**Decisions:** D-W15 (transfer price = buyer PO price; alt = seller price list, flagged difference).

### 4.9 WF-17 Group credit exposure check — `wf17_credit_exposure` (rank 9)

**Pain.** ERPNext and NetSuite can't hold one limit across group companies; limits are split by hand (M-13, M-14, M-15); groups want total exposure (M-14). INFERENCE: across different ERPs nothing sees combined exposure.

**Today — credit controller, before releasing a large order in distribution (Zoho).**
1. Checks Zoho open invoices for the customer.
2. Emails HQ (NetSuite) and the regional entity (ERPNext) for their open balances.
3. Adds them up in a sheet against a group limit kept in the same sheet.
4. Approves or holds by email.

**With Sayla.** "Can Duka Bora take another 50,000?" → exposure per entity (open invoices + open orders, per currency, SQL) vs the group limit set in Sayla; over the limit → the WF-08 dispatch check and wave-1 approvals show a credit line requiring `integration.approve`. Removed: steps 1–3 (3 of 4).
**Reads.** Open AR: Odoo `amount_residual` (A-Q6), NS invoice `amountRemaining` (R2-N7 lists it), Zoho invoice `balance` (A-Q6), ERPN `outstanding_amount` (A-Q6). ERP-native limits read for display only: Odoo `credit_limit` (company-dependent), NS `creditLimit`, ERPN `Customer Credit Limit`; Zoho Inventory has none (A-Q6).
**Data model** `<ts>_wf17_credit_exposure`: `group_credit_limits(party_id, currency_ref, limit_minor bigint)`; exposure computed at read time (SQL, per currency; no FX, D-W04).
**Tests:** `wf17_exposure_sum_per_currency_sql`, `wf17_over_limit_flags_dispatch_check`, `wf17_unconfirmed_party_link_excluded`, `wf17_stale_entity_marked_and_not_assumed_zero`, `wf17_no_writes_to_erp_limits`, `wf17_other_workspace_refused`, Playwright `wf17-credit.spec.ts`.
**Decisions:** D-W16 (group limit lives in Sayla; alt = push per-entity split limits into ERPs, gated).

### 4.10 WF-18 Vendor bank-detail change control — `wf18_bank_change` (rank 10)

**Pain.** Subsidiaries paid on fraudulent instructions: $46.7M (M-19, SEC 8-K), more than $37M (M-20); peers verify changes by callback; email confirmations rarely answered (M-21). INFERENCE: a change verified in entity A is not reflected in entity B.

**Today — AP lead.**
1. A vendor email asks to change bank details; AP updates the ERP of one entity.
2. Verification by callback depends on the person; no record outside email.
3. Other entities' records of the same vendor are not checked.

**With Sayla.** Every snapshot compares each vendor's bank hash with the last one (Y7); a change opens a case "bank details changed for Mwanzo Packaging in manufacturing (Odoo) — last 4 digits 0912 → 4471; other entities still hold 0912". The case closes only with a recorded callback (who, number used from the **previous** master data, outcome) by a second person (four-eyes). Sayla edits nothing. Removed: step 3; step 2 becomes a recorded control.
**Reads.** Odoo `res.partner.bank` (A-Q2; tracked fields; chatter old/new values admin-only, R2-O9 → **not used**: Sayla diffs its own snapshots); ERPN `Bank Account` (+ `Version`, A-Q2); NS Entity Bank Details SuiteApp record (**UNVERIFIED id**, W2-L9); Zoho Inventory none (A-Q2) → D-W01.
**Tests:** `wf18_bank_change_opens_case`, `wf18_full_number_never_stored_or_logged`, `wf18_close_needs_second_person`, `wf18_other_entities_listed`, `wf18_first_snapshot_no_case`, `wf18_no_writes`, `wf18_other_workspace_refused`, Playwright `wf18-bank-change.spec.ts`.
**Risks:** bank data is sensitive → Y7 masking, `integration.reconcile` to view, never in voice answers beyond last 4.

### 4.11 WF-19 Access review across ERPs — `wf19_access_review` (rank 11)

**Pain.** Acquisitions multiply systems; one person has different ids per system (M-22); single-ERP SoD reviews miss cross-system conflicts (M-23). Thin evidence (2 rows).

**Today — IT/audit, quarterly.** 1. Export users/roles from each ERP. 2. Match to HR list by name. 3. Flag leavers and conflicting rights in Excel. 4. Email each system owner.

**With Sayla.** Read users + groups per ERP (Odoo `res.users.group_ids` — renamed in 19, A-Q9; ERPN `User`/`Has Role`; Zoho `users.user_role`; NS employee roles UNVERIFIED, W2-L12), link persons (Y2 `kind=person`), apply a customer-declared conflict list (e.g. "creates vendor" + "approves payment" across any entities), open cases. Removed: steps 1–3.
**Tests:** `wf19_person_links_manual_confirm`, `wf19_cross_erp_conflict_case`, `wf19_inactive_user_not_flagged`, `wf19_ns_roles_unverified_labelled`, `wf19_no_writes`, `wf19_other_workspace_refused`, Playwright `wf19-access.spec.ts`.
**Decisions:** D-W17 (permission `integration.manage`; alt new key `integration.audit`).

### 4.12 WF-20 Group receivables: cross-entity cash + one statement — `wf20_group_ar` (rank 12)

**Pain.** Customer pays entity A for B's invoice; no clean clearing (F-03, forum); duplicate dunning from three records of one customer; ageing merged each morning (O-15, vendor).

**Today — AR clerk.** 1. Unidentified receipt in A's bank. 2. Searches A's invoices; none. 3. Emails other entities. 4. Books an IC journal by hand in both (F-03). 5. Builds a customer statement from three exports.

**With Sayla.** Unapplied customer payment in entity A whose amount equals an open invoice of the **same group customer** (Y2) in entity B → case "payment probably for B's invoice 1042"; one group statement per customer (open items per entity, ageing buckets in SQL), mailed via scheduled reports. Sayla books no journal (D-W18). Removed: steps 2–3 and 5.
**Reads.** Payments: Odoo `account.payment` (A-Q6), NS `customerPayment` (A-Q6), Zoho `customerpayments` (A-Q6), ERPN Payment Entry (A-Q6); unapplied-amount fields **G9**.
**Tests:** `wf20_unapplied_payment_matches_other_entity_invoice_case`, `wf20_ageing_buckets_sql`, `wf20_statement_per_currency`, `wf20_unconfirmed_party_excluded`, `wf20_no_writes`, `wf20_other_workspace_refused`, Playwright `wf20-group-ar.spec.ts`.

### 4.13 WF-21 Exchange-rate consistency across ERPs — `wf21_fx_rates` (rank 13)

**Pain.** IC residuals after revaluation (F-13, F-14, F-19); translation rates don't match the ERP's own table (F-06); Deloitte: FX rate differences cause IC variances (F-24). INFERENCE: different rate tables per ERP widen WF-09 differences; F-19's root cause is currency choice, not rates.

**Today — treasury accountant.** 1. Enters month-end rates in each ERP separately (or each ERP pulls its own feed). 2. Finds IC differences later.

**With Sayla.** Reads each ERP's rate for the same currency pair and date; differences beyond a customer tolerance (SQL) open one case per pair/date. Rates are parsed as exact decimal text (Odoo `rate` is a Float stored inverse to company currency, A-Q7 → orientation in **G10**). Default read-only (D-W19); alt = push the group rate after approval.
**Reads.** Odoo `res.currency.rate`, NS `currencyrate`, ERPN `Currency Exchange` (A-Q7); Zoho Inventory currency carries one `exchange_rate` (A-Q7).
**Tests:** `wf21_same_rate_no_case`, `wf21_inverse_orientation_normalized_sql`, `wf21_tolerance_in_sql`, `wf21_missing_date_rate_listed`, `wf21_no_writes`, `wf21_other_workspace_refused`, Playwright `wf21-fx-rates.spec.ts`.

### 4.14 WF-22 Customer return when sale and stock sit apart — `wf22_return` (rank 14)

**Pain.** Every return keyed twice (O-12); double restock and refunds on the wrong invoice (O-13); Odoo inter-company returns not synchronized (O-09); NetSuite IC drop-ship returns unsupported (O-14).

**Today — customer service + warehouse + finance.** 1. CS logs the return in the selling ERP. 2. Emails the warehouse (other ERP). 3. Warehouse receives and restocks. 4. Emails finance. 5. Finance issues the credit note in the selling ERP. 6. Month end: restock counted twice somewhere.

**With Sayla.** "Customer returns 10 bags from invoice 1042" → proposal: credit note in the selling ERP + return receipt in the stock ERP; one approval; two executions (Y6), the credit note only after the return receipt is verified done (wait step), so no credit without goods (D-W20). Removed: steps 2, 4 and the double entry; two approvals become one.
**Writes.** NS `returnAuthorization`/`creditMemo` (A-Q5; transforms R2-N7), Odoo `out_refund` create + `stock.return.picking` wizard (A-Q5: transient wizard, awkward), Zoho `salesreturns` + `creditnotes` (A-Q5), ERPN return Sales Invoice / Delivery Note (`is_return`, A-Q5). All **W2-L13**, fields **G11**.
**Tests:** `wf22_credit_waits_for_verified_return_receipt`, `wf22_one_receipt_one_credit_eight_workers`, `wf22_partial_return_credit_qty_sql`, `wf22_receipt_failed_no_credit`, `wf22_existing_credit_linked`, `wf22_other_workspace_refused`, Playwright `wf22-return.spec.ts`.
**Risks:** two writes in two ERPs that must agree; largest blast radius → last wave, Fable 5.2.

---

## 5. Facts gaps and live gates

**Facts round R5 (docs/source only, one child, before W1):**
- **G1** Odoo `account.move.line`: `account_id, partner_id, balance, debit, credit, amount_currency, currency_id, date, parent_state, reconciled, amount_residual`; `account.account`: `code, name, account_type, company_ids`; read rights for `account.group_account_readonly`.
- **G2** NetSuite SuiteQL GL tables/columns (accounting lines, subsidiary, entity, posting period, base vs transaction currency); extends L8.
- **G3** ERPNext GL Entry fields; `frappe.desk.query_report.run` request/response for "Trial Balance".
- **G4** Odoo `account.move` create for `in_invoice` (required fields, line commands, `ref` semantics, uniqueness checks on vendor ref); a durable lookup handle for at-most-once.
- **G5** Customer/vendor tax-id and email fields per platform (Odoo `vat`, NS, Zoho contacts, ERPN `tax_id`).
- **G6** Vendor invoice number field per platform (Odoo `ref`, NS `tranId`, ERPN `bill_no`, Zoho `reference_number`).
- **G7** Item create required fields per platform (Odoo `product.template`, NS `inventoryItem`, Zoho `items`, ERPN `Item`).
- **G8** Odoo `sale.order` create (draft) and line commands; NS `salesOrder` required fields.
- **G9** Unapplied amount on payments per platform.
- **G10** Odoo `res.currency.rate.rate` orientation and company scoping; NS `currencyrate` fields.
- **G11** Return documents per platform (fields, transforms, wizard calls).
- **G12** NetSuite "Paired Intercompany Transaction" field in REST (A-Q3 says UI only).

**Live gates** (sandbox last, REV 5; each an `#[ignore]` test in `apps/api/src/integrations/live.rs`, observed blocks copied into the facts pack):

| Gate | Proves | Blocks |
|---|---|---|
| W2-L1 | Odoo GL lines read with least-privilege bot; SQL TB equals Odoo's figures on the L1 database | WF-09, WF-12 production claim |
| W2-L2 | NetSuite SuiteQL GL columns + permissions | WF-09, WF-12 NS side |
| W2-L3 | ERPNext GL Entry + Trial Balance report call | WF-09, WF-12 ERPN side |
| W2-L4 | NetSuite intercompany transfer order + item receipt reads (OneWorld) | WF-10 NS side |
| W2-L5 | Odoo draft vendor bill create + lookup by handle; no duplicate on retry | WF-13 Odoo target |
| W2-L6 | NetSuite standalone `vendorBill` create with `externalId`, duplicate behaviour | WF-13 NS target |
| W2-L7 | ERPNext draft Purchase Invoice with correlation field | WF-13 ERPN target |
| W2-L8 | Zoho bill create + reference lookup | WF-13 Zoho target |
| W2-L9 | NetSuite Entity Bank Details record readable over REST/SuiteQL | WF-18 NS side |
| W2-L10 | Item create per platform + find-existing | WF-15 |
| W2-L11 | Sales order create per platform + correlation lookup | WF-16 |
| W2-L12 | NetSuite employee roles read | WF-19 NS side |
| W2-L13 | Return + credit documents per platform | WF-22 |
| W2-L14 | Odoo Online **Custom** plan instance works with the same bot setup (A-cross-cutting) | any Odoo Online customer |

---

## 6. Build waves (deterministic; same rules as PLAN-WF02-07 §10)

Rules: each child = own worktree (`use_worktree: true`), plans first and waits for parent approval, strict TDD, commits locally, never pushes; runs only its own tests + `cargo fmt`, `clippy -D warnings`, `cargo sqlx prepare --check` through `~/.genesy/heavy.sh` with the shared `CARGO_TARGET_DIR`; one reversible migration per child named `<ts>_<workflow_key>.{up,down}.sql`, timestamp after the latest on the merged tip; `ext_records.kind` and `workflow_key` CHECK lists are the union of merged children (expected merge conflict: union the lists). Independent children run in parallel (memory 2026-11-30); the parent merges, runs the full gate on the merged tip, then pushes.

| Step | Child | Scope | Depends on | Model |
|---|---|---|---|---|
| V0a | parent | `contracts.md` §13: frozen names for Y1..Y7, tables, routes, job kinds, error codes, tool ids below | this plan approved; wave 1 shipped | — |
| V0b | R5 facts | G1..G12 (docs only), README gate rows W2-L1..L14 | — | Opus 5.5 medium |
| V1a | WF-09 | Y1, Y3 (`gl_line, account, partner`), Y4, matcher, cases, UI, voice reads | V0a, V0b (G1..G3) | Opus 5.5 high |
| V1b | WF-11 | Y2, customer links, view, voice reads | V0a, V0b (G5) | Opus 5.5 medium |
| V2a | WF-10 | in-transit rules + lines | V1a (Y1), V1b (Y2 items optional) | Opus 5.5 medium |
| V2b | WF-12 | Y5, close packs, CSV | V1a | Opus 5.5 high |
| V2c | WF-14 | vendor links, dup bills, Y7 | V1b | Opus 5.5 medium |
| V2d | WF-17 | group limits, exposure, WF-08 credit line | V1b, WF-08 merged | Opus 5.5 medium |
| V3a | WF-13 | IC bill proposals + executions (NS/ERPN/Zoho targets; Odoo hand-off until W2-L5) | V1a, V0b (G4, G6) | Opus 5.5 high |
| V3b | WF-15 | Y6, item proposals, N executions | V1b, V0b (G7) | Opus 5.5 high |
| V3c | WF-18 | bank snapshots, cases | V2c (Y7) | Opus 5.5 medium |
| V3d | WF-19 | users/grants, person links, conflicts | V1b | Opus 5.5 medium |
| V4a | WF-16 | IC order proposals | V3a pattern, V0b (G8) | Opus 5.5 high |
| V4b | WF-20 | payments, statements | V2d, V1a | Opus 5.5 medium |
| V4c | WF-21 | rates compare | V1a, V0b (G10) | Opus 5.5 medium |
| V5 | WF-22 | return proposals, two-target execution with wait | V3b (Y6), V4a, V0b (G11) | Fable 5.2 high |
| V6 | sandbox | W2-L1..L14 live runs + facts updates | sandboxes exist | parent |

**Why this order:** WF-09 and WF-11 create the two keys everything else needs (Y1 entities, Y2 parties) and are read-only. Reads (V2) come before writes (V3–V5). Writes reuse WF-01's at-most-once path; the two-ERP write (WF-22) goes last.

---

## 7. Non-goals

- Paying, scheduling, approving, blocking or releasing any payment (AP payment runs, O-27, stay out); editing bank details.
- Posting eliminations, journals or consolidations into any ledger; statutory consolidation claims.
- FX conversion unless D-W09/D-W19 alts are chosen; Sayla never picks a rate itself.
- Fuzzy or AI matching of customers, vendors, items or persons; every link is SQL equality + human confirmation.
- Landed cost across entities (O-10, O-11); cycle counts in several systems (no source); price propagation (thin, M-16).
- A Zoho Books provider (D-W01 alt), Odoo Enterprise inter-company rules, NetSuite Automated Intercompany Management: Sayla reads their results where they exist and does not drive them.
- Cross-workspace anything: one group = one workspace.
- Any "integrated with" claim before the gates pass.

---

## 8. Open questions (recommended default first; build proceeds on defaults)

| Id | Question | Default | Alternative |
|---|---|---|---|
| D-W01 | Zoho entity in finance workflows (no GL in Zoho Inventory) | open invoices/bills only, labelled "documents, not ledger" | add a Zoho Books provider (new provider wave) |
| D-W02 | New permission keys | none; reuse `integration.*` | `integration.audit` for WF-18/19 |
| D-W03 | Rank of WF-18 (severity vs frequency) | formula rank 10 | parent lifts it to V2 |
| D-W04 | FX in WF-09/12/17/20 | compare and total per currency only | group rates (needs WF-21) |
| D-W05 | IC timing window | 5 days | customer value |
| D-W06 | WF-10 receipt write | none | draft receipt in receiving ERP after approval (W2-L4) |
| D-W07 | Transit window | 7 days | per pair |
| D-W08 | Party link auto-confirm | never | auto-confirm on equal tax id |
| D-W09 | Translation in close pack | none | group-entered closing/average rates, SQL, labelled |
| D-W10 | Elimination posting | none (list only) | post to a parent ledger after approval (new gate) |
| D-W11 | IC credit notes in WF-13 | list only | mirror vendor credit (draft) |
| D-W12 | Mirror bill state | draft only | posted (never recommended) |
| D-W13 | Duplicate bill action | case only | Odoo payment block (R2-O4, L15) |
| D-W14 | Prices on item create | not set | set per entity price list |
| D-W15 | Transfer price in WF-16 | buyer PO price | seller price list, difference flagged |
| D-W16 | Group credit limit home | Sayla | pushed split limits into ERPs |
| D-W17 | Access review permission | `integration.manage` | `integration.audit` |
| D-W18 | Cross-entity cash | case only | draft IC journals in both entities |
| D-W19 | Rate push | none | push group rate after approval |
| D-W20 | Return order | credit after verified receipt | credit first (refund-led businesses) |

---

## 9. Readiness verdict

| Workflow | Buildable against doc-copied fakes after V0 | Waits on |
|---|---|---|
| WF-09 | Odoo + ERPNext sides; Zoho documents; NS behind G2 | W2-L1..L3, L8 |
| WF-10 | Odoo/ERPNext/Zoho; NS fulfillments (R2-N7) | W2-L4, L10, L13 |
| WF-11 | all four + Office | W2-L8 for NS modified-since (full scan meanwhile) |
| WF-12 | Odoo (SQL TB), ERPNext, Office | W2-L1..L3; Zoho per D-W01 |
| WF-13 | NS/ERPNext/Zoho targets as fakes; **Odoo target hand-off only** | W2-L5..L8 |
| WF-14 | Odoo/ERPNext bills + bank; NS/Zoho bills | G6; W2-L9 for NS bank |
| WF-15 | all four as fakes | G7, W2-L10 |
| WF-16 | NS/ERPNext/Zoho; Odoo after G8 | W2-L11 |
| WF-17 | all four reads | — (reads already in packs/A-Q6; field names G9) |
| WF-18 | Odoo + ERPNext | W2-L9 (NS); Zoho none |
| WF-19 | Odoo + ERPNext + Zoho | W2-L12 (NS) |
| WF-20 | all four after G9 | — |
| WF-21 | Odoo/NS/ERPNext after G10 | — |
| WF-22 | after G11 | W2-L13 |

**Open before V0a:** user approval of this plan and the D-W defaults; wave 1 shipped. **Open before any production claim:** W2-L1..L14 plus wave 1's gates.
