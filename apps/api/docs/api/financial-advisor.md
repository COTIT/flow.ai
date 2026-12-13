# Flow financial advisor

## Rollout

Apply migration 20261213000000 with the API, scheduler and generated client. Update the shared Office agent from the reviewed deployment template. The advisor endpoint and monitoring require explicit workspace enrollment. In a controlled environment, use a bound workspace UUID.

```sql
INSERT INTO advisor_workspaces(workspace_id) VALUES ($1) ON CONFLICT DO NOTHING;
-- After verifying amounts, permissions and task reviews
UPDATE advisor_workspaces SET actions = true WHERE workspace_id = $1;
-- Pause monitoring and advisor access, retaining task history
DELETE FROM advisor_workspaces WHERE workspace_id = $1;
```

Enrollment starts read-only. The actions switch controls tracking and delegation. Ordinary Office reads and authenticated handoffs keep their own existing permissions independently of enrollment. Remove financial_advisor schedules before rolling back the migration. Rollback drops advisor tasks and audit events, so archive them first.

## Evidence and decisions

GET /v1/workspace/{workspace}/attention/advisor checks grants first, returns null for authorized users outside enrollment and computes enrolled evidence in a read-only snapshot. Posted profit uses the same report as Office in functional currency. Compare the last 30 completed local dates with the preceding 30, falling back to UTC for missing or invalid settings. Up to three adverse income or expense movements explain changes. No posted rows means unknown profit. Do not add related signals together or mix currencies.

Overdue invoices and payables due before the end of the next seven-day window are exposures. Available cash is not forecast. Operational checks flag negative store stock, idle inventory cost pools, increases in weighted unit purchase prices by supplier and product, discounts of at least 20%, higher posted return credits and customers exceeding half of recognized revenue in a currency. The outlook compares posted return credits as a percentage of recognized sales in each period when sales are positive. Credits can relate to earlier sales. The alert compares credit amounts. Negative margins require matched cost allocations in book currency. Returned sales, multiple allocations and unmatched quantities are excluded. Treat coverage as partial. Review pending accounting exceptions in Office.

The seven-day outlook includes receivables due from today through day six and outstanding payables due before day seven, including overdue obligations. It excludes opening cash and overdue receipts. Late payments are paid, non-voided cash, manual, PIN or provider receipts after the invoice due date in the last 30 completed days. They do not establish that an advisor intervention caused payment.

Findings group by kind and currency and can include a representative record. PUT on the same route rechecks current evidence, access and task version. Admins can assign only to an active member with the required permissions. An assignee may update their own task while authorized. A stale version requires refresh. Snooze lasts one day. Resolution records task completion. A scan that sees the condition disappear retires the finding. Subsequent recurrence reopens it without its old assignment. Neither completion nor disappearance establishes recovered money.

For a separate operational stock count, send the representative product UUID as stock_check on an assignment from a stock, margin, idle inventory or supplier finding. The recipient needs stock.list. A separate count task exposes only the product reference and task metadata. One task per product prevents duplicate assignment. Reopen the existing task for a repeat check.

## Operations and security

The existing scheduler scans due workspaces daily and coalesces changes through next_check. Monitor overdue scans, job failures, request duration and database cost. Compare advisor_events by workspace, key and version to inspect recurrence and task status. An optional financial_advisor scheduled report sends administrators a count only, with permissions rechecked at delivery.

Rust filters each finding using the grants in attention/advisor.rs. Farm membership alone provides no financial grants. Conversation retrieval compares current grants with the scope captured at creation. Legacy sessions and transcripts have no reliable grant snapshot. They become inaccessible after migration. Inform users before rollout. Rust rejects requests on scope changes. The client clears the active conversation on an authorization failure at heartbeat. Already downloaded files and provider context cannot be recalled. Previously issued signed links remain valid until expiry.

The shared LangGraph read workflow accepts up to six catalog reads and runs up to three at once. It keeps financial results out of new graph checkpoints. Financial postings, approvals and other protected changes still use native Office review. The Office parity manifest covers 391 screen operations on the integration baseline. It classifies 202 for assistant execution, 28 for authenticated handoff, 150 as internal and 11 as identity or external operations. Run Office voice:check and the parity tests after contract changes.

The multilingual fixtures test expected plans. Provider discovery probes check tool selection separately from evidence accuracy. Validate live tool selection, session revocation and email delivery in staging before rollout.

## Verification

Run `bash scripts/benchmark-advisor.sh` from apps/api with ADVISOR_TEST_DATABASE_URL set to a migrated disposable local PostgreSQL database. The script uses temporary copies of five business tables with 100,000 rows each, exercises the deployed SQL, then rolls back. Check that the unauthorized outlook returns zero rows, EUR and JPY stay separate and repeat timings are stable. This benchmark excludes HTTP, model latency and ledger aggregation.

For release, compare posted profit to Office on the same workspace and local dates. Verify permission revocation during a live session, test scheduled delivery with an isolated sink and check the release image against the deployment gate. Never count resolving a task or recording a late payment as verified financial improvement.
