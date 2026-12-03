import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-21 exchange-rate consistency across ERPs against the mocked API.
// Shapes from contracts.md §16.7 / §16.11 (Sample data).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const sources = [
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-03T03:00:00Z",
  },
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-03T03:01:00Z",
  },
]
const run = {
  group_run_id: "g1",
  status: "succeeded",
  rate_date: "2026-11-30",
  sources,
  pairs: [
    {
      base_ref: "EUR",
      quote_ref: "KES",
      spread_pct: "2.0408" as string | null,
      state: "differs",
      rates: [
        { entity_id: "e2", rate: "140" as string | null, state: "differs" },
        { entity_id: "e1", rate: "142.8571428571428571", state: "differs" },
      ],
      case_id: "c1" as string | null,
    },
    {
      base_ref: "GBP",
      quote_ref: "KES",
      spread_pct: null,
      state: "missing",
      rates: [
        { entity_id: "e2", rate: "160", state: "equal" },
        { entity_id: "e1", rate: null, state: "missing" },
      ],
      case_id: null,
    },
    {
      base_ref: "USD",
      quote_ref: "KES",
      spread_pct: "0",
      state: "equal",
      rates: [
        { entity_id: "e2", rate: "125", state: "equal" },
        { entity_id: "e1", rate: "125", state: "equal" },
      ],
      case_id: null,
    },
  ],
}
const summary = {
  group_run_id: "g1",
  status: "succeeded",
  rate_date: "2026-11-30",
  differs: 1,
  created_at: "2026-12-03T03:00:00Z",
}
const tolerances = [{ base_ref: "USD", quote_ref: "KES", tolerance_pct: "0.5" }]

function fxApi(api: FakeApi, r: typeof run = run) {
  return api
    .on("GET", "/workspace/:ws/workflows/fx-rates/runs", () => list([summary]))
    .on("GET", "/workspace/:ws/workflows/fx-rates/runs/:id", () => ({
      data: r,
    }))
    .on("POST", "/workspace/:ws/workflows/fx-rates/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/group/fx-tolerances", () => ({
      data: tolerances,
    }))
    .on("POST", "/workspace/:ws/group/fx-tolerances", () => ({
      message: "ok",
    }))
}

test("exchange rates: data age, a pair that differs with its case, a missing rate, start a check", async ({
  page,
  api,
}) => {
  fxApi(api)
  await page.goto("/integrations/fx-rates")
  await expect(
    page.getByRole("heading", { name: "Exchange rates", level: 1 })
  ).toBeVisible()
  const result = page.getByRole("region", { name: "Rate check result" })
  await expect(result.getByTestId("entity-age")).toContainText("Retail Ltd")
  await expect(
    result.getByText(
      "1 currency pairs differ beyond the tolerance. Each one has a review case."
    )
  ).toBeVisible()
  await expect(result.getByText(/Sayla changes nothing/)).toBeVisible()
  const pairs = result.getByRole("list", { name: "Rates per currency pair" })
  await expect(pairs).toContainText("1 EUR in KES")
  await expect(pairs).toContainText("Spread 2.0408 %")
  await expect(pairs).toContainText("142.8571428571428571")
  await expect(pairs.getByText("Review case open")).toHaveCount(1)
  await expect(pairs).toContainText("No rate for this date")
  await expect(pairs.getByText("Rate missing")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByLabel("Rate date").fill("2026-10-31")
  await page.getByRole("button", { name: "Check rates" }).click()
  const posts = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/fx-rates/runs")
  await expect.poll(() => posts().length).toBe(1)
  expect(posts()[0]!.body).toEqual({ rate_date: "2026-10-31" })
  expect(posts()[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test("tolerances: shown per pair and saved as one full replace", async ({
  page,
  api,
}) => {
  fxApi(api)
  await page.goto("/integrations/fx-rates")
  const form = page.getByRole("region", { name: "Tolerances" })
  await expect(form.getByLabel("Base currency").first()).toHaveValue("USD")
  await expect(form.getByLabel("Tolerance %").first()).toHaveValue("0.5")
  await form.getByRole("button", { name: "Add pair" }).click()
  await form.getByLabel("Base currency").last().fill("EUR")
  await form.getByLabel("Quote currency").last().fill("KES")
  await form.getByLabel("Tolerance %").last().fill("2")
  await form.getByRole("button", { name: "Save tolerances" }).click()
  const saves = () => api.callsTo("POST", "/workspace/:ws/group/fx-tolerances")
  await expect.poll(() => saves().length).toBe(1)
  expect(saves()[0]!.body).toEqual({
    tolerances: [
      { base_ref: "USD", quote_ref: "KES", tolerance_pct: "0.5" },
      { base_ref: "EUR", quote_ref: "KES", tolerance_pct: "2" },
    ],
  })
  await expect(page.getByText("Tolerances saved.")).toBeVisible()
  await expectFits(page)
})

test("a clean check says so; a running check waits; no check yet shows how to start", async ({
  page,
  api,
}) => {
  fxApi(api, { ...run, pairs: [run.pairs[2]!] })
  await page.goto("/integrations/fx-rates")
  await expect(
    page.getByText("Every pair agrees within its tolerance.")
  ).toBeVisible()
  await expectNoRawValues(page)

  fxApi(api, { ...run, status: "running", pairs: [] })
  await page.reload()
  await expect(page.getByText(/Reading each ERP/)).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Check rates" })
  ).toHaveAttribute("aria-busy", "true")

  fxApi(api).on("GET", "/workspace/:ws/workflows/fx-rates/runs", () => list([]))
  await page.reload()
  await expect(page.getByText("No rate check yet")).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [{ url: "/v1/workspace/w1/group/fx-tolerances", status: 422 }],
    },
  })

  test("a refused save says why in words", async ({ page, api }) => {
    fxApi(api).on("POST", "/workspace/:ws/group/fx-tolerances", () => ({
      status: 422,
      body: {
        message: "This pair is listed twice.",
        errors: { "tolerances.1.quote_ref": ["This pair is listed twice."] },
      },
    }))
    await page.goto("/integrations/fx-rates")
    const form = page.getByRole("region", { name: "Tolerances" })
    await form.getByRole("button", { name: "Save tolerances" }).click()
    await expect(page.getByText("This pair is listed twice.")).toBeVisible()
    await expectNoRawValues(page)
  })
})
