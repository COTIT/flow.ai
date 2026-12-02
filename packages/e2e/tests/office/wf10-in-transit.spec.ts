import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-10 intercompany in-transit tracker against the mocked API.
// Shapes from contracts.md §16.11 (Sample data).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const entity = (id: string, name: string, provider: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: "1",
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const ENTITIES = [
  entity("e1", "Retail Ltd", "odoo"),
  entity("e2", "Distribution Ltd", "erpnext"),
]
const RULE = {
  id: "r1",
  entity_id: "e1",
  counterparty_entity_id: "e2",
  link_rule: "ref_template",
  template: "{shipment}",
  window_days: 7,
}
const sources = [
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T05:01:00Z",
  },
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T05:00:00Z",
  },
]
const line = (
  shipment: string,
  item: string,
  q: [string, string, string],
  days: number,
  late: boolean,
  state: string,
  extra: Partial<{ case_id: string; item_party_id: string | null }> = {}
) => ({
  entity_id: "e1",
  counterparty_entity_id: "e2",
  shipment_label: shipment,
  item_label: item,
  item_party_id: "p1",
  shipped_on: "2026-11-20",
  shipped_qty: q[0],
  received_qty: q[1],
  open_qty: q[2],
  days_in_transit: days,
  late,
  state,
  case_id: null,
  ...extra,
})
const LINES = [
  line(
    "WH/OUT/00021",
    "Maize flour 2kg",
    ["10", "6", "4"],
    12,
    true,
    "partly_received",
    { case_id: "c1" }
  ),
  line(
    "WH/OUT/00023",
    "Cooking oil 1L",
    ["4", "5", "0"],
    10,
    false,
    "over_received",
    { case_id: "c2" }
  ),
  line("WH/OUT/00025", "Sugar 1kg", ["3", "0", "3"], 6, false, "open", {
    item_party_id: null,
  }),
]
const run = {
  group_run_id: "g1",
  status: "succeeded",
  as_of: "2026-12-02",
  sources,
  counts: {
    open: 1,
    partly_received: 1,
    received: 0,
    over_received: 1,
    unlinked: 0,
    ambiguous: 0,
  },
  lines: LINES,
}
const summary = {
  group_run_id: "g1",
  status: "succeeded",
  as_of: "2026-12-02",
  late: 1,
  created_at: "2026-12-02T05:00:00Z",
}

/** `state` query of each run read. */
const stateQueries: (string | null)[] = []

function itApi(api: FakeApi, r = run, rules = [RULE]) {
  stateQueries.length = 0
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: ENTITIES }))
    .on("GET", "/workspace/:ws/group/in-transit-rules", () => ({ data: rules }))
    .on("POST", "/workspace/:ws/group/in-transit-rules", () => ({
      message: "ok",
    }))
    .on("GET", "/workspace/:ws/workflows/in-transit/runs", () =>
      list([summary])
    )
    .on("GET", "/workspace/:ws/workflows/in-transit/runs/:id", ({ query }) => {
      const state = query.get("state")
      stateQueries.push(state)
      return {
        data: state
          ? { ...r, lines: r.lines.filter((l) => l.state === state) }
          : r,
      }
    })
    .on("POST", "/workspace/:ws/workflows/in-transit/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
}

