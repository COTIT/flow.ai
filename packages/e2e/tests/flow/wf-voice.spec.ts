// Odoo/NetSuite checks by voice in Flow (WF-02..05): reads draw a picture with plain words, a
// decision is a review card that names the case, and nothing runs before approval.
// SIMULATED voice + Office: the fake agent calls the tools; Office's answers are stubbed here,
// each read's picture built with the real resultView() over an API-shaped reply.
import type { Page, Route } from "@playwright/test"

import { resultView } from "../../../voice/src/lib/views"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { flowApi, mockApi } from "./api"
import { receipt, scene } from "./task"
import { type Agent, fakeAgent, startText, v } from "./voice"

const A = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"
const B = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5c"
const at = "2026-11-30T08:00:00Z"
const words = v.results
const values = v.values as Record<string, string> & typeof v.values

const READS: { op: string; reply: unknown; sees: string[]; never: string[] }[] =
  [
    {
      op: "review_cases_list",
      reply: {
        data: [
          {
            id: A,
            workflow_key: "wf02_match",
            pair_id: B,
            subject_ref: "odoo:c:purchase.order.line:70",
            reason: "over_billed",
            status: "open",
            read_run_id: B,
            as_of: at,
            evidence: {
              record_ids: [],
              summary: "Ordered 10, received 4, billed 6.",
            },
            decisions: [],
            created_at: at,
            updated_at: at,
            title: "P00007 · Maize",
          },
          {
            id: B,
            workflow_key: "wf04_stock",
            pair_id: B,
            subject_ref: `stock:${A}:${B}`,
            reason: "stock_discrepancy",
            status: "open",
            read_run_id: A,
            as_of: at,
            evidence: {
              record_ids: [],
              summary: "On hand: Odoo 12, NetSuite 10.",
            },
            decisions: [],
            created_at: at,
            updated_at: at,
            title: "Main WH · Maize 50kg",
          },
        ],
        meta: { total: 2 },
      },
      sees: [
        words.sections.review_cases_wf02_match,
        "P00007 · Maize",
        "Ordered 10, received 4, billed 6.",
        values.over_billed,
        words.sections.review_cases_wf04_stock,
        "Main WH · Maize 50kg",
      ],
      never: ["over_billed", "odoo:c:", "stock:"],
    },
    {
      op: "workflows_incidents_list",
      reply: {
        data: [
          {
            id: A,
            kind: "exchange_late",
            subject_ref: "odoo:x:purchase.order:17",
            status: "open",
            title: "P00017",
            category: "missing",
            created_at: at,
            detail: {},
            pair_id: B,
            approval_request_id: null,
            execution_id: null,
            note: null,
            resolved_by: null,
            verified_at: null,
            resolution_kind: null,
            diagnosis: {
              sentence:
                "The record has not appeared in the other system in time.",
              records: [],
              last_attempt: null,
            },
          },
        ],
        meta: { total: 1 },
      },
      sees: [
        words.sections.incidents,
        "P00017",
        "The record has not appeared in the other system in time.",
        values.missing,
      ],
      never: ["exchange_late", "odoo:x:"],
    },
    {
      op: "workflows_stock_checks_get",
      reply: {
        data: {
          id: A,
          pair_id: B,
          definition: "on_hand",
          status: "succeeded",
          error_category: null,
          freshness_minutes: 60,
          counts: { discrepancy: 1, equal: 4 },
          created_at: at,
          lines: [
            {
              item_label: "Maize 50kg",
              scope_label: "Main WH",
              odoo_qty: "12",
              netsuite_qty: "10",
              diff: "2",
              odoo_fetched_at: at,
              netsuite_fetched_at: at,
              result: "discrepancy",
              reasons: [],
              case_id: A,
            },
          ],
        },
      },
      sees: [
        words.sections.stock_checks,
        words.counts.discrepancy,
        "Maize 50kg · Main WH",
        "Odoo 12 · NetSuite 10",
      ],
      never: ["not_expected_equal", "within_threshold"],
    },
    {
      op: "reports_cross_runs_get",
      reply: {
        data: {
          id: A,
          pair_id: B,
          template_key: "fulfilled_without_invoice",
          status: "succeeded",
          date_from: "2026-11-01",
          date_to: "2026-11-30",
          tz: "Africa/Dar_es_Salaam",
          as_of: at,
          counts: { matched: 3, unmatched: 1, ambiguous: 0 },
          totals: [],
          partial_reason: null,
          error_category: null,
          rows: [
            {
              left: {
                record_id: A,
                kind: "delivery",
                ext_id: "5",
                label: "WH/OUT/00005",
                doc_date: "2026-11-20",
                event_at: null,
              },
              right: [],
              match_state: "unmatched",
              amount: "10.00",
              currency_ref: "EUR",
            },
          ],
        },
      },
      sees: [
        words.sections.cross_report,
        words.counts.unmatched,
        "WH/OUT/00005",
      ],
      never: ["fulfilled_without_invoice"],
    },
  ]

