import { expectNoRawValues } from "../../src/test"
import { meta1, p1 } from "../business-approvals/fixtures"
import {
  emptyOverview,
  expect,
  expectFits,
  openMenu,
  test,
  type FakeApi,
} from "./fake-api"

// WF-05 Odoo vs NetSuite reports against the mocked API. Shapes from contracts.md §11.9
// (Sample data). Totals come from the API; the screen only shows them.

const p5 = {
  ...p1,
  id: "p5",
  workflow_key: "wf05_report",
  status: "active",
  paused_reason: null,
}
// Sayla Office report pair (§15.10): target = source.
const p6 = {
  ...p5,
  id: "p6",
  source_connection_id: "c9",
  target_connection_id: "c9",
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
const connections = [
  conn("c1", "odoo"),
  conn("c3", "netsuite"),
  conn("c9", "office"),
]
const templates = [
  {
    key: "fulfilled_without_invoice",
    title: "t",
    params: ["date_from", "date_to"],
  },
  { key: "rfq_vs_po", title: "t", params: ["date_from", "date_to"] },
  { key: "shipped_not_invoiced", title: "t", params: ["date_from", "date_to"] },
]
const ref = (id: string, label: string, kind = "invoice") => ({
  record_id: id,
  kind,
  ext_id: id,
  label,
})
const run = {
  id: "r1",
  template_key: "fulfilled_without_invoice",
  pair_id: "p5",
  status: "succeeded",
  partial_reason: null,
  error_category: null,
  tz: "Europe/Bucharest",
  date_from: "2026-11-16",
  date_to: "2026-11-22",
  as_of: "2026-11-21T09:00:00Z",
  totals: [
    { currency_ref: "EUR", match_state: "matched", amount: "100.10", count: 1 },
    {
      currency_ref: "EUR",
      match_state: "unmatched",
      amount: "300.30",
      count: 1,
    },
    { currency_ref: null, match_state: "ambiguous", amount: null, count: 1 },
  ],
  counts: { matched: 1, unmatched: 1, ambiguous: 1 },
  rows: [
    {
      left: {
        ...ref("d11", "WH/OUT/00011", "delivery"),
        doc_date: null,
        event_at: "2026-11-17T10:00:00Z",
      },
      right: [ref("901", "INV-901")],
      match_state: "matched",
      currency_ref: "EUR",
      amount: "100.10",
    },
    {
      left: {
        ...ref("d13", "WH/OUT/00013", "delivery"),
        doc_date: null,
        event_at: "2026-11-18T10:00:00Z",
      },
      right: [],
      match_state: "unmatched",
      currency_ref: "EUR",
      amount: "300.30",
    },
    {
      left: {
        ...ref("d14", "WH/OUT/00014", "delivery"),
        doc_date: null,
        event_at: "2026-11-19T10:00:00Z",
      },
      right: [
        ref("703", "SO-703", "sales_order"),
        ref("704", "SO-704", "sales_order"),
      ],
      match_state: "ambiguous",
      currency_ref: null,
      amount: null,
    },
  ],
}

function crossApi(api: FakeApi, r: object = run, pairs = [p5]) {
  return api
    .on("GET", "/workspace/:ws/reports/cross/templates", () => ({
      data: templates,
    }))
    .on("GET", "/workspace/:ws/integrations/pairs", () => ({
      data: pairs,
      meta: { ...meta1, total: pairs.length },
    }))
    .on("GET", "/workspace/:ws/integrations/connections", () => ({
      data: connections,
      meta: { ...meta1, total: connections.length },
    }))
    .on("POST", "/workspace/:ws/reports/cross/runs", () => ({
      status: 202,
      body: { data: { report_run_id: "r1" } },
    }))
    .on("POST", "/workspace/:ws/reports/cross/definitions", () => ({
      status: 201,
      body: { data: { report_definition_id: "d1" } },
    }))
    .on("GET", "/workspace/:ws/reports/cross/runs/:run", ({ query }) => {
      const s = query.get("match_state")
      const x = r as typeof run
      return {
        data: {
          ...x,
          rows: s ? x.rows.filter((row) => row.match_state === s) : x.rows,
        },
      }
    })
}

test("runs a report and shows labelled totals, counts and the ambiguous candidates", async ({
  page,
  api,
}) => {
  crossApi(api)
  emptyOverview(api)
  await page.goto("/")
  await openMenu(page)
  await page.getByRole("link", { name: "Odoo vs NetSuite" }).click()
  await expect(
    page.getByRole("heading", { name: "Odoo and NetSuite reports", level: 1 })
  ).toBeVisible()
  await page.getByLabel("From").fill("2026-11-16")
  await page.getByLabel("To").fill("2026-11-22")
  await expectFits(page)
  await page.getByRole("button", { name: "Run report" }).click()

  await expect(page).toHaveURL(/\/reports\/cross\/runs\/r1$/)
  const body = api.callsTo("POST", "/workspace/:ws/reports/cross/runs")[0]!
  expect(body.body).toEqual({
    template_key: "fulfilled_without_invoice",
    pair_id: "p5",
    date_from: "2026-11-16",
    date_to: "2026-11-22",
  })
  expect(body.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  const view = page.getByTestId("cross-run")
  await expect(
    view.getByText(/Nov 16, 2026 to Nov 22, 2026, days in Europe\/Bucharest/)
  ).toBeVisible()
  await expect(view.getByText("300.30 EUR").first()).toBeVisible()
  await expect(view.getByText(/Odoo amounts before tax/)).toBeVisible()
  await expect(
    view.getByText(/not yet against your live systems/)
  ).toBeVisible()
  await expect(
    view.getByText("More than one possible match, none picked: SO-703, SO-704")
  ).toBeVisible()
  await page.getByRole("button", { name: "Unclear", exact: true }).click()
  await expect(
    view.getByTestId("cross-rows").getByRole("listitem")
  ).toHaveCount(1)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("saves the choice for the exceptions email", async ({ page, api }) => {
  crossApi(api)
  await page.goto("/reports/cross")
  await page
    .getByRole("button", {
      name: "Odoo quotations vs NetSuite purchase orders",
    })
    .click()
  await expect(
    page.getByText(/changed in these dates, not ordered/)
  ).toBeVisible()
  await page.getByLabel("From").fill("2026-11-01")
  await page.getByLabel("To").fill("2026-11-07")
  await page.getByRole("button", { name: "Save for email" }).click()
  await expect(page.getByText(/^Saved\./)).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/reports/cross/definitions")[0]!.body
  ).toEqual({
    template_key: "rfq_vs_po",
    pair_id: "p5",
    params: { date_from: "2026-11-01", date_to: "2026-11-07" },
    saved: true,
  })
  await expectFits(page)
})

test("a Zoho shipped-not-invoiced run labels Zoho amounts and open lines", async ({
  page,
  api,
}) => {
  const zohoRun = {
    ...run,
    template_key: "shipped_not_invoiced",
    totals: [
      {
        currency_ref: "USD",
        match_state: "unmatched",
        amount: "50.20",
        count: 2,
      },
    ],
    counts: { matched: 0, unmatched: 2, ambiguous: 0 },
    rows: [
      {
        left: {
          ...ref(
            "11",
            "SO-00003 · Laptop-white/15inch/dell",
            "sales_order_line"
          ),
          doc_date: "2026-11-10",
          event_at: null,
        },
        right: [],
        match_state: "unmatched",
        currency_ref: "USD",
        amount: "50.00",
      },
      {
        left: {
          ...ref("14", "SO-00003 · Cable", "sales_order_line"),
          doc_date: "2026-11-10",
          event_at: null,
        },
        right: [],
        match_state: "unmatched",
        currency_ref: "USD",
        amount: "0.20",
      },
    ],
  }
  crossApi(api, zohoRun)
  await page.goto("/reports/cross")
  await page
    .getByRole("button", { name: "Zoho lines shipped but not invoiced" })
    .click()
  await expect(
    page.getByText(/shipped but not yet invoiced in full/)
  ).toBeVisible()
  await page.getByLabel("From").fill("2026-11-01")
  await page.getByLabel("To").fill("2026-11-30")
  await page.getByRole("button", { name: "Run report" }).click()
  await expect(page).toHaveURL(/\/reports\/cross\/runs\/r1$/)
  expect(
    api.callsTo("POST", "/workspace/:ws/reports/cross/runs")[0]!.body
  ).toMatchObject({ template_key: "shipped_not_invoiced", pair_id: "p5" })
  const view = page.getByTestId("cross-run")
  await expect(view.getByText("50.20 USD")).toBeVisible()
  await expect(view.getByText(/before discounts and tax/)).toBeVisible()
  await expect(
    view.getByText(/documented Zoho Inventory interface/)
  ).toBeVisible()
  await expect(view.getByText("Not invoiced in Zoho yet.")).toHaveCount(2)
  await expect(view.getByText(/Odoo amounts before tax/)).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a Sayla Office shipped-not-invoiced run says shipments, never Zoho", async ({
  page,
  api,
}) => {
  const officeRun = {
    ...run,
    pair_id: "p6",
    template_key: "shipped_not_invoiced",
    totals: [
      {
        currency_ref: "EUR",
        match_state: "unmatched",
        amount: "42.50",
        count: 1,
      },
    ],
    counts: { matched: 0, unmatched: 1, ambiguous: 0 },
    rows: [
      {
        left: {
          ...ref("s1", "SO-0007", "delivery"),
          doc_date: "2026-11-10",
          event_at: null,
        },
        right: [],
        match_state: "unmatched",
        currency_ref: "EUR",
        amount: "42.50",
      },
    ],
  }
  crossApi(api, officeRun, [p6])
  await page.goto("/reports/cross")
  await page
    .getByRole("button", { name: "Sayla Office shipments not invoiced" })
    .click()
  await expect(page.getByText(/one row per shipment/)).toBeVisible()
  await expect(page.getByText(/Zoho/)).toHaveCount(0)
  await page.getByLabel("From").fill("2026-11-01")
  await page.getByLabel("To").fill("2026-11-30")
  await page.getByRole("button", { name: "Run report" }).click()
  await expect(page).toHaveURL(/\/reports\/cross\/runs\/r1$/)
  expect(
    api.callsTo("POST", "/workspace/:ws/reports/cross/runs")[0]!.body
  ).toMatchObject({ template_key: "shipped_not_invoiced", pair_id: "p6" })
  const view = page.getByTestId("cross-run")
  await expect(
    view.getByRole("heading", { name: "Sayla Office shipments not invoiced" })
  ).toBeVisible()
  // One row: its amount and the run total both read 42.50 EUR.
  await expect(view.getByText("42.50 EUR")).toHaveCount(2)
  await expect(view.getByText(/after discounts and before tax/)).toBeVisible()
  await expect(
    view.getByText("No invoice holds this shipment yet.")
  ).toBeVisible()
  await expect(view.getByText(/Zoho/)).toHaveCount(0)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a partial read says why in words", async ({ page, api }) => {
  crossApi(api, { ...run, status: "partial", partial_reason: "row_ceiling" })
  await page.goto("/reports/cross/runs/r1")
  await expect(page.getByText("Only part of the data was read")).toBeVisible()
  await expect(page.getByText(/more than 100,000 records/)).toBeVisible()
  await expectNoRawValues(page)
  await expectFits(page)
})

test("a failed run shows the readable category, never the code", async ({
  page,
  api,
}) => {
  crossApi(api, {
    ...run,
    status: "failed",
    error_category: "authorization",
    totals: [],
    rows: [],
    as_of: null,
  })
  await page.goto("/reports/cross/runs/r1")
  await expect(page.getByText("The report could not finish")).toBeVisible()
  await expect(page.getByText(/not allowed to read this data/)).toBeVisible()
  await expectNoRawValues(page)
})

test("no report connection shows the empty state", async ({ page, api }) => {
  crossApi(api, run, [])
  await page.goto("/reports/cross")
  await expect(page.getByText("No report connection yet")).toBeVisible()
  await expectFits(page)
})

test("an empty run shows the calm empty state", async ({ page, api }) => {
  crossApi(api, {
    ...run,
    totals: [],
    rows: [],
    counts: { matched: 0, unmatched: 0, ambiguous: 0 },
  })
  await page.goto("/reports/cross/runs/r1")
  await expect(page.getByText("No rows in this report.")).toBeVisible()
  await expectFits(page)
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/reports/cross/runs/r1?page=1&page_size=50",
          status: 500,
        },
      ],
    },
  })

  test("a failed load says so in words with Try again", async ({
    page,
    api,
  }) => {
    crossApi(api)
    api.on("GET", "/workspace/:ws/reports/cross/runs/:run", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/reports/cross/runs/r1")
    await expect(page.getByText("This could not be loaded")).toBeVisible({
      timeout: 20_000,
    })
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
    await expectNoRawValues(page)
  })
})
