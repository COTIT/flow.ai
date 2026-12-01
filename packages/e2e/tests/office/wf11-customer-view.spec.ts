import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-11 customer view across every ERP and the Y2 group customers against the mocked API.
// Shapes from contracts.md §16.5 / §16.11 (Sample data).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const link = (
  id: string,
  entity: string,
  label: string,
  ext: string,
  status: string,
  basis = "tax_id"
) => ({
  id,
  entity_id: entity,
  entity_label: label,
  ext_id: ext,
  match_basis: basis,
  status,
  decided_by: status === "suggested" ? null : { user_id: "u1", name: "Rita" },
  decided_at: status === "suggested" ? null : "2026-11-30T08:00:00Z",
})
const DUKA = {
  id: "p1",
  kind: "customer",
  label: "Duka Bora",
  links: [
    link("l1", "e1", "Retail Ltd", "7", "confirmed"),
    link("l2", "e2", "Distribution Ltd", "1042", "suggested"),
  ],
}
const run = {
  group_run_id: "g1",
  status: "partial",
  party: DUKA,
  date_from: "2026-11-01",
  date_to: "2026-11-30",
  sources: [
    {
      entity_id: "e1",
      entity_label: "Retail Ltd",
      status: "succeeded",
      reason: null,
      as_of: "2026-12-01T06:00:00Z",
    },
    {
      entity_id: "e2",
      entity_label: "Distribution Ltd",
      status: "failed",
      reason: "read_failed",
      as_of: "2026-12-01T06:01:00Z",
    },
  ],
  totals: [
    {
      entity_id: "e1",
      currency_ref: "KES",
      kind: "invoice",
      amount: "1160.50",
      count: 2,
    },
    {
      entity_id: "e1",
      currency_ref: null,
      kind: "delivery",
      amount: null,
      count: 1,
    },
  ],
  timeline: [
    {
      entity_id: "e1",
      kind: "invoice",
      record_id: "r1",
      ext_id: "5",
      label: "INV/2026/0005",
      doc_date: "2026-11-03",
      state: "posted",
      currency_ref: "KES",
      amount: "1160.50",
      link: null,
    },
  ],
}

function cvApi(api: FakeApi, party = DUKA) {
  return api
    .on("GET", "/workspace/:ws/group/parties", () => list([party]))
    .on("GET", "/workspace/:ws/workflows/customer-view/runs", () =>
      list([
        {
          group_run_id: "g1",
          status: "partial",
          party_id: "p1",
          party_label: "Duka Bora",
          date_from: "2026-11-01",
          date_to: "2026-11-30",
          created_at: "2026-12-01T06:00:00Z",
        },
      ])
    )
    .on("GET", "/workspace/:ws/workflows/customer-view/runs/:id", () => ({
      data: run,
    }))
    .on("POST", "/workspace/:ws/workflows/customer-view/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide",
      () => ({
        data: {
          ...party,
          links: party.links.map((l) => ({ ...l, status: "confirmed" })),
        },
      })
    )
    .on("POST", "/workspace/:ws/group/parties/scan", () => ({
      status: 202,
      body: { message: "ok" },
    }))
}

test("group customers: list, suggestions to confirm, scan now", async ({
  page,
  api,
}) => {
  cvApi(api)
  await page.goto("/customers/group")
  await expect(
    page.getByRole("heading", { name: "Group customers", level: 1 })
  ).toBeVisible()
  await expect(page.getByRole("link", { name: /Duka Bora/ })).toBeVisible()
  await expect(page.getByText("1 to confirm")).toBeVisible()
  await expect(page.getByText("in 1 entities")).toBeVisible()
  await page.getByRole("button", { name: "Find matches now" }).click()
  await expect(page.getByText(/Sayla is reading customer lists/)).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/group/parties/scan")[0]!.body
  ).toEqual({ kind: "customer" })
  await expectFits(page)
  await expectNoRawValues(page)
})

test("one customer: data age per entity, totals per currency, timeline; confirm a link", async ({
  page,
  api,
}) => {
  cvApi(api)
  await page.goto("/customers/group/p1")
  await expect(page.getByRole("heading", { name: "Duka Bora" })).toBeVisible()
  const age = page.getByTestId("entity-age")
  await expect(age.getByText("Retail Ltd")).toBeVisible()
  await expect(age.getByText("Could not read")).toBeVisible()
  await expect(page.getByRole("cell", { name: "1160.50 KES" })).toBeVisible()
  await expect(page.getByText(/INV\/2026\/0005/)).toBeVisible()
  await expect(page.getByText("Same tax id").first()).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Same customer" }).click()
  await expect
    .poll(
      () =>
        api.callsTo(
          "POST",
          "/workspace/:ws/group/parties/:party/links/:link/decide"
        ).length
    )
    .toBe(1)
  const decide = api.callsTo(
    "POST",
    "/workspace/:ws/group/parties/:party/links/:link/decide"
  )[0]!
  expect(decide.body).toEqual({ decision: "confirm", ext_id: "1042" })
  expect(decide.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  await page.getByLabel("From", { exact: true }).fill("2026-11-01")
  await page.getByLabel("To", { exact: true }).fill("2026-11-30")
  await page.getByRole("button", { name: "Show documents" }).click()
  await expect
    .poll(
      () =>
        api.callsTo("POST", "/workspace/:ws/workflows/customer-view/runs")
          .length
    )
    .toBe(1)
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/customer-view/runs"
  )[0]!
  expect(call.body).toEqual({
    party_id: "p1",
    date_from: "2026-11-01",
    date_to: "2026-11-30",
  })
  expect(call.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test("rejecting a suggestion asks why", async ({ page, api }) => {
  cvApi(api)
  await page.goto("/customers/group/p1")
  await page.getByRole("button", { name: "Not the same" }).click()
  await page
    .getByPlaceholder("Why not the same?")
    .fill("Different shop in Mombasa")
  await page.getByRole("button", { name: "Save" }).click()
  await expect
    .poll(
      () =>
        api.callsTo(
          "POST",
          "/workspace/:ws/group/parties/:party/links/:link/decide"
        ).length
    )
    .toBe(1)
  expect(
    api.callsTo(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide"
    )[0]!.body
  ).toEqual({
    decision: "reject",
    ext_id: "1042",
    reason: "Different shop in Mombasa",
  })
})

test("without a confirmed record the view asks to confirm one first", async ({
  page,
  api,
}) => {
  cvApi(api, {
    ...DUKA,
    links: [link("l2", "e2", "Distribution Ltd", "1042", "suggested")],
  }).on("GET", "/workspace/:ws/workflows/customer-view/runs", () => list([]))
  await page.goto("/customers/group/p1")
  await expect(
    page.getByText(/Confirm at least one record below/)
  ).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Show documents" })
  ).toHaveCount(0)
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/customer-view/runs", status: 422 },
      ],
    },
  })

  test("a refused view says why in words", async ({ page, api }) => {
    cvApi(api).on(
      "POST",
      "/workspace/:ws/workflows/customer-view/runs",
      () => ({
        status: 422,
        body: {
          message: "Ask for at most 366 days at a time.",
          errors: { date_to: ["Ask for at most 366 days at a time."] },
        },
      })
    )
    await page.goto("/customers/group/p1")
    await page.getByRole("button", { name: "Show documents" }).click()
    await expect(
      page.getByText("Ask for at most 366 days at a time.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
