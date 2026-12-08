import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-09 intercompany balances in Flow (Sample data, contracts.md §16.4 / §16.11). The screen is
// Office's; Flow adds the frame, and entity setup opens in Office.

const HQ = {
  id: "e1",
  connection_id: "k1",
  provider: "netsuite",
  scope_ref: "1",
  legal_name: "HQ Inc",
  functional_currency_ref: "USD",
  status: "active",
}
const MFG = { ...HQ, id: "e2", provider: "odoo", legal_name: "Mfg Ltd" }
const run = {
  group_run_id: "g1",
  status: "succeeded",
  entity_id: "e1",
  counterparty_entity_id: "e2",
  period_end: "2026-10-31",
  window_days: 5,
  sources: [
    {
      entity_id: "e1",
      entity_label: "HQ Inc",
      status: "succeeded",
      reason: null,
      as_of: "2026-11-01T08:00:00Z",
    },
  ],
  net: [
    {
      currency_ref: "USD",
      side_a: "41200.00",
      side_b: "-39950.00",
      difference: "1250.00",
    },
  ],
  counts: {
    matched: 2,
    timing: 0,
    unmatched: 1,
    currency_differs: 0,
    unverifiable: 0,
  },
  lines: [],
}
const SETUP = "https://office.genesy.test/settings/integrations/entities"

function icApi(api: FakeApi, entities = [HQ, MFG]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("GET", "/workspace/:ws/workflows/ic-recon/runs", () =>
      list([
        {
          group_run_id: "g1",
          status: "succeeded",
          entity_id: "e1",
          counterparty_entity_id: "e2",
          period_end: "2026-10-31",
          created_at: "2026-11-01T08:00:00Z",
        },
      ])
    )
    .on("GET", "/workspace/:ws/workflows/ic-recon/runs/:id", () => ({
      data: run,
    }))
    .on("POST", "/workspace/:ws/workflows/ic-recon/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
}

test("checks two entities' balance from Flow; setup opens in Office", async ({
  page,
  api,
}) => {
  icApi(api)
  await page.goto("/integrations/intercompany")
  await expectFrame(
    page,
    "Intercompany balances",
    "Check intercompany balances for last month"
  )
  await expect(page.getByTestId("entity-age")).toContainText("HQ Inc")
  await expect(page.getByRole("cell", { name: "1250.00" })).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Set up group entities" })
  ).toHaveAttribute("href", SETUP)
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByLabel("Period end").fill("2026-10-31")
  await page.getByRole("button", { name: "Check balances" }).click()
  const posts = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/ic-recon/runs")
  await expect.poll(() => posts().length).toBe(1)
  expect(posts()[0]!.body).toEqual({
    entity_id: "e1",
    counterparty_entity_id: "e2",
    period_end: "2026-10-31",
  })
})

test("with fewer than two entities it points to setup in Office", async ({
  page,
  api,
}) => {
  icApi(api, [HQ])
  await page.goto("/integrations/intercompany")
  await expect(page.getByText("Add your group entities first")).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Set up group entities" })
  ).toHaveAttribute("href", SETUP)
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/ic-recon/runs", status: 422 },
      ],
    },
  })

  test("a refused check says why in words", async ({ page, api }) => {
    icApi(api).on("POST", "/workspace/:ws/workflows/ic-recon/runs", () => ({
      status: 422,
      body: {
        message:
          "Set up how these two entities appear in each other's books first.",
        code: "counterparty_not_set",
      },
    }))
    await page.goto("/integrations/intercompany")
    await page.getByRole("button", { name: "Check balances" }).click()
    await expect(
      page.getByText(
        "Set up how these two entities appear in each other's books first."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
