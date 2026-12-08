import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-04 inventory check in Flow, mocked API (contracts.md §11.8, Sample data).

const pair = {
  id: "p4",
  workflow_key: "wf04_stock",
  source_connection_id: "c1",
  target_connection_id: "c2",
  status: "active",
  paused_reason: null,
  config: { stock_freshness_minutes: 60, stock_threshold: "0" },
  activated_at: "2026-11-21T08:00:00Z",
  last_polled_at: null,
  created_at: "2026-11-21T08:00:00Z",
  updated_at: "2026-11-21T08:00:00Z",
}
const head = {
  id: "k1",
  pair_id: "p4",
  definition: "on_hand",
  status: "done",
  error_category: null,
  freshness_minutes: 60,
  counts: {
    equal: 0,
    within_threshold: 0,
    discrepancy: 1,
    stale: 0,
    unit_unmapped: 0,
    not_expected_equal: 0,
    qty_unknown: 0,
  },
  created_at: "2026-11-21T09:00:00Z",
}
const conn = (id: string, provider: string) => ({
  id,
  provider,
  label: provider,
  status: "active",
  status_reason: null,
  config: {},
  secrets: {},
  credential_expires_at: null,
  last_probe: null,
  last_probe_at: null,
  created_at: "2026-11-21T08:00:00Z",
  updated_at: "2026-11-21T08:00:00Z",
})

function stockApi(api: FakeApi, pairs = [pair], checks = [head]) {
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list(pairs))
    .on("GET", "/workspace/:ws/integrations/connections", () =>
      list([conn("c1", "odoo"), conn("c2", "netsuite")])
    )
    .on("GET", "/workspace/:ws/integrations/pairs/:pair/stock-scopes", () => ({
      data: [
        {
          id: "s1",
          odoo_location_ids: ["8"],
          netsuite_location_id: "3",
          expected_equal: true,
          label: "Main WH",
        },
      ],
    }))
    .on("GET", "/workspace/:ws/workflows/stock-checks", () => list(checks))
    .on("GET", "/workspace/:ws/workflows/stock-checks/:id", () => ({
      data: {
        ...head,
        lines: [
          {
            item_label: "Beans 25kg",
            scope_label: "Main WH",
            odoo_qty: "12",
            netsuite_qty: "9",
            diff: "3",
            odoo_fetched_at: "2026-11-21T09:00:00Z",
            netsuite_fetched_at: "2026-11-21T09:00:00Z",
            result: "discrepancy",
            reasons: [],
            case_id: null,
          },
        ],
      },
    }))
    .on("GET", "/workspace/:ws/review-cases", () => list([]))
}

test("Flow: shows where stock differs between the two systems", async ({
  page,
  api,
}) => {
  stockApi(api)
  await page.goto("/integrations/stock")
  await expectFrame(
    page,
    "Inventory check",
    "Where does stock differ between systems?"
  )
  const row = page.getByTestId("stock-line")
  await expect(row).toHaveCount(1)
  await expect(row.getByText("Differs", { exact: true })).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("Flow: no stock pair yet shows the empty state", async ({ page, api }) => {
  stockApi(api, [])
  await page.goto("/integrations/stock")
  await expect(page.getByText("No stock pair yet")).toBeVisible()
  await expectFits(page)
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/stock-checks?pair=p4&page_size=1",
          status: 500,
        },
      ],
    },
  })

  test("Flow: a failed load says so with Try again", async ({ page, api }) => {
    stockApi(api).on("GET", "/workspace/:ws/workflows/stock-checks", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/integrations/stock")
    await expect(page.getByText("Could not load stock checks")).toBeVisible({
      timeout: 20_000,
    })
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
    await expectNoRawValues(page)
  })
})
