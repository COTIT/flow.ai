import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-20 group receivables against the mocked API. Shapes from contracts.md §16.11 (Sample data:
// Retail Ltd received 500.00 KES from Duka Bora that probably pays Distribution Ltd's invoice;
// Duka Bora owes 1660.50 KES and 120.00 USD across two entities).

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
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T09:00:01Z",
  },
]
const single = {
  party_id: "p1",
  party_label: "Duka Bora",
  payment: {
    entity_id: "e1",
    record_id: "r1",
    ext_id: "11",
    label: "PBNK1/2026/00011",
    amount: "500.00",
    unapplied: "500.00",
    currency_ref: "KES",
  },
  invoices: [
    {
      entity_id: "e2",
      record_id: "r2",
      ext_id: "ACC-SINV-2026-00001",
      label: "ACC-SINV-2026-00001",
      open: "500.00",
    },
  ],
  state: "single",
  case_id: "c1",
}
const ambiguous = {
  ...single,
  payment: {
    ...single.payment,
    record_id: "r3",
    ext_id: "13",
    label: "PBNK1/2026/00013",
    amount: "90.00",
    unapplied: "90.00",
  },
  invoices: [
    { ...single.invoices[0]!, record_id: "r4", label: "ACC-SINV-2026-00003" },
    { ...single.invoices[0]!, record_id: "r5", label: "ACC-SINV-2026-00004" },
  ],
  state: "ambiguous",
  case_id: null,
}
const run = {
  group_run_id: "g1",
  status: "succeeded",
  party_id: null,
  as_of: null,
  sources,
  unapplied_label: "documented contract only",
  matches: [single, ambiguous],
}
const statement = {
  party: DUKA,
  as_of: "2026-12-02",
  group_run_id: "g1",
  sources,
  per_currency: [
    {
      currency_ref: "KES",
      buckets: {
        "0-30": "1160.50",
        "31-60": "0",
        "61-90": "500.00",
        "91+": "0",
      },
      total: "1660.50",
      items: [
        {
          entity_id: "e2",
          ext_id: "ACC-SINV-2026-00001",
          label: "ACC-SINV-2026-00001",
          doc_date: "2026-08-24",
          due_date: "2026-09-23",
          open: "500.00",
          days: 70,
        },
        {
          entity_id: "e1",
          ext_id: "5",
          label: "INV/2026/0005",
          doc_date: "2026-10-18",
          due_date: "2026-11-17",
          open: "1160.50",
          days: 15,
        },
      ],
    },
    {
      currency_ref: "USD",
      buckets: { "0-30": "0", "31-60": "0", "61-90": "0", "91+": "120.00" },
      total: "120.00",
      items: [
        {
          entity_id: "e2",
          ext_id: "ACC-SINV-2026-00002",
          label: "ACC-SINV-2026-00002",
          doc_date: "2026-08-04",
          due_date: null,
          open: "120.00",
          days: 120,
        },
      ],
    },
  ],
}

function arApi(api: FakeApi, st: unknown = statement) {
  return api
    .on("GET", "/workspace/:ws/group/parties", () => list([DUKA]))
    .on("POST", "/workspace/:ws/workflows/group-ar/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/workflows/group-ar/runs/:id", () => ({
      data: run,
    }))
    .on("GET", "/workspace/:ws/workflows/group-ar/statements/:party", () => ({
      data: st,
    }))
}

test("group receivables: a payment probably for another entity's invoice opens a case", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/finance/group-receivables")
  await expect(
    page.getByRole("heading", { name: "Group receivables", level: 1 })
  ).toBeVisible()
  await page.getByRole("button", { name: "Check payments now" }).click()
  const result = page.getByRole("region", { name: "Payment check" })
  await expect(
    result.getByTestId("entity-age").getByText("Distribution Ltd")
  ).toBeVisible()
  const matches = result.getByRole("list", { name: "Payments to look at" })
  await expect(matches).toContainText(
    "Payment PBNK1/2026/00011: 500.00 KES not applied, received by Retail Ltd"
  )
  await expect(matches).toContainText(
    "Probably for Distribution Ltd's invoice ACC-SINV-2026-00001"
  )
  await expect(matches.getByText("Review case open")).toBeVisible()
  await expect(matches.getByText("Several invoices match")).toBeVisible()
  await expect(
    matches.getByRole("list", { name: "Possible invoices" })
  ).toContainText("Distribution Ltd · invoice ACC-SINV-2026-00004")
  await expect(result.getByText(/not proven on a live account/)).toBeVisible()
  const start = api.callsTo("POST", "/workspace/:ws/workflows/group-ar/runs")
  expect(start[0]!.body).toEqual({})
  expect(start[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expectFits(page)
  await expectNoRawValues(page)
})

test("one group statement per customer, aged per currency", async ({
  page,
  api,
}) => {
  arApi(api)
  await page.goto("/finance/group-receivables")
  await page.getByRole("link", { name: /Duka Bora/ }).click()
  await expect(page.getByRole("heading", { name: "Duka Bora" })).toBeVisible()
  const st = page.getByRole("region", { name: "Statement" })
  const cur = st.getByRole("list", { name: "Open invoices per currency" })
  await expect(cur).toContainText("Open 1660.50 KES")
  await expect(cur).toContainText("Open 120.00 USD")
  const kes = cur.getByRole("listitem").filter({ hasText: "Open 1660.50 KES" })
  await expect(kes.getByText("61–90 days")).toBeVisible()
  await expect(kes.getByRole("list", { name: "Open invoices" })).toContainText(
    "Distribution Ltd · ACC-SINV-2026-00001"
  )
  await expect(kes.getByText("70 days past due")).toBeVisible()
  await expect(page.getByText(/no currency is converted/)).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Read now" }).click()
  const runs = () =>
    api.callsTo("POST", "/workspace/:ws/workflows/group-ar/runs")
  await expect.poll(() => runs().length).toBe(1)
  expect(runs()[0]!.body).toEqual({ party_id: "p1" })
})

test("before the first read the statement says what to do", async ({
  page,
  api,
}) => {
  arApi(api, {
    ...statement,
    group_run_id: null,
    sources: [],
    per_currency: [],
  })
  await page.goto("/finance/group-receivables/p1")
  await expect(page.getByText(/No statement yet/)).toBeVisible()
  await expect(page.getByRole("button", { name: "Read now" })).toBeEnabled()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/group-ar/statements/p9",
          status: 404,
        },
      ],
    },
  })

  test("an unknown customer says so in words", async ({ page, api }) => {
    arApi(api).on(
      "GET",
      "/workspace/:ws/workflows/group-ar/statements/:party",
      () => ({ status: 404, body: { message: "Not found." } })
    )
    await page.goto("/finance/group-receivables/p9")
    await expect(page.getByText("This was not found.")).toBeVisible()
    await expectNoRawValues(page)
  })
})
