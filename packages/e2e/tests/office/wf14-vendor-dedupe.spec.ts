import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-14 group vendor dedupe and duplicate bill check against the mocked API.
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
  basis: string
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
const KILIMO = {
  id: "p2",
  kind: "vendor",
  label: "Kilimo Tools",
  links: [
    link("l3", "e1", "Retail Ltd", "43", "suggested", "bank_hash"),
    link("l4", "e2", "Distribution Ltd", "SUP-0002", "suggested", "bank_hash"),
  ],
}
const sources = [
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T03:00:00Z",
  },
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T03:01:00Z",
  },
  {
    entity_id: "e3",
    entity_label: "Shops",
    status: "skipped",
    reason: "not_supported",
    as_of: null,
  },
]
const run = {
  group_run_id: "g1",
  status: "succeeded",
  sources,
  suggested_links: 2,
  candidates: [
    {
      vendor_party_id: "p1",
      vendor_label: "Mavuno Supplies",
      normalized_ref: "INV778",
      currency_ref: "KES",
      amount: "1500.00",
      bills: [
        {
          entity_id: "e1",
          record_id: "r1",
          ext_id: "61",
          label: "BILL/2026/0061",
          state: "posted",
        },
        {
          entity_id: "e2",
          record_id: "r2",
          ext_id: "ACC-PINV-2026-00001",
          label: "ACC-PINV-2026-00001",
          state: "submitted",
        },
      ],
      case_id: "c1",
    },
  ],
}
const summary = {
  group_run_id: "g1",
  status: "succeeded",
  candidates: 1,
  created_at: "2026-12-02T03:00:00Z",
}

/** Query strings of the group parties searches (the vendors list). */
const partyQueries: string[] = []

function vdApi(api: FakeApi, r = run) {
  partyQueries.length = 0
  return api
    .on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs", () =>
      list([summary])
    )
    .on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs/:id", () => ({
      data: r,
    }))
    .on("POST", "/workspace/:ws/workflows/vendor-dedupe/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/group/parties", ({ query }) => {
      partyQueries.push(query.toString())
      return list([KILIMO])
    })
    .on(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide",
      () => ({
        data: {
          ...KILIMO,
          links: KILIMO.links.map((l) => ({ ...l, status: "confirmed" })),
        },
      })
    )
}

test("group vendors: data age, duplicate bill with case, start a check", async ({
  page,
  api,
}) => {
  vdApi(api)
  await page.goto("/integrations/vendors")
  await expect(
    page.getByRole("heading", { name: "Group vendors", level: 1 })
  ).toBeVisible()
  const result = page.getByRole("region", { name: "Check result" })
  const age = result.getByTestId("entity-age")
  await expect(age.getByText("Retail Ltd")).toBeVisible()
  await expect(age.getByText("Not available")).toBeVisible()
  await expect(
    result.getByText("1 possible duplicate bills. Each one has a review case.")
  ).toBeVisible()
  await expect(result.getByText(/Sayla blocks nothing/)).toBeVisible()
  const dup = result.getByRole("list", { name: "Possible duplicate bills" })
  await expect(dup).toContainText("Mavuno Supplies · INV778")
  await expect(dup).toContainText("1500.00 KES")
  await expect(dup).toContainText("Retail Ltd · BILL/2026/0061")
  await expect(dup).toContainText("Distribution Ltd · ACC-PINV-2026-00001")
  await expect(dup.getByText("Review case open")).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Check suppliers and bills" }).click()
  await expect
    .poll(
      () =>
        api.callsTo("POST", "/workspace/:ws/workflows/vendor-dedupe/runs")
          .length
    )
    .toBe(1)
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/vendor-dedupe/runs"
  )[0]!
  expect(call.body).toEqual({})
  expect(call.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
})

test("suppliers to confirm: same bank account, confirm and reject with a reason", async ({
  page,
  api,
}) => {
  vdApi(api)
  await page.goto("/integrations/vendors")
  const links = page.getByRole("region", { name: "Suppliers to confirm" })
  await expect(links.getByText("Kilimo Tools")).toBeVisible()
  await expect(links.getByText("Same bank account").first()).toBeVisible()
  // the parties list asks for vendors with suggestions only
  expect(partyQueries[0]).toContain("kind=vendor")
  expect(partyQueries[0]).toContain("status=suggested")
  await expectFits(page)

  await links.getByRole("button", { name: "Same supplier" }).first().click()
  const decided = () =>
    api.callsTo(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide"
    )
  await expect.poll(() => decided().length).toBe(1)
  expect(decided()[0]!.body).toEqual({ decision: "confirm", ext_id: "43" })
  expect(decided()[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  await links.getByRole("button", { name: "Not the same" }).last().click()
  await links.getByPlaceholder("Why not the same?").fill("Different company")
  await links.getByRole("button", { name: "Save" }).click()
  await expect.poll(() => decided().length).toBe(2)
  expect(decided()[1]!.body).toEqual({
    decision: "reject",
    ext_id: "SUP-0002",
    reason: "Different company",
  })
})

test("a clean check says so; a running check waits", async ({ page, api }) => {
  vdApi(api, { ...run, suggested_links: 0, candidates: [] }).on(
    "GET",
    "/workspace/:ws/group/parties",
    () => list([])
  )
  await page.goto("/integrations/vendors")
  await expect(
    page.getByText("No supplier bill is booked twice across entities.")
  ).toBeVisible()
  await expect(page.getByText("Nothing to confirm.")).toBeVisible()
  await expectFits(page)

  vdApi(api, { ...run, status: "running", candidates: [] })
  await page.reload()
  await expect(page.getByText(/Reading each ERP/)).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Check suppliers and bills" })
  ).toBeDisabled()
})

test("a check that is done before the first poll still refreshes the suppliers list", async ({
  page,
  api,
}) => {
  let started = false
  vdApi(api)
    .on("GET", "/workspace/:ws/group/parties", () =>
      list(started ? [KILIMO] : [])
    )
    .on("POST", "/workspace/:ws/workflows/vendor-dedupe/runs", () => {
      started = true
      return { status: 202, body: { data: { group_run_id: "g2" } } }
    })
  await page.goto("/integrations/vendors")
  const links = page.getByRole("region", { name: "Suppliers to confirm" })
  await expect(links.getByText("Nothing to confirm.")).toBeVisible()

  // the new run reads as finished on its very first fetch: it never shows "running"
  await page.getByRole("button", { name: "Check suppliers and bills" }).click()
  await expect(links.getByText("Kilimo Tools")).toBeVisible()
})

test("no check yet shows how to start", async ({ page, api }) => {
  vdApi(api).on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs", () =>
    list([])
  )
  await page.goto("/integrations/vendors")
  await expect(page.getByText("No check yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/vendor-dedupe/runs", status: 403 },
      ],
    },
  })

  test("a refused check says why in words", async ({ page, api }) => {
    vdApi(api).on(
      "POST",
      "/workspace/:ws/workflows/vendor-dedupe/runs",
      () => ({
        status: 403,
        body: { message: "This action is unauthorized." },
      })
    )
    await page.goto("/integrations/vendors")
    await page
      .getByRole("button", { name: "Check suppliers and bills" })
      .click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
