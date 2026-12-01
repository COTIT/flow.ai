import { expectNoRawValues } from "../../src/test"
import {
  approvalsApi,
  c1,
  c9,
  meta1,
  r9Replenish,
} from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-06 low-stock replenishment against the mocked API. Shapes from contracts.md §11.10
// (Sample data).

const rationale = {
  min: "10.0",
  max: "20.0",
  forecast: "0.0",
  in_progress: "5.0",
  qty_to_order: "15.0",
}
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
  rationale,
  netsuite_on_order: "0" as string | null,
  acknowledged_reason: null as string | null,
  as_of: "2026-11-30T09:00:00Z",
  approval_request_id: null as string | null,
  execution: null as unknown,
  result_rfq_ref: null as string | null,
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
}
const blocked = {
  ...draft,
  id: "rp2",
  status: "blocked",
  blocked_reasons: ["netsuite_on_order_unacknowledged"],
  product_label: "Verzo Beans 25kg",
  netsuite_on_order: "7",
}
const done = {
  ...draft,
  id: "rp3",
  status: "done",
  product_label: "Verzo Rice 10kg",
  approval_request_id: "r6",
  execution: {
    id: "e9",
    status: "succeeded",
    phase: "done",
    reason: null,
    resolution: null,
    error_class: null,
    error_message: null,
    target_ref: "odoo:c1:purchase.order:11",
    verified: true,
    updated_at: "2026-11-30T10:00:00Z",
  },
  result_rfq_ref: "odoo:c1:purchase.order:11",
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
const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})

// A Sayla Office-only pair (target = source, contracts §15.9).
const officePair = {
  ...pair,
  id: "p7",
  source_connection_id: "c9",
  target_connection_id: "c9",
}

function replenishApi(
  api: FakeApi,
  rows: Record<string, unknown>[] = [draft, blocked, done],
  conflict = false,
  pairs: Record<string, unknown>[] = [pair]
) {
  const store = rows.map((r) => structuredClone(r))
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list(pairs))
    .on("GET", "/workspace/:ws/integrations/connections", () => list([c1, c9]))
    .on("GET", "/workspace/:ws/workflows/replenishment", ({ query }) =>
      list(
        store.filter(
          (r) => !query.get("status") || r.status === query.get("status")
        )
      )
    )
    .on("POST", "/workspace/:ws/workflows/replenishment/scan", () => ({
      status: 202,
      body: { message: "ok" },
    }))
    .on(
      "POST",
      "/workspace/:ws/workflows/replenishment/:id/submit",
      ({ params }) => {
        if (conflict)
          return {
            status: 409,
            body: {
              message: "This proposal changed state. Reload and try again.",
              code: "proposal_state_changed",
            },
          }
        const r = store.find((x) => x.id === params[1])!
        Object.assign(r, {
          status: "pending_approval",
          approval_request_id: "r9",
        })
        return { status: 201, body: { data: { approval_request_id: "r9" } } }
      }
    )
    .on(
      "POST",
      "/workspace/:ws/workflows/replenishment/:id/acknowledge",
      ({ params, body }) => {
        const r = store.find((x) => x.id === params[1])!
        Object.assign(r, {
          status: "draft",
          blocked_reasons: [],
          acknowledged_reason: (body as { reason: string }).reason,
        })
        return { data: r }
      }
    )
}