test("in transit: data age, late and over-received lines, filter, start a check", async ({
  page,
  api,
}) => {
  itApi(api)
  await page.goto("/integrations/in-transit")
  await expect(
    page.getByRole("heading", { name: "In transit", level: 1 })
  ).toBeVisible()
  const result = page.getByRole("region", { name: "In transit" })
  const age = result.getByTestId("entity-age")
  await expect(age.getByText("Retail Ltd")).toBeVisible()
  await expect(age.getByText("Distribution Ltd")).toBeVisible()
  await expect(
    result.getByText(
      "1 lines are late. Each late shipment has a review case on the receiving entity."
    )
  ).toBeVisible()
  await expect(result.getByText(/Sayla books nothing/)).toBeVisible()
  const lines = result.getByRole("list", { name: "Shipped lines" })
  const maize = lines.getByRole("listitem").filter({ hasText: "WH/OUT/00021" })
  await expect(maize).toContainText("Maize flour 2kg")
  await expect(maize).toContainText("Retail Ltd → Distribution Ltd")
  await expect(maize).toContainText("Shipped 10 · received 6 · open 4")
  await expect(maize).toContainText("12 days in transit")
  await expect(maize.getByText("Partly received")).toBeVisible()
  await expect(maize.getByText("Late", { exact: true })).toBeVisible()
  await expect(maize.getByText("Review case open")).toBeVisible()
  const oil = lines.getByRole("listitem").filter({ hasText: "WH/OUT/00023" })
  await expect(oil.getByText("More received than shipped")).toBeVisible()
  const sugar = lines.getByRole("listitem").filter({ hasText: "WH/OUT/00025" })
  await expect(sugar).toContainText("Not linked to a group item")
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  // filter by state asks the API
  await result
    .getByRole("button", { name: "More received than shipped · 1" })
    .click()
  await expect(lines.getByRole("listitem")).toHaveCount(1)
  expect(stateQueries).toContain("over_received")

  // start a check for one entity as of a period end
  const check = page.getByRole("form", { name: "Check what is on the way" })
  await check.getByLabel("Entity").selectOption({ label: "Distribution Ltd" })
  await check.getByLabel("As of").fill("2026-11-30")
  await check.getByRole("button", { name: "Check now" }).click()
  const posts = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/in-transit/runs")
  await expect.poll(() => posts().length).toBe(1)
  expect(posts()[0]!.body).toEqual({ entity_id: "e2", as_of: "2026-11-30" })
  expect(posts()[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test("rules: add a direction, template needs {shipment}, save full replace", async ({
  page,
  api,
}) => {
  itApi(api, run, [])
  await page.goto("/integrations/in-transit")
  const form = page.getByRole("form", { name: "Who ships to whom" })
  await expect(form.getByText("No rule yet.")).toBeVisible()
  // no rule: no check form yet
  await expect(
    page.getByRole("form", { name: "Check what is on the way" })
  ).toHaveCount(0)
  await form.getByRole("button", { name: "Add a direction" }).click()
  await form.getByLabel("Receipt reference").fill("IC")
  await expect(form.getByText(/Check each line/)).toBeVisible()
  await expect(form.getByRole("button", { name: "Save rules" })).toBeDisabled()
  await form.getByLabel("Receipt reference").fill("IC {shipment}")
  await form.getByLabel("Days on the way").fill("10")
  await expectFits(page)
  await form.getByRole("button", { name: "Save rules" }).click()
  const saves = () =>
    api.callsTo("POST", "/workspace/:ws/group/in-transit-rules")
  await expect.poll(() => saves().length).toBe(1)
  expect(saves()[0]!.body).toEqual({
    rules: [
      {
        entity_id: "e1",
        counterparty_entity_id: "e2",
        link_rule: "ref_template",
        template: "IC {shipment}",
        window_days: 10,
      },
    ],
  })
  await expect(page.getByText("Rules saved.")).toBeVisible()
  await expectNoRawValues(page)
})

test("nothing late says so; a running check waits; no check yet shows how", async ({
  page,
  api,
}) => {
  itApi(api, {
    ...run,
    counts: {
      ...run.counts,
      partly_received: 0,
      over_received: 0,
      received: 2,
    },
    lines: [
      line(
        "WH/OUT/00026",
        "Cooking oil 1L",
        ["2", "2", "0"],
        9,
        false,
        "received"
      ),
    ],
  })
  await page.goto("/integrations/in-transit")
  await expect(
    page.getByText("Nothing is past its transit window.")
  ).toBeVisible()
  await expectFits(page)

  itApi(api, { ...run, status: "running", lines: [] })
  await page.reload()
  await expect(page.getByText(/Reading each ERP/)).toBeVisible()
  await expect(page.getByRole("button", { name: "Check now" })).toBeDisabled()

  itApi(api).on("GET", "/workspace/:ws/workflows/in-transit/runs", () =>
    list([])
  )
  await page.reload()
  await expect(page.getByText("No check yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/in-transit/runs", status: 422 },
      ],
    },
  })

  test("a refused check says why in words", async ({ page, api }) => {
    itApi(api).on("POST", "/workspace/:ws/workflows/in-transit/runs", () => ({
      status: 422,
      body: {
        message: "This entity is paused. Turn it on in group settings first.",
        code: "entity_not_active",
      },
    }))
    await page.goto("/integrations/in-transit")
    await page.getByRole("button", { name: "Check now" }).click()
    await expect(
      page.getByText(
        "This entity is paused. Turn it on in group settings first."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
