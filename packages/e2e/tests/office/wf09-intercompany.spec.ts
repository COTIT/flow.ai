import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-09 intercompany reconciliation and the Y1 entity registry against the mocked API.
// Shapes from contracts.md §16.4 / §16.11 (Sample data).

const HQ = {
  id: "e1",
  connection_id: "k1",
  provider: "netsuite",
  scope_ref: "1",
  legal_name: "HQ Inc",
  functional_currency_ref: "USD",
  status: "active",
}
const MFG = {
  ...HQ,
  id: "e2",
  connection_id: "k2",
  provider: "odoo",
  scope_ref: "3",
  legal_name: "Mfg Ltd",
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
const run = {
  group_run_id: "g1",
  status: "partial",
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
    {
      entity_id: "e2",
      entity_label: "Mfg Ltd",
      status: "partial",
      reason: "row_ceiling",
      as_of: "2026-11-01T08:01:00Z",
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
  lines: [
    {
      side: "a",
      record_id: "x1",
      ext_id: "7:1",
      label: "INV/2026/0042",
      doc_date: "2026-10-28",
      currency_ref: "USD",
      amount: "1250.00",
      ref: "INV/2026/0042",
      result: "unmatched",
      match_no: null,
      case_id: "c1",
    },
    {
      side: "b",
      record_id: "x2",
      ext_id: "55",
      label: "BILL/2026/0010",
      doc_date: "2026-10-12",
      currency_ref: "USD",
      amount: "-39950.00",
      ref: "INV/2026/0040",
      result: "matched",
      match_no: 1,
      case_id: null,
    },
  ],
}

function icApi(api: FakeApi, entities = [HQ, MFG]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("GET", "/workspace/:ws/workflows/ic-recon/runs", () =>
      list([
        {
          group_run_id: "g1",
          status: "partial",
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

test("shows each entity's data age, the net per currency and the differences", async ({
  page,
  api,
}) => {
  icApi(api)
  await page.goto("/integrations/intercompany")
  await expect(
    page.getByRole("heading", { name: "Intercompany balances", level: 1 })
  ).toBeVisible()
  const age = page.getByTestId("entity-age")
  await expect(age.getByText("HQ Inc")).toBeVisible()
  await expect(age.getByText("Too many lines, first part only")).toBeVisible()
  await expect(page.getByRole("cell", { name: "1250.00" })).toBeVisible()
  await expect(
    page.getByText("1 lines need a look. Each one has a review case.")
  ).toBeVisible()
  await expect(page.getByText("Review case open")).toBeVisible()
  await expect(
    page.getByText(/after the period end appear only when they match/)
  ).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByLabel("Period end").fill("2026-10-31")
  await page.getByRole("button", { name: "Check balances" }).click()
  await expect
    .poll(
      () => api.callsTo("POST", "/workspace/:ws/workflows/ic-recon/runs").length
    )
    .toBe(1)
  const call = api.callsTo("POST", "/workspace/:ws/workflows/ic-recon/runs")[0]!
  expect(call.body).toEqual({
    entity_id: "e1",
    counterparty_entity_id: "e2",
    period_end: "2026-10-31",
  })
  expect(call.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test.describe("setup missing", () => {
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

test("with fewer than two entities the screen points to setup", async ({
  page,
  api,
}) => {
  icApi(api, [HQ])
  await page.goto("/integrations/intercompany")
  await expect(page.getByText("Add your group entities first")).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Set up group entities" })
  ).toBeVisible()
  await expectFits(page)
})

test("group entities: edit, save and declare a counterparty", async ({
  page,
  api,
}) => {
  icApi(api)
    .on("GET", "/workspace/:ws/integrations/connections", () =>
      list([
        { id: "k1", provider: "netsuite", label: "NetSuite HQ" },
        { id: "k2", provider: "odoo", label: "Odoo Mfg" },
      ])
    )
    .on("POST", "/workspace/:ws/group/entities", () => ({ message: "ok" }))
    .on("GET", "/workspace/:ws/group/entities/:id/counterparties", () => ({
      data: [],
    }))
    .on("POST", "/workspace/:ws/group/entities/:id/counterparties", () => ({
      message: "ok",
    }))
  await page.goto("/settings/integrations/entities")
  await expect(
    page.getByRole("heading", { name: "Group entities", level: 1 })
  ).toBeVisible()
  await expect(page.getByLabel("Legal name").first()).toHaveValue("HQ Inc")
  await page.getByLabel("Legal name").first().fill("HQ Group Inc")
  await page.getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Saved.")).toBeVisible()
  const saved = api.callsTo("POST", "/workspace/:ws/group/entities")[0]!
    .body as {
    entities: { legal_name: string; status: string }[]
  }
  expect(saved.entities.map((e) => e.legal_name)).toEqual([
    "HQ Group Inc",
    "Mfg Ltd",
  ])

  await page.getByRole("button", { name: "Counterparties" }).first().click()
  const cp = page.getByRole("region", { name: "Counterparties" })
  await cp.getByRole("button", { name: "Add counterparty" }).click()
  await cp.getByLabel("Partner id in this ERP").fill("77")
  await cp.getByLabel("Receivable account").fill("121")
  await cp.getByRole("button", { name: "Save" }).click()
  await expect(cp.getByText("Saved.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/group/entities/:id/counterparties")[0]!
      .body
  ).toEqual({
    counterparties: [
      {
        counterparty_entity_id: "e2",
        partner_ext_id: "77",
        receivable_account_ref: "121",
        payable_account_ref: null,
      },
    ],
  })
  await expectFits(page)
  await expectNoRawValues(page)
})
