import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-18 bank detail changes in Flow (Sample data, contracts.md §16.6 / §16.11; last 4 only).
// The assistant lists open changes by voice; call-backs are recorded on the screen.

const entities = [
  { id: "e1", legal_name: "Manufacturing Ltd", status: "active" },
  { id: "e2", legal_name: "Distribution Ltd", status: "active" },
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
    summary: "Bank details changed for Mwanzo Packaging",
    vendor_label: "Mwanzo Packaging",
    before_last4: "0912",
    after_last4: "4471",
    others: [{ entity_id: "e2", last4: "0912" }],
    callbacks: [callback],
  },
  decisions: [],
  created_at: "2026-12-02T04:00:00Z",
  updated_at: "2026-12-02T04:00:00Z",
  title: "Mwanzo Packaging · Manufacturing Ltd",
  ...over,
})

function bankApi(api: FakeApi, cases = [bankCase()]) {
  return api
    .on("GET", "/workspace/:ws/review-cases", () => list(cases))
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: entities }))
    .on("POST", "/workspace/:ws/review-cases/:case/decide", () => ({
      data: bankCase({ status: "accepted" }),
    }))
}

test("closes a called-back change from Flow after confirming", async ({
  page,
  api,
}) => {
  bankApi(api)
  await page.goto("/integrations/bank-changes")
  await expectFrame(
    page,
    "Bank detail changes",
    "Which bank detail changes need a call-back?"
  )
  await expect(
    page.getByText("1 bank detail changes need a call-back.")
  ).toBeVisible()
  await expect(page.getByText(/changed from 0912 to 4471/)).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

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
})

test("no change yet: an empty state", async ({ page, api }) => {
  bankApi(api, [])
  await page.goto("/integrations/bank-changes")
  await expect(page.getByText("No bank detail changes")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/review-cases?workflow_key=wf18_bank_change&page_size=200",
          status: 403,
        },
      ],
    },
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
