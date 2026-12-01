import { expectNoRawValues } from "../../src/test"
import { hex64, meta1, p1, r1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-08 order dispatch against the mocked API. Shapes from contracts.md §14 (Sample data:
// the deck's 80 ordered, 56 free now, 24 due Thursday).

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
const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})

/** Stateful plan: check, submit, approve by another person, then done. */
function dispatchApi(api: FakeApi, rows: (typeof plan)[] = []) {
  const d = structuredClone(detail)
  const plans = [...rows]
  const request = {
    ...r1,
    id: "ra",
    workflow_key: "wf08_dispatch",
    pair_id: "p8",
    subject_ref: "wf08:d1",
    fingerprint: hex64("d8"),
    can_decide: true,
  }
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list([pair]))
    .on("GET", "/workspace/:ws/workflows/dispatch", () => list(plans))
    .on("POST", "/workspace/:ws/workflows/dispatch/checks", () => {
      plans.splice(0, plans.length, plan)
      return { status: 201, body: { data: d } }
    })
    .on("GET", "/workspace/:ws/workflows/dispatch/:plan", () => ({ data: d }))
    .on("POST", "/workspace/:ws/workflows/dispatch/:plan/submit", () => {
      Object.assign(d, {
        status: "pending_approval",
        option: "split",
        options: [],
        approval_request_id: "ra",
      })
      return { data: d }
    })
    .on("GET", "/workspace/:ws/approvals/requests/:id", () => ({
      data: request,
    }))
    .on("POST", "/workspace/:ws/approvals/requests/:id/approve", () => {
      Object.assign(d, {
        status: "done",
        result: {
          pick_list_name: "WH/OUT/00012",
          backorder_name: "WH/OUT/00013",
          note_posted: true,
        },
        steps: [
          { step: "reserve", outcome: "done", sent_at: "2026-12-01T09:01:00Z" },
          { step: "split", outcome: "done", sent_at: "2026-12-01T09:01:01Z" },
          { step: "note", outcome: "done", sent_at: "2026-12-01T09:01:02Z" },
        ],
      })
      return { data: { ...request, status: "approved", can_decide: false } }
    })
}

test("checks an order, ships 56 now, backorders 24 after another person approves", async ({
  page,
  api,
}) => {
  dispatchApi(api)
  await page.goto("/integrations/dispatch")
  await expect(
    page.getByRole("heading", { name: "Order dispatch", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("No orders checked yet")).toBeVisible()
  await expectFits(page)

  await page.getByLabel("Order number").fill("S00042")
  await page.getByRole("button", { name: "Check", exact: true }).click()
  await expect(page.getByTestId("dispatch-headline")).toHaveText(
    "80 ordered · 56 can ship now · 24 due Dec 3, 2026"
  )
  const check = api.callsTo("POST", "/workspace/:ws/workflows/dispatch/checks")
  expect(check[0]!.body).toEqual({ pair_id: "p8", order: "S00042" })
  await expect(
    page.getByTestId("dispatch-line").getByText("56 Units").first()
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: /Ship 56 now, backorder 24/ }).click()
  // The status filter has a button of the same name; the plan's status is a paragraph.
  await expect(
    page.getByRole("paragraph").filter({ hasText: /^Waiting for approval$/ })
  ).toBeVisible()
  const submit = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/dispatch/:plan/submit"
  )
  expect(submit[0]!.body).toEqual({ option: "split" })
  expect(submit[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  await page
    .getByRole("button", { name: "Approve and prepare in Odoo" })
    .click()
  await expect(
    page.getByText(/Stock reserved on pick list WH\/OUT\/00012/)
  ).toBeVisible()
  await expect(page.getByText(/Backorder WH\/OUT\/00013/)).toBeVisible()
  const approve = api.callsTo(
    "POST",
    "/workspace/:ws/approvals/requests/:id/approve"
  )
  expect(approve[0]!.body).toEqual({ fingerprint: hex64("d8") })
  await expect(
    page.getByTestId("dispatch-steps").getByText("Done")
  ).toHaveCount(3)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a blocked order says what to fix in Odoo and offers no option", async ({
  page,
  api,
}) => {
  const blocked = {
    ...plan,
    blocked_reasons: ["multi_step_route"],
    options: [],
  }
  dispatchApi(api, [blocked]).on(
    "GET",
    "/workspace/:ws/workflows/dispatch/:plan",
    () => ({ data: { ...detail, ...blocked } })
  )
  await page.goto("/integrations/dispatch")
  await page.getByTestId("dispatch-table").getByRole("button").first().click()
  await expect(page.getByText("Prepare this order in Odoo first")).toBeVisible()
  await expect(
    page.getByText("The warehouse uses pick or pack steps before delivery.")
  ).toBeVisible()
  await expect(page.getByRole("group", { name: "Options" })).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a Zoho order blocked at two locations names Zoho Inventory", async ({
  page,
  api,
}) => {
  const z = {
    ...plan,
    order_ref: "zoho_inventory:c1:salesorder:4815000000044895",
    order_name: "SO-00098",
    blocked_reasons: ["order_not_confirmed", "multi_location"],
    options: [],
  }
  dispatchApi(api, [z]).on(
    "GET",
    "/workspace/:ws/workflows/dispatch/:plan",
    () => ({ data: { ...detail, ...z, picking_name: null } })
  )
  await page.goto("/integrations/dispatch")
  await page.getByTestId("dispatch-table").getByRole("button").first().click()
  await expect(
    page.getByText("Prepare this order in Zoho Inventory first")
  ).toBeVisible()
  await expect(
    page.getByText("The order is not confirmed in Zoho Inventory.")
  ).toBeVisible()
  await expect(
    page.getByText("The order's open lines ship from more than one location.")
  ).toBeVisible()
  await expect(page.getByRole("group", { name: "Options" })).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("NetSuite", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/dispatch/d1/submit", status: 422 },
      ],
    },
  })

  test("a NetSuite order is read and can wait; preparing it is not offered as done", async ({
    page,
    api,
  }) => {
    const ns = {
      ...plan,
      order_ref: "netsuite:c1:salesOrder:42",
      order_name: "SO42",
    }
    dispatchApi(api, [ns])
      .on("GET", "/workspace/:ws/workflows/dispatch/:plan", () => ({
        data: { ...detail, ...ns, picking_name: null },
      }))
      .on("POST", "/workspace/:ws/workflows/dispatch/:plan/submit", () => ({
        status: 422,
        body: {
          message: "Preparing NetSuite orders is not verified yet.",
          code: "gate_not_passed",
        },
      }))
    await page.goto("/integrations/dispatch")
    await page.getByTestId("dispatch-table").getByRole("button").first().click()
    await expect(page.getByText(/Read from NetSuite/)).toBeVisible()
    await expect(
      page.getByText(
        "Shipping options go to another person for approval before NetSuite changes."
      )
    ).toBeVisible()
    await page
      .getByRole("button", { name: /Ship 56 now, backorder 24/ })
      .click()
    await expect(
      page.getByText("Preparing NetSuite orders is not verified yet.")
    ).toBeVisible()
    await expectFits(page)
    await expectNoRawValues(page)
  })
})

test.describe("unknown order", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/dispatch/checks", status: 422 },
      ],
    },
  })

  test("an order Odoo does not know is said in words", async ({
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
    await expectFits(page)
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

  test("a failed load says so in words with Retry", async ({ page, api }) => {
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
