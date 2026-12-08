import { expectNoRawValues } from "../../src/test"
import { c1, c9 } from "../business-approvals/fixtures"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-06 replenishment in Flow, mocked API (contracts.md §11.10 and §15.9, Sample data).

const draft = {
  id: "rp1",
  pair_id: "p6",
  status: "draft",
  blocked_reasons: [] as string[],
  source_provider: "odoo",
  product_label: "Verzo Maize 50kg",
  location_label: "WH/Stock",
  supplier_label: "Verzo Vendor One" as string | null,
  qty: "15.0",
  uom_label: "Units",
  unit_price: "1.335" as string | null,
  currency_ref: "EUR" as string | null,
  est_cost: "20.03" as string | null,
  rationale: {
    min: "10.0",
    max: "20.0",
    forecast: "0.0",
    in_progress: "5.0",
    qty_to_order: "15.0",
  },
  netsuite_on_order: "0",
  acknowledged_reason: null,
  as_of: "2026-11-30T09:00:00Z",
  approval_request_id: null,
  execution: null,
  result_rfq_ref: null,
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
}
const pair = {
  id: "p6",
  workflow_key: "wf06_replenish",
  source_connection_id: "c1",
  target_connection_id: "c2",
  status: "active",
  paused_reason: null,
  config: {},
  activated_at: "2026-11-30T08:00:00Z",
  last_polled_at: null,
  created_at: "2026-11-30T08:00:00Z",
  updated_at: "2026-11-30T08:00:00Z",
}
// A Sayla Office-only pair (target = source).
const officePair = {
  ...pair,
  id: "p7",
  source_connection_id: "c9",
  target_connection_id: "c9",
}

function replenishApi(
  api: FakeApi,
  rows: Record<string, unknown>[] = [draft],
  pairs: Record<string, unknown>[] = [pair]
) {
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list(pairs))
    .on("GET", "/workspace/:ws/integrations/connections", () => list([c1, c9]))
    .on("GET", "/workspace/:ws/workflows/replenishment", () => list(rows))
    .on("POST", "/workspace/:ws/workflows/replenishment/:id/submit", () => ({
      status: 201,
      body: { data: { approval_request_id: "r9" } },
    }))
}

test("Flow: a proposal shows Odoo's numbers and asks for approval", async ({
  page,
  api,
}) => {
  replenishApi(api)
  await page.goto("/integrations/replenishment")
  await expectFrame(page, "Replenishment", "What needs reordering?")
  const card = page.getByTestId("replenish-proposal")
  await expect(card.getByText("Order 15 Units")).toBeVisible()
  await expect(card.getByText("20.03 EUR")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await card.getByRole("button", { name: "Ask for approval" }).click()
  await expect(page.getByText("Sent for approval")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/replenishment/:id/submit")
  ).toHaveLength(1)
})

test("Flow: a Sayla Office proposal without a supplier links to a new purchase order in Office", async ({
  page,
  api,
}) => {
  replenishApi(
    api,
    [
      {
        ...draft,
        pair_id: "p7",
        status: "blocked",
        blocked_reasons: ["missing_supplier"],
        supplier_label: null,
        unit_price: null,
        currency_ref: null,
        est_cost: null,
      },
    ],
    [pair, officePair]
  )
  await page.goto("/integrations/replenishment")
  await expect(
    page.getByRole("link", { name: "New purchase order" })
  ).toHaveAttribute("href", "https://office.genesy.test/purchases/new")
  await expectFits(page)
  await expectNoRawValues(page)
})

test("Flow: no proposals shows the empty state", async ({ page, api }) => {
  replenishApi(api, [])
  await page.goto("/integrations/replenishment")
  await expect(page.getByText("No proposals")).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/replenishment/rp1/submit",
          status: 409,
        },
      ],
    },
  })

  test("Flow: a changed proposal says so in words", async ({ page, api }) => {
    replenishApi(api).on(
      "POST",
      "/workspace/:ws/workflows/replenishment/:id/submit",
      () => ({
        status: 409,
        body: {
          message: "This proposal changed state. Reload and try again.",
          code: "proposal_state_changed",
        },
      })
    )
    await page.goto("/integrations/replenishment")
    await page.getByRole("button", { name: "Ask for approval" }).click()
    await expect(
      page.getByText("This proposal changed. Reload and try again.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
