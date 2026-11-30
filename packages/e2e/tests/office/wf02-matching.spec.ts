import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-02 PO, receipt and bill matching against the mocked API. Shapes from contracts.md §11.6
// (Sample data).

const PO = "odoo:c1:purchase.order:7"
const LINE = "odoo:c1:purchase.order.line:70"

const summary = {
  po_ref: PO,
  pair_id: "p1",
  po_name: "P00007",
  currency_ref: "EUR",
  worst_result: "mismatch",
  open_cases: 1,
  as_of: "2026-11-21T09:00:00Z",
  run_id: "r1",
}
const matched = {
  ...summary,
  po_ref: "odoo:c1:purchase.order:8",
  po_name: "P00008",
  worst_result: "matched",
  open_cases: 0,
  run_id: "r2",
}
const detail = {
  ...summary,
  payment_state: "not_paid",
  lines: [
    {
      po_line_ref: LINE,
      product_label: "Maize seed",
      uom_label: "Bags",
      control: "received",
      ordered_qty: "10",
      received_qty: "4",
      billed_qty: "6",
      ordered_amount: "100.00",
      billed_amount: "60.00",
      draft_billed: true,
      result: "mismatch",
      reasons: ["over_billed"],
      sources: [
        {
          record_id: "x1",
          kind: "purchase_order",
          ext_id: "7",
          label: "P00007",
        },
        { record_id: "x2", kind: "bill", ext_id: "80", label: "BILL/80" },
      ],
    },
  ],
}
const openCase = {
  id: "c1",
  workflow_key: "wf02_match",
  pair_id: "p1",
  subject_ref: LINE,
  reason: "over_billed",
  status: "open",
  read_run_id: "rr1",
  as_of: "2026-11-21T09:00:00Z",
  evidence: { record_ids: [], summary: "Ordered 10, received 4, billed 6." },
  decisions: [],
  created_at: "2026-11-21T09:00:00Z",
  updated_at: "2026-11-21T09:00:00Z",
}
const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})

function matchingApi(api: FakeApi, rows = [summary, matched], stale = false) {
  const c = structuredClone(openCase)
  return api
    .on("GET", "/workspace/:ws/workflows/matches", ({ query }) =>
      list(
        rows.filter(
          (r) => !query.get("result") || r.worst_result === query.get("result")
        )
      )
    )
    .on("GET", "/workspace/:ws/workflows/matches/:po", () => ({ data: detail }))
    .on("POST", "/workspace/:ws/workflows/matches/:po/rerun", () => ({
      status: 202,
      body: { message: "ok" },
    }))
    .on("GET", "/workspace/:ws/review-cases", () => list([c]))
    .on("POST", "/workspace/:ws/review-cases/:id/decide", ({ body }) => {
      if (stale)
        return {
          status: 409,
          body: {
            message:
              "This record changed in the source system after this check. Run the check again before deciding.",
            code: "snapshot_stale",
          },
        }
      const b = body as { decision: string; reason: string }
      Object.assign(c, {
        status: "accepted",
        decisions: [
          {
            decision: b.decision,
            actor_kind: "user",
            actor: { user_id: "u1", name: "Ada" },
            reason: b.reason,
            created_at: "2026-11-21T10:00:00Z",
          },
        ],
      })
      return { data: c }
    })
}

test("lists POs by result, shows ordered, received and billed, accepts a variance", async ({
  page,
  api,
}) => {
  matchingApi(api)
  await page.goto("/integrations/matching")
  await expect(
    page.getByRole("heading", { name: "PO matching", level: 1 })
  ).toBeVisible()
  const items = page.getByTestId("match-table").getByRole("button")
  await expect(items).toHaveCount(2)
  await page.getByRole("button", { name: "Matched", exact: true }).click()
  await expect(items).toHaveCount(1)
  await page.getByRole("button", { name: "All", exact: true }).click()
  await expect(items).toHaveCount(2)
  await expectFits(page)

  await items.filter({ hasText: "P00007" }).click()
  const line = page.getByTestId("match-line")
  await expect(line.getByText("Maize seed", { exact: true })).toBeVisible()
  await expect(line.getByText("6 Bags")).toBeVisible()
  await expect(line.getByText("Includes a draft bill.")).toBeVisible()
  await expect(line.getByText("Billed more than allowed").first()).toBeVisible()
  await expect(page.getByText("Odoo payment state: Not paid")).toBeVisible()
  await expect(
    page.getByText(/Verified against the documented Odoo contract/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  const card = page.getByTestId("review-case")
  await card
    .getByLabel("Reason")
    .fill("Vendor sent extra bags, agreed by phone")
  await card.getByRole("button", { name: "Accept variance" }).click()
  await expect(page.getByText("Decision saved")).toBeVisible()
  const call = api.callsTo("POST", "/workspace/:ws/review-cases/:id/decide")
  expect(call).toHaveLength(1)
  expect(call[0]!.body).toEqual({
    decision: "accept",
    reason: "Vendor sent extra bags, agreed by phone",
    snapshot_seen: "rr1",
  })
  expect(call[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expectNoRawValues(page)
})

test.describe("stale snapshot", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/review-cases/c1/decide", status: 409 },
      ],
    },
  })

  test("a changed source record says so in words and offers Check again", async ({
    page,
    api,
  }) => {
    matchingApi(api, [summary], true)
    await page.goto("/integrations/matching")
    await page.getByTestId("match-table").getByRole("button").first().click()
    const card = page.getByTestId("review-case")
    await card.getByLabel("Reason").fill("Looks fine")
    await card.getByRole("button", { name: "Ask for correction" }).click()
    await expect(
      page.getByText(/changed in Odoo after this check/)
    ).toBeVisible()
    await page.getByRole("button", { name: "Check again" }).click()
    await expect(
      page.getByText("Check queued. Refresh in a minute.")
    ).toBeVisible()
    expect(
      api.callsTo("POST", "/workspace/:ws/workflows/matches/:po/rerun")
    ).toHaveLength(1)
    await expectFits(page)
    await expectNoRawValues(page)
  })
})

test("no checked POs shows the calm empty state", async ({ page, api }) => {
  matchingApi(api, [])
  await page.goto("/integrations/matching")
  await expect(page.getByText("No purchase orders checked yet")).toBeVisible()
  await expectFits(page)
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/matches?page=1", status: 500 },
      ],
    },
  })

  test("a failed load says so in words with Retry", async ({ page, api }) => {
    matchingApi(api)
    api.on("GET", "/workspace/:ws/workflows/matches", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/integrations/matching")
    await expect(page.getByText("Could not load matching")).toBeVisible({
      timeout: 20_000,
    })
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
    await expectNoRawValues(page)
  })
})
