import { expectNoRawValues } from "../../src/test"
import { meta1, p1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-17 group credit exposure against the mocked API. Shapes from contracts.md §16.11
// (Sample data: Duka Bora owes 3060.50 KES across two entities against a 3000.00 KES limit).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const confirmed = (id: string, entity: string, label: string, ext: string) => ({
  id,
  entity_id: entity,
  entity_label: label,
  ext_id: ext,
  match_basis: "tax_id",
  status: "confirmed",
  decided_by: { user_id: "u1", name: "Rita" },
  decided_at: "2026-11-30T08:00:00Z",
})
const DUKA = {
  id: "p1",
  kind: "customer",
  label: "Duka Bora",
  links: [
    confirmed("l1", "e1", "Retail Ltd", "7"),
    confirmed("l2", "e2", "Distribution Ltd", "CUST-0001"),
  ],
}
const sources = [
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T09:00:00Z",
  },
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "failed",
    reason: "read_failed",
    as_of: "2026-12-02T09:00:01Z",
  },
]
const kes = {
  currency_ref: "KES",
  limit_minor: 300000,
  decimals: 2,
  exposure: "3060.50",
  over: true,
  entities: [
    {
      entity_id: "e1",
      open_invoices: "1160.50",
      open_orders: "1000.00",
      fresh: true,
      erp_limit: "2000.00",
    },
    {
      entity_id: "e2",
      open_invoices: "500.00",
      open_orders: "400.00",
      fresh: false,
      erp_limit: null,
    },
  ],
}
const usd = {
  currency_ref: "USD",
  limit_minor: null,
  decimals: 2,
  exposure: "120.00",
  over: null,
  entities: [
    {
      entity_id: "e2",
      open_invoices: "120.00",
      open_orders: "0.00",
      fresh: false,
      erp_limit: null,
    },
  ],
}
const run = {
  group_run_id: "g1",
  status: "partial",
  party_id: "p1",
  sources,
  per_currency: [kes, usd],
}

function creditApi(
  api: FakeApi,
  limits = [{ currency_ref: "KES", limit_minor: 300000, currency_decimals: 2 }]
) {
  return api
    .on("GET", "/workspace/:ws/group/parties", () => list([DUKA]))
    .on("GET", "/workspace/:ws/group/parties/:party/credit-limits", () => ({
      data: limits,
    }))
    .on("POST", "/workspace/:ws/group/parties/:party/credit-limits", () => ({
      message: "ok",
    }))
    .on("POST", "/workspace/:ws/workflows/credit-exposure/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/workflows/credit-exposure/runs/:id", () => ({
      data: run,
    }))
}

