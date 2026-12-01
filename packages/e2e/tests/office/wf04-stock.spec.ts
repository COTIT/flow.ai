import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-04 cross-system stock check against the mocked API. Shapes from contracts.md §11.8
// (Sample data).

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
const scope = {
  id: "s1",
  odoo_location_ids: ["8"],
  netsuite_location_id: "3",
  expected_equal: true,
  label: "Main WH",
}
const counts = {
  equal: 1,
  within_threshold: 0,
  discrepancy: 1,
  stale: 1,
  unit_unmapped: 0,
  not_expected_equal: 0,
  qty_unknown: 0,
}
const head = {
  id: "k1",
  pair_id: "p4",
  definition: "on_hand",
  status: "done",
  error_category: null,
  freshness_minutes: 60,
  counts,
  created_at: "2026-11-21T09:00:00Z",
}
const line = (over: object) => ({
  item_label: "Maize 50kg",
  scope_label: "Main WH",
  odoo_qty: "12",
  netsuite_qty: "12",
  diff: "0",
  odoo_fetched_at: "2026-11-21T09:00:00Z",
  netsuite_fetched_at: "2026-11-21T09:00:00Z",
  result: "equal",
  reasons: [],
  case_id: null,
  ...over,
})
const lines = [
  line({
    item_label: "Beans 25kg",
    netsuite_qty: "9",
    diff: "3",
    result: "discrepancy",
    case_id: "c4",
  }),
  line({ item_label: "Fertilizer 10kg", result: "stale" }),
  line({}),
]
const openCase = {
  id: "c4",
  workflow_key: "wf04_stock",
  pair_id: "p4",
  subject_ref: "stock:s1:m2",
  reason: "stock_discrepancy",
  status: "open",
  read_run_id: "rr1",
  as_of: "2026-11-21T09:00:00Z",
  evidence: { record_ids: [], summary: "On hand: Odoo 12, NetSuite 9." },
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

const conn = (id: string, provider: string, label: string) => ({
  id,
  provider,
  label,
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
const connections = [
  conn("c1", "odoo", "Odoo"),
  conn("c2", "netsuite", "NetSuite"),
  conn("c3", "office", "Sayla Office"),
  conn("c4", "zoho_inventory", "Zoho"),
]

function stockApi(
  api: FakeApi,
  opts: {
    checks?: object[]
    pairs?: object[]
    lines?: ReturnType<typeof line>[]
    target?: "netsuite" | "zoho_inventory"
  } = {}
) {
  const c = structuredClone(openCase)
  // the API writes the case summary with the target's name (repo::close)
  if (opts.target === "zoho_inventory")
    c.evidence.summary = "On hand: Odoo 12, Zoho 9."
  const pairs = opts.pairs ?? [
    opts.target === "zoho_inventory"
      ? { ...pair, target_connection_id: "c4" }
      : pair,
  ]
  let scopes = [scope]
  const shown = opts.lines ?? lines
  return api
    .on("GET", "/workspace/:ws/integrations/pairs", () => list(pairs))
    .on("GET", "/workspace/:ws/integrations/connections", () =>
      list(connections)
    )
    .on("GET", "/workspace/:ws/integrations/pairs/:pair/stock-scopes", () => ({
      data: scopes,
    }))
    .on(
      "POST",
      "/workspace/:ws/integrations/pairs/:pair/stock-scopes",
      ({ body }) => {
        const b = body as { scopes: (typeof scope)[] }
        scopes = b.scopes.map((s, i) => ({ ...s, id: `s${i + 1}` }))
        return { message: "ok" }
      }
    )
    .on("GET", "/workspace/:ws/workflows/stock-checks", () =>
      list(opts.checks ?? [head])
    )
    .on("GET", "/workspace/:ws/workflows/stock-checks/:id", ({ query }) => ({
      data: {
        ...head,
        lines: shown.filter(
          (l) => !query.get("result") || l.result === query.get("result")
        ),
      },
    }))
    .on("POST", "/workspace/:ws/workflows/stock-checks", () => ({
      status: 202,
      body: { data: { stock_check_id: "k2" } },
    }))
    .on("GET", "/workspace/:ws/review-cases", () => list([c]))
    .on("POST", "/workspace/:ws/review-cases/:id/decide", ({ body }) => {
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

test("shows Odoo next to NetSuite on hand, filters by result and explains a difference", async ({
  page,
  api,
}) => {
  stockApi(api)
  await page.goto("/integrations/stock")
  await expect(
    page.getByRole("heading", { name: "Inventory check", level: 1 })
  ).toBeVisible()
  await expect(
    page.getByText(
      /Verified against the documented Odoo and NetSuite contracts/
    )
  ).toBeVisible()
  const rows = page.getByTestId("stock-line")
  await expect(rows).toHaveCount(3)
  await expect(rows.first().getByText("Differs", { exact: true })).toBeVisible()
  await expect(page.getByText("Data too old", { exact: true })).toBeVisible()
  await expect(page.getByText(/read too long ago/)).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Data too old (1)" }).click()
  await expect(rows).toHaveCount(1)
  await page.getByRole("button", { name: "All", exact: true }).click()
  await expect(rows).toHaveCount(3)

  const card = page.getByTestId("review-case")
  await expect(card.getByText("On hand: Odoo 12, NetSuite 9.")).toBeVisible()
  await card.getByLabel("Reason").fill("Bags counted twice in Odoo")
  await card.getByRole("button", { name: "Explained" }).click()
  await expect(page.getByText("Decision saved")).toBeVisible()
  const call = api.callsTo("POST", "/workspace/:ws/review-cases/:id/decide")
  expect(call).toHaveLength(1)
  expect(call[0]!.body).toEqual({
    decision: "accept",
    reason: "Bags counted twice in Odoo",
    snapshot_seen: "rr1",
  })
  expect(call[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

// ZW5 (contracts §12.10): a pair whose target is Zoho Inventory names Zoho, and an empty Zoho
// number reads as unknown, never 0.
test("a Zoho Inventory pair names Zoho and shows an unknown quantity in words", async ({
  page,
  api,
}) => {
  stockApi(api, {
    target: "zoho_inventory",
    checks: [{ ...head, counts: { ...counts, qty_unknown: 1 } }],
    lines: [
      line({ netsuite_qty: null, diff: null, result: "qty_unknown" }),
      line({ item_label: "Beans 25kg" }),
    ],
  })
  await page.goto("/integrations/stock")
  await expect(
    page.getByText(
      /Verified against the documented Odoo and Zoho Inventory contracts/
    )
  ).toBeVisible()
  await expect(
    page.getByText(/Zoho stock numbers are not checked live/)
  ).toBeVisible()
  await expect(page.getByLabel("Zoho Inventory location id")).toHaveValue("3")
  const rows = page.getByTestId("stock-line")
  await expect(rows).toHaveCount(2)
  await expect(rows.first().getByText("Zoho Inventory on hand")).toBeVisible()
  await expect(
    rows.first().getByText("Quantity unknown", { exact: true })
  ).toBeVisible()
  await expect(
    rows.first().getByText(/Zoho Inventory gave no on-hand number/)
  ).toBeVisible()
  // the main menu links the cross-system reports by name; the stock screen itself names Zoho
  await expect(page.locator("main").getByText("NetSuite")).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("labels name the pair's systems: Sayla Office next to NetSuite", async ({
  page,
  api,
}) => {
  stockApi(api, { pairs: [{ ...pair, source_connection_id: "c3" }] })
  await page.goto("/integrations/stock")
  await expect(
    page.getByText(
      /Verified against the documented Sayla Office and NetSuite contracts/
    )
  ).toBeVisible()
  const row = page.getByTestId("stock-scope-row").first()
  await expect(
    row.getByLabel("Sayla Office location ids (comma separated)")
  ).toBeVisible()
  await expect(row.getByLabel("NetSuite location id")).toBeVisible()
  const line = page.getByTestId("stock-line").first()
  await expect(line.getByText("Sayla Office on hand")).toBeVisible()
  await expect(line.getByText("NetSuite on hand")).toBeVisible()
  await expect(page.getByText(/Odoo on hand|Odoo location/)).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("saves location pairs and runs a check now", async ({ page, api }) => {
  stockApi(api)
  await page.goto("/integrations/stock")
  await expect(page.getByTestId("stock-scope-row")).toHaveCount(1)
  await page.getByRole("button", { name: "Add location pair" }).click()
  const row = page.getByTestId("stock-scope-row").nth(1)
  await row.getByLabel("Name").fill("Shop")
  await row.getByLabel("Odoo location ids (comma separated)").fill("20, 21")
  await row.getByLabel("NetSuite location id").fill("5")
  await page.getByRole("button", { name: "Save location pairs" }).click()
  await expect(page.getByText("Location pairs saved")).toBeVisible()
  const save = api.callsTo(
    "POST",
    "/workspace/:ws/integrations/pairs/:pair/stock-scopes"
  )
  expect(save[0]!.body).toEqual({
    scopes: [
      {
        odoo_location_ids: ["8"],
        netsuite_location_id: "3",
        expected_equal: true,
        label: "Main WH",
      },
      {
        odoo_location_ids: ["20", "21"],
        netsuite_location_id: "5",
        expected_equal: false,
        label: "Shop",
      },
    ],
  })
  await page.getByRole("button", { name: "Check now" }).click()
  await expect(page.getByText(/Check queued/)).toBeVisible()
  const run = api.callsTo("POST", "/workspace/:ws/workflows/stock-checks")
  expect(run[0]!.body).toEqual({ pair_id: "p4" })
  expect(run[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("scope in use", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/integrations/pairs/p4/stock-scopes",
          status: 409,
        },
      ],
    },
  })

  test("removing a location pair with history says so in words", async ({
    page,
    api,
  }) => {
    stockApi(api)
    api.on(
      "POST",
      "/workspace/:ws/integrations/pairs/:pair/stock-scopes",
      () => ({
        status: 409,
        body: {
          message:
            "This location pair has check history and cannot be removed.",
          code: "scope_in_use",
        },
      })
    )
    await page.goto("/integrations/stock")
    await page.getByRole("button", { name: "Remove location pair 1" }).click()
    await page.getByRole("button", { name: "Save location pairs" }).click()
    await expect(
      page.getByText(
        "This location pair has check history and cannot be removed."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

test("a failed check names the cause in words", async ({ page, api }) => {
  stockApi(api, {
    checks: [{ ...head, status: "failed", error_category: "authorization" }],
  })
  await page.goto("/integrations/stock")
  await expect(page.getByText("The last check failed")).toBeVisible()
  await expect(page.getByText(/no right to read stock/)).toBeVisible()
  await expectNoRawValues(page)
})

test("no stock pair and no checks show calm empty states", async ({
  page,
  api,
}) => {
  stockApi(api, { pairs: [] })
  await page.goto("/integrations/stock")
  await expect(page.getByText("No stock pair yet")).toBeVisible()
  await expectFits(page)
})

test("a pair without checks yet shows the hourly hint", async ({
  page,
  api,
}) => {
  stockApi(api, { checks: [] })
  await page.goto("/integrations/stock")
  await expect(page.getByText("No check yet")).toBeVisible()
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

  test("a failed load says so in words with Try again", async ({
    page,
    api,
  }) => {
    stockApi(api)
    api.on("GET", "/workspace/:ws/workflows/stock-checks", () => ({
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