const json = (route: Route) =>
  (route.request().postDataJSON() ?? {}) as Record<string, unknown>

/** Stands in for Office: reads answer with their picture; the decision answers with its review card. */
async function office(
  page: Page,
  confirm: (decision: string) => Record<string, unknown>
) {
  const confirms: Record<string, unknown>[] = []
  await page.route("**/api/voice/tools", async (route) => {
    const body = json(route)
    const read = READS.find((r) => r.op === body.operationId)
    if (read)
      return route.fulfill({
        json: {
          status: "completed",
          data: read.reply,
          view: resultView(read.op, read.reply),
        },
      })
    if (body.operationId === "review_cases_decide")
      return route.fulfill({
        json: {
          status: "requires_confirmation",
          data: { actionId: A },
          review: {
            ticket: "decide-1",
            operationId: "review_cases_decide",
            method: "POST",
            summary: "Accept a variance or request a correction",
            confirmationCode: "246802",
            confirmationPhrase: "Confirm action 246802",
            target: "review cases",
            details: {
              target: { case: A },
              record: { type: "Review case", label: "P00007 · Maize" },
              changes: {
                decision: "accept",
                reason: "Supplier sent two extra",
                snapshot_seen: B,
              },
            },
            expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
          },
        },
      })
    return route.fallback()
  })
  await page.route("**/api/voice/confirm", async (route) => {
    const body = json(route)
    confirms.push(body)
    return route.fulfill({ json: confirm(String(body.decision)) })
  })
  return confirms
}

function ask(agent: Agent, operation: string, args: object = {}) {
  agent.emit({
    type: "client_tool_call",
    client_tool_call: {
      tool_name: "execute_genesy_tool",
      tool_call_id: `call-${agent.sent.length}-${operation}`,
      parameters: {
        operation_id: operation,
        arguments_json: JSON.stringify(args),
      },
      expects_response: true,
    },
  })
}

test.beforeEach(async ({ page }) => {
  await seedSession(page)
  await mockApi(page, flowApi())
})

for (const { op, sees, never } of READS)
  test(`${op}: the check is drawn in plain words under the reply`, async ({
    page,
  }) => {
    await office(page, () => ({}))
    const agent = await fakeAgent(page)
    await page.goto("/")
    await startText(page)
    ask(agent, op)
    await expect.poll(agent.results).toBe(1)
    const card = page
      .getByRole("log")
      .first()
      .locator("[data-inline-result]")
      .locator('[data-role="result"]')
    for (const text of sees) await expect(card).toContainText(text)
    for (const raw of never) await expect(card).not.toContainText(raw)
    await expectNoHorizontalScroll(page)
  })

test("deciding a review case: the card names the case and the reason, never the check id; nothing runs before approval", async ({
  page,
}) => {
  const confirms = await office(page, (decision) =>
    decision === "approve"
      ? {
          status: "completed",
          actionId: A,
          data: { data: { status: "accepted" } },
        }
      : { status: "cancelled", actionId: A }
  )
  const agent = await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  ask(agent, "review_cases_decide", {
    path: { case: A },
    body: {
      decision: "accept",
      reason: "Supplier sent two extra",
      snapshot_seen: B,
    },
  })
  const card = scene(page)
  await expect(card).toContainText("P00007 · Maize")
  // Decision and reason fold under "More details", like every review card; the agent says them.
  await card.getByText(v.results.moreDetails).click()
  await expect(card).toContainText("Supplier sent two extra")
  await expect(card).not.toContainText(B)
  expect(confirms).toEqual([])
  await expectNoHorizontalScroll(page)
  await card.getByRole("button", { name: v.approve }).click()
  await expect(receipt(page)).toBeVisible()
  expect(confirms.map((c) => c.decision)).toEqual(["approve"])
})

test("a decision the API refuses says why in plain words, with no code", async ({
  page,
}) => {
  await office(page, () => ({
    status: "failed",
    reason: "forbidden",
    actionId: A,
    message: "You cannot resolve a request you raised.",
  }))
  const agent = await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  ask(agent, "review_cases_decide", {
    path: { case: A },
    body: {
      decision: "accept",
      reason: "Supplier sent two extra",
      snapshot_seen: B,
    },
  })
  await scene(page).getByRole("button", { name: v.approve }).click()
  await expect(receipt(page)).toHaveAttribute("data-receipt", "failed")
  await expect(receipt(page)).toContainText(v.requestErrors.forbidden)
  await expect(receipt(page)).not.toContainText("four_eyes")
  await expect(receipt(page)).not.toContainText("403")
})