test("shows Odoo's numbers and the estimate, checks Odoo, asks for approval", async ({
  page,
  api,
}) => {
  replenishApi(api)
  await page.goto("/integrations/replenishment")
  await expect(
    page.getByRole("heading", { name: "Replenishment", level: 1 })
  ).toBeVisible()
  const cards = page.getByTestId("replenish-proposal")
  await expect(cards).toHaveCount(3)
  const first = cards.filter({ hasText: "Verzo Maize 50kg" })
  await expect(first.getByText("Order 15 Units")).toBeVisible()
  await expect(first.getByText("Odoo says to order")).toBeVisible()
  await expect(first.getByText("20.03 EUR")).toBeVisible()
  await expect(first.getByText("1.335 EUR")).toBeVisible()
  await expect(first.getByText(/Estimate: Odoo picks the vendor/)).toBeVisible()
  await expect(
    page.getByText(/Verified against the documented Odoo contract/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Check Odoo now" }).click()
  await expect(
    page.getByText("Check queued. Refresh in a minute.")
  ).toBeVisible()
  const scan = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/replenishment/scan"
  )
  expect(scan[0]!.body).toEqual({ pair_id: "p6" })

  await first.getByRole("button", { name: "Ask for approval" }).click()
  await expect(page.getByText("Sent for approval")).toBeVisible()
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/replenishment/:id/submit"
  )
  expect(call).toHaveLength(1)
  expect(call[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expect(first.getByText("Waiting for approval").first()).toBeVisible()
  await expect(
    first.getByRole("link", { name: "Open approvals" })
  ).toBeVisible()

  const ordered = cards.filter({ hasText: "Verzo Rice 10kg" })
  await expect(
    ordered.getByText("Odoo request for quotation 11 created.")
  ).toBeVisible()
  await expectNoRawValues(page)
})

test("NetSuite stock on order blocks until acknowledged with a reason", async ({
  page,
  api,
}) => {
  replenishApi(api, [blocked])
  await page.goto("/integrations/replenishment")
  const card = page.getByTestId("replenish-proposal")
  await expect(
    card.getByText("NetSuite shows stock on order for this product.")
  ).toBeVisible()
  await expect(card.getByText("7 Units")).toBeVisible()
  await expect(
    card.getByRole("button", { name: "Ask for approval" })
  ).toHaveCount(0)
  await card
    .getByLabel("Why order although NetSuite shows stock on order?")
    .fill("The NetSuite PO is for the coast warehouse")
  await card.getByRole("button", { name: "Acknowledge and continue" }).click()
  await expect(page.getByText("Acknowledged", { exact: true })).toBeVisible()
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/replenishment/:id/acknowledge"
  )
  expect(call[0]!.body).toEqual({
    reason: "The NetSuite PO is for the coast warehouse",
  })
  await expect(
    card.getByRole("button", { name: "Ask for approval" })
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("changed proposal", () => {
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

  test("a changed proposal says so in words", async ({ page, api }) => {
    replenishApi(api, [draft], true)
    await page.goto("/integrations/replenishment")
    await page.getByRole("button", { name: "Ask for approval" }).click()
    await expect(
      page.getByText("This proposal changed. Reload and try again.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

test("a Zoho rule without a vendor names Zoho, not Odoo", async ({
  page,
  api,
}) => {
  replenishApi(api, [
    {
      ...draft,
      status: "blocked",
      blocked_reasons: ["missing_supplier"],
      source_provider: "zoho_inventory",
    },
  ])
  await page.goto("/integrations/replenishment")
  await expect(
    page.getByText(
      "The product has no vendor or purchase price in Zoho Inventory."
    )
  ).toBeVisible()
  await expectFits(page)
})

test("no proposals shows the calm empty state", async ({ page, api }) => {
  replenishApi(api, [])
  await page.goto("/integrations/replenishment")
  await expect(page.getByText("No proposals")).toBeVisible()
  await expectFits(page)
})

test("a replenishment request shows in approvals with its own card", async ({
  page,
  api,
}) => {
  approvalsApi(api, [r9Replenish])
  await page.goto("/approvals/purchases")
  await page.getByRole("button", { name: /Replenishment proposal/ }).click()
  await expect(
    page.getByRole("heading", {
      name: "Replenishment proposal: Verzo Maize 50kg",
    })
  ).toBeVisible()
  const card = page.getByTestId("replenish-approval")
  await expect(card.getByText("WH/Stock")).toBeVisible()
  await expect(card.getByText("20.03 EUR")).toBeVisible()
  await expect(card.getByText(/min 10, max 20, forecast 0/)).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a Sayla Office proposal without a supplier says how to fix it in Sayla Office", async ({
  page,
  api,
}) => {
  const office = {
    ...draft,
    id: "rp7",
    pair_id: "p7",
    status: "blocked",
    blocked_reasons: ["missing_supplier"],
    supplier_label: null,
    unit_price: null,
    currency_ref: null,
    est_cost: null,
  }
  const odoo = {
    ...office,
    id: "rp8",
    pair_id: "p6",
    product_label: "Verzo Oil 5l",
  }
  replenishApi(api, [office, odoo], false, [pair, officePair])
  await page.goto("/integrations/replenishment")
  const card = page
    .getByRole("listitem")
    .filter({ hasText: "Verzo Maize 50kg" })
  await expect(
    card.getByText(
      /No confirmed purchase order in Sayla Office names a supplier/
    )
  ).toBeVisible()
  await expect(card.getByText(/in Odoo/)).toHaveCount(0)
  await expect(
    card.getByRole("link", { name: "New purchase order" })
  ).toHaveAttribute("href", "/purchases/new")
  // An Odoo pair keeps the Odoo text and no link.
  const other = page.getByRole("listitem").filter({ hasText: "Verzo Oil 5l" })
  await expect(
    other.getByText("The product has no vendor or purchase price in Odoo.")
  ).toBeVisible()
  await expect(
    other.getByRole("link", { name: "New purchase order" })
  ).toHaveCount(0)
  // Each pair's check button names the system it reads.
  await expect(
    page.getByRole("button", { name: "Check Odoo now (pair 1)" })
  ).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Check Sayla Office now (pair 2)" })
  ).toBeVisible()
  await expectNoRawValues(page)
  await expectFits(page)
})
