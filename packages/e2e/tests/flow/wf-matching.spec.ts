import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-02 PO matching in Flow (Sample data, contracts.md §11.6).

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
      draft_billed: false,
      result: "mismatch",
      reasons: ["over_billed"],
      sources: [],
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

function matchingApi(api: FakeApi, rows = [summary]) {
  return api
    .on("GET", "/workspace/:ws/workflows/matches", () => list(rows))
    .on("GET", "/workspace/:ws/workflows/matches/:po", () => ({ data: detail }))
    .on("GET", "/workspace/:ws/review-cases", () => list([openCase]))
    .on("POST", "/workspace/:ws/review-cases/:id/decide", () => ({
      data: { ...openCase, status: "accepted" },
    }))
}

test("opens a PO that does not match and accepts the variance from Flow", async ({
  page,
  api,
}) => {
  matchingApi(api)
  await page.goto("/integrations/matching")
  await expectFrame(page, "PO matching", "Which purchase orders don't match?")
  await page.getByTestId("match-table").getByRole("button").first().click()
  await expect(
    page.getByTestId("match-line").getByText("Maize seed", { exact: true })
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  const card = page.getByTestId("review-case")
  await card.getByLabel("Reason").fill("Vendor sent extra bags")
  await card.getByRole("button", { name: "Accept variance" }).click()
  await expect(page.getByText("Decision saved")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/review-cases/:id/decide")[0]!.body
  ).toEqual({
    decision: "accept",
    reason: "Vendor sent extra bags",
    snapshot_seen: "rr1",
  })
})

test("no checked POs shows the calm empty state", async ({ page, api }) => {
  matchingApi(api, [])
  await page.goto("/integrations/matching")
  await expect(page.getByText("No purchase orders checked yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/matches?page=1", status: 500 },
      ],
    },
  })

  test("a failed load says so in words with Try again", async ({
    page,
    api,
  }) => {
    matchingApi(api).on("GET", "/workspace/:ws/workflows/matches", () => ({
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
