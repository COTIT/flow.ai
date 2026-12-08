import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-18 vendor bank-detail change control against the mocked API.
// Shapes from contracts.md §16.6 / §16.11 (Sample data; last 4 characters only).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const entities = [
  {
    id: "e1",
    connection_id: "c1",
    provider: "odoo",
    scope_ref: "1",
    legal_name: "Manufacturing Ltd",
    functional_currency_ref: "KES",
    status: "active",
  },
  {
    id: "e2",
    connection_id: "c2",
    provider: "erpnext",
    scope_ref: "Dist",
    legal_name: "Distribution Ltd",
    functional_currency_ref: "KES",
    status: "active",
  },
]
const callback = {
  recorded_by: { user_id: "u2", name: "Rita Ops" },
  called_at: "2026-12-02T09:30:00Z",
  contact_name: "Jane at Mwanzo",
  outcome: "confirmed",
}
const bankCase = (over: Record<string, unknown> = {}) => ({
  id: "k1",
  workflow_key: "wf18_bank_change",
  pair_id: null,
  group_run_id: "g1",
  entity_id: "e1",
  subject_ref: "bank:e1:43:53",
  reason: "bank_details_changed",
  status: "open",
  read_run_id: "rr1",
  as_of: "2026-12-02T04:00:00Z",
  evidence: {
    record_ids: ["r1"],
    summary:
      "Bank details changed for Mwanzo Packaging in Manufacturing Ltd (Odoo): last 4 digits 0912 → 4471",
    vendor_label: "Mwanzo Packaging",
    before_last4: "0912",
    after_last4: "4471",
    others: [{ entity_id: "e2", last4: "0912" }],
    callbacks: [],
  },
  decisions: [],
  created_at: "2026-12-02T04:00:00Z",
  updated_at: "2026-12-02T04:00:00Z",
  title: "Mwanzo Packaging · Manufacturing Ltd",
  ...over,
})

/** Query strings of the review case lists. */
const caseQueries: string[] = []

function bankApi(api: FakeApi, cases = [bankCase()]) {
  caseQueries.length = 0
  return api
    .on("GET", "/workspace/:ws/review-cases", ({ query }) => {
      caseQueries.push(query.toString())
      return list(cases)
    })
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("POST", "/workspace/:ws/review-cases/:case/callbacks", () => ({
      status: 201,
      body: { data: { callback_id: "cb1" } },
    }))
    .on("POST", "/workspace/:ws/review-cases/:case/decide", () => ({
      data: bankCase({ status: "accepted" }),
    }))
}

test("a bank change shows last 4 before and after, and the other entities", async ({
  page,
  api,
}) => {
  bankApi(api)
  await page.goto("/integrations/bank-changes")
  await expect(
    page.getByRole("heading", { name: "Bank detail changes", level: 1 })
  ).toBeVisible()
  // The heading draws before the list asks: queries wait for the saved cache to be read first.
  await expect
    .poll(() => caseQueries[0])
    .toContain("workflow_key=wf18_bank_change")
  await expect(
    page.getByText("1 bank detail changes need a call-back.")
  ).toBeVisible()
  const card = page
    .getByRole("list", { name: "Bank detail changes" })
    .getByRole("listitem")
    .filter({ hasText: "Mwanzo Packaging" })
    .first()
  await expect(
    card.getByRole("heading", { name: "Mwanzo Packaging · Manufacturing Ltd" })
  ).toBeVisible()
  await expect(card).toContainText(
    "In Manufacturing Ltd, the last 4 characters changed from 0912 to 4471."
  )
  await expect(card).toContainText(
    "Distribution Ltd still holds an account ending 0912."
  )
  await expect(card.getByText("Call-back needed")).toBeVisible()
  await expect(card.getByText("No call-back recorded yet.")).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("record a call-back from the previous master data, then close the change", async ({
  page,
  api,
}) => {
  bankApi(api)
  await page.goto("/integrations/bank-changes")
  const form = page.getByRole("form", { name: "Record a call-back" })
  await expect(
    form.getByText(
      "Use the phone number from the vendor's previous master data."
    )
  ).toBeVisible()
  await form.getByLabel("Who answered").fill("Jane at Mwanzo")
  await form.getByLabel("Outcome").selectOption("confirmed")
  await form.getByRole("button", { name: "Record call-back" }).click()
  const calls = () =>
    api.callsTo("POST", "/workspace/:ws/review-cases/:case/callbacks")
  await expect.poll(() => calls().length).toBe(1)
  const body = calls()[0]!.body as Record<string, string>
  expect(body.contact_name).toBe("Jane at Mwanzo")
  expect(body.outcome).toBe("confirmed")
  expect(body.called_at).toMatch(/^\d{4}-\d{2}-\d{2}T/)
  expect(calls()[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
  await expect(page.getByText("Call-back recorded.")).toBeVisible()

  // another person closes it
  bankApi(api, [
    bankCase({ evidence: { ...bankCase().evidence, callbacks: [callback] } }),
  ])
  await page.reload()
  await expect(
    page.getByText(
      /Rita Ops called Jane at Mwanzo on .*: vendor confirmed the change\./
    )
  ).toBeVisible()
  await page.getByRole("button", { name: "Close this change" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Close change" })
    .click()
  const decided = () =>
    api.callsTo("POST", "/workspace/:ws/review-cases/:case/decide")
  await expect.poll(() => decided().length).toBe(1)
  expect(decided()[0]!.body).toMatchObject({
    decision: "accept",
    snapshot_seen: "rr1",
  })
  await expectFits(page)
})

test("no change yet; all closed", async ({ page, api }) => {
  bankApi(api, [])
  await page.goto("/integrations/bank-changes")
  await expect(page.getByText("No bank detail changes")).toBeVisible()
  await expectFits(page)
  bankApi(api, [bankCase({ status: "accepted" })])
  await page.reload()
  await expect(
    page.getByText("Every bank detail change is closed.")
  ).toBeVisible()
  await expect(
    page.getByRole("button", { name: "Close this change" })
  ).toHaveCount(0)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/review-cases/k1/decide", status: 409 },
        {
          url: "/v1/workspace/w1/review-cases?workflow_key=wf18_bank_change&page_size=200",
          status: 403,
        },
      ],
    },
  })

  test("closing without another person's call-back says why in words", async ({
    page,
    api,
  }) => {
    bankApi(api).on("POST", "/workspace/:ws/review-cases/:case/decide", () => ({
      status: 409,
      body: {
        message:
          "Record a confirming call-back by another person before closing this case.",
        code: "callback_required",
      },
    }))
    await page.goto("/integrations/bank-changes")
    await page.getByRole("button", { name: "Close this change" }).click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Close change" })
      .click()
    await expect(
      page.getByText(
        "Record a confirming call-back by another person before closing this case."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })

  test("a viewer without reconcile is told why", async ({ page, api }) => {
    bankApi(api).on("GET", "/workspace/:ws/review-cases", () => ({
      status: 403,
      body: { message: "This action is unauthorized." },
    }))
    await page.goto("/integrations/bank-changes")
    await expect(
      page.getByText(
        "You need the reconcile permission to see bank detail changes."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
