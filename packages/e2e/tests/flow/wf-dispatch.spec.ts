import { expectNoRawValues } from "../../src/test"
import { p1 } from "../business-approvals/fixtures"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-08 order dispatch in Flow, mocked API (contracts.md §14, Sample data: 80 ordered, 56 free
// now, 24 due Thursday).

const pair = {
  ...p1,
  id: "p8",
  workflow_key: "wf08_dispatch",
  target_connection_id: "c1",
  status: "active",
  paused_reason: null,
}
const plan = {
  id: "d1",
  pair_id: "p8",
  order_ref: "odoo:c1:sale.order:42",
  order_name: "S00042",
  picking_name: "WH/OUT/00012",
  status: "proposed",
  blocked_reasons: [] as string[],
  promised_at: "2026-12-01T09:00:00Z",
  as_of: "2026-12-01T08:30:00Z",
  tz: "UTC",
  options: ["split", "wait"],
  option: null,
  summary: {
    open_qty: "80",
    ship_now_qty: "56",
    backorder_qty: "24",
    expected_at: "2026-12-03T08:00:00Z",
  },
  approval_request_id: null,
  execution: null,
  result: null,
  created_at: "2026-12-01T08:30:00Z",
  updated_at: "2026-12-01T08:30:00Z",
}
const detail = {
  ...plan,
  lines: [
    {
      product_label: "Maize seed 10 kg",
      uom_label: "Units",
      open_qty: "80",
      reserved_qty: "0",
      free_now_qty: "56",
      ship_now_qty: "56",
      backorder_qty: "24",
      expected_at: "2026-12-03T08:00:00Z",
    },
  ],
  steps: [],
}

function dispatchApi(api: FakeApi) {
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list([pair]))
    .on("GET", "/workspace/:ws/workflows/dispatch", () => list([]))
    .on("POST", "/workspace/:ws/workflows/dispatch/checks", () => ({
      status: 201,
      body: { data: detail },
    }))
    .on("GET", "/workspace/:ws/workflows/dispatch/:plan", () => ({
      data: detail,
    }))
}

test("Flow: checks whether an order can ship today", async ({ page, api }) => {
  dispatchApi(api)
  await page.goto("/integrations/dispatch")
  await expectFrame(page, "Order dispatch", "Can order S00042 ship today?")
  await expect(page.getByText("No orders checked yet")).toBeVisible()
  await expectFits(page)

  await page.getByLabel("Order number").fill("S00042")
  await page.getByRole("button", { name: "Check", exact: true }).click()
  await expect(page.getByTestId("dispatch-headline")).toHaveText(
    "80 ordered · 56 can ship now · 24 due Dec 3, 2026"
  )
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/dispatch/checks")[0]!.body
  ).toEqual({ pair_id: "p8", order: "S00042" })
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("unknown order", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/dispatch/checks", status: 422 },
      ],
    },
  })

  test("Flow: an order Odoo does not know is said in words", async ({
    page,
    api,
  }) => {
    dispatchApi(api).on(
      "POST",
      "/workspace/:ws/workflows/dispatch/checks",
      () => ({
        status: 422,
        body: {
          message: "No sales order with that number in Odoo.",
          code: "order_not_found",
        },
      })
    )
    await page.goto("/integrations/dispatch")
    await page.getByLabel("Order number").fill("S99999")
    await page.getByRole("button", { name: "Check", exact: true }).click()
    await expect(page.getByText("The order was not checked")).toBeVisible()
    await expect(
      page.getByText("No sales order with that number in Odoo.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/dispatch?page=1", status: 500 },
      ],
    },
  })

  test("Flow: a failed load says so with Try again", async ({ page, api }) => {
    dispatchApi(api).on("GET", "/workspace/:ws/workflows/dispatch", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/integrations/dispatch")
    await expect(page.getByText("Could not load dispatch plans")).toBeVisible({
      timeout: 20_000,
    })
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
    await expectNoRawValues(page)
  })
})