test("group credit: set the limit, check exposure in every entity, over the limit", async ({
  page,
  api,
}) => {
  creditApi(api)
  await page.goto("/integrations/credit")
  await expect(
    page.getByRole("heading", { name: "Group credit", level: 1 })
  ).toBeVisible()
  await page.getByRole("link", { name: /Duka Bora/ }).click()
  await expect(page.getByRole("heading", { name: "Duka Bora" })).toBeVisible()
  const limits = page.getByRole("form", { name: "Group credit limit" })
  await expect(limits.getByLabel("Currency")).toHaveValue("KES")
  await expect(limits.getByLabel("Limit")).toHaveValue("3000.00")
  await expectFits(page)

  await page.getByRole("button", { name: "Check exposure now" }).click()
  const result = page.getByRole("region", { name: "Exposure" })
  const age = result.getByTestId("entity-age")
  await expect(age.getByText("Retail Ltd")).toBeVisible()
  await expect(age.getByText("Could not read")).toBeVisible()
  const cur = result.getByRole("list", { name: "Exposure per currency" })
  await expect(cur).toContainText("Open 3060.50 KES · group limit 3000.00 KES")
  await expect(cur.getByText("Over the limit")).toBeVisible()
  await expect(cur).toContainText("invoices 1160.50 · orders 1000.00")
  await expect(cur).toContainText("limit in the ERP 2000.00")
  await expect(
    cur.getByText("Not current: last figures read").first()
  ).toBeVisible()
  await expect(cur).toContainText("Open 120.00 USD")
  await expect(cur.getByText("No group limit")).toBeVisible()
  await expect(page.getByText(/no currency is converted/)).toBeVisible()
  const start = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/credit-exposure/runs"
  )
  expect(start[0]!.body).toEqual({ party_id: "p1" })
  expect(start[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expectFits(page)
  await expectNoRawValues(page)

  // raise the KES limit to 4,000.00 and add USD 500
  await limits.getByLabel("Limit").fill("4,000.00")
  await limits.getByRole("button", { name: "Add a currency" }).click()
  await limits.getByLabel("Currency").last().fill("usd")
  await limits.getByLabel("Limit").last().fill("500")
  await limits.getByRole("button", { name: "Save limits" }).click()
  await expect(page.getByText("Limits saved.")).toBeVisible()
  const saved = api.callsTo(
    "POST",
    "/workspace/:ws/group/parties/:party/credit-limits"
  )
  expect(saved[0]!.body).toEqual({
    limits: [
      { currency_ref: "KES", limit_minor: 400000, currency_decimals: 2 },
      { currency_ref: "USD", limit_minor: 50000, currency_decimals: 2 },
    ],
  })
})

test("a limit with too many decimals cannot be saved", async ({
  page,
  api,
}) => {
  creditApi(api, [])
  await page.goto("/integrations/credit/p1")
  const limits = page.getByRole("form", { name: "Group credit limit" })
  await expect(limits.getByText("No limit set.")).toBeVisible()
  await limits.getByRole("button", { name: "Add a currency" }).click()
  await limits.getByLabel("Currency").fill("KES")
  await limits.getByLabel("Limit").fill("10.005")
  await expect(limits.getByText(/plain amount/)).toBeVisible()
  await expect(
    limits.getByRole("button", { name: "Save limits" })
  ).toBeDisabled()
  await expectFits(page)
})

test("a running check waits and says so", async ({ page, api }) => {
  creditApi(api).on(
    "GET",
    "/workspace/:ws/workflows/credit-exposure/runs/:id",
    () => ({
      data: {
        ...run,
        status: "running",
        sources: sources.map((s) => ({
          ...s,
          status: "running",
          reason: null,
          as_of: null,
        })),
        per_currency: [{ ...kes, exposure: "0.00", over: null, entities: [] }],
      },
    })
  )
  await page.goto("/integrations/credit/p1")
  await page.getByRole("button", { name: "Check exposure now" }).click()
  await expect(page.getByText(/Reading each ERP/)).toBeVisible()
  await expect(page.getByText("Not sure yet")).toBeVisible()
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/group/parties/p1/credit-limits", status: 403 },
      ],
    },
  })

  test("a refused save says why in words", async ({ page, api }) => {
    creditApi(api).on(
      "POST",
      "/workspace/:ws/group/parties/:party/credit-limits",
      () => ({ status: 403, body: { message: "This action is unauthorized." } })
    )
    await page.goto("/integrations/credit/p1")
    await page.getByRole("button", { name: "Save limits" }).click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

// WF-08 dispatch check of a limited group customer: the credit line shows, nothing is blocked.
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
  credit: {
    party_id: "p1",
    state: "over",
    group_run_id: "g1",
    per_currency: [{ ...kes }],
  },
  created_at: "2026-12-01T08:30:00Z",
  updated_at: "2026-12-01T08:30:00Z",
  lines: [],
  steps: [],
}

test("dispatch check shows the group credit line and still offers every option", async ({
  page,
  api,
}) => {
  api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list([pair]))
    .on("GET", "/workspace/:ws/workflows/dispatch", () => list([plan]))
    .on("GET", "/workspace/:ws/workflows/dispatch/:plan", () => ({
      data: plan,
    }))
  await page.goto("/integrations/dispatch")
  await page.getByTestId("dispatch-table").getByRole("button").first().click()
  await expect(
    page.getByText(
      "Over the group credit limit. The approver decides; nothing is blocked."
    )
  ).toBeVisible()
  await expect(page.getByText("Open 3060.50 of 3000.00 KES")).toBeVisible()
  await expect(
    page.getByRole("button", { name: /Ship 56 now, backorder 24/ })
  ).toBeEnabled()
  await expectFits(page)
  await expectNoRawValues(page)
})
