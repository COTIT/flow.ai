import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-21 exchange rates in Flow (Sample data, contracts.md §16.7 / §16.11).

const run = {
  group_run_id: "g1",
  status: "succeeded",
  rate_date: "2026-11-30",
  sources: [
    {
      entity_id: "e1",
      entity_label: "Retail Ltd",
      status: "succeeded",
      reason: null,
      as_of: "2026-12-03T03:00:00Z",
    },
  ],
  pairs: [
    {
      base_ref: "EUR",
      quote_ref: "KES",
      spread_pct: "2.0408",
      state: "differs",
      rates: [
        { entity_id: "e1", rate: "142.8571428571428571", state: "differs" },
      ],
      case_id: "c1",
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

function fxApi(api: FakeApi, runs = [summary]) {
  return api
    .on("GET", "/workspace/:ws/workflows/fx-rates/runs", () => list(runs))
    .on("GET", "/workspace/:ws/workflows/fx-rates/runs/:id", () => ({
      data: run,
    }))
    .on("POST", "/workspace/:ws/workflows/fx-rates/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/group/fx-tolerances", () => ({
      data: [{ base_ref: "USD", quote_ref: "KES", tolerance_pct: "0.5" }],
    }))
}

test("shows a pair that differs and starts a check from Flow", async ({
  page,
  api,
}) => {
  fxApi(api)
  await page.goto("/integrations/fx-rates")
  await expectFrame(
    page,
    "Exchange rates",
    "Check exchange rates for the end of last month"
  )
  const result = page.getByRole("region", { name: "Rate check result" })
  await expect(result.getByTestId("entity-age")).toContainText("Retail Ltd")
  await expect(result).toContainText("Spread 2.0408 %")
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByLabel("Rate date").fill("2026-10-31")
  await page.getByRole("button", { name: "Check rates" }).click()
  const posts = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/fx-rates/runs")
  await expect.poll(() => posts().length).toBe(1)
  expect(posts()[0]!.body).toEqual({ rate_date: "2026-10-31" })
})

test("no check yet shows how to start", async ({ page, api }) => {
  fxApi(api, [])
  await page.goto("/integrations/fx-rates")
  await expect(page.getByText("No rate check yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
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
      body: { message: "This pair is listed twice." },
    }))
    await page.goto("/integrations/fx-rates")
    await page
      .getByRole("region", { name: "Tolerances" })
      .getByRole("button", { name: "Save tolerances" })
      .click()
    await expect(page.getByText("This pair is listed twice.")).toBeVisible()
    await expectNoRawValues(page)
  })
})
