import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-13 intercompany bills in Flow (Sample data, contracts.md §16.11): HQ Ltd invoiced Mfg Ltd
// 1160.50 KES; the draft bill is sent for approval after a confirmation.

const ref = (s: string, t: string | null, label?: string) => ({
  source_id: s,
  target_id: t,
  ...(label ? { label } : {}),
})
const ready = {
  id: "b1",
  pair_id: "pr1",
  source_entity_id: "e1",
  target_entity_id: "e2",
  currency_ref: "KES",
  approval_request_id: null,
  execution: null,
  result_ext_id: null,
  as_of: "2026-12-02T09:00:00Z",
  created_at: "2026-12-02T09:00:00Z",
  updated_at: "2026-12-02T09:00:00Z",
  source_record_ext_id: "ACC-SINV-1",
  source_label: "ACC-SINV-1",
  target_provider: "netsuite",
  status: "draft",
  blocked_reasons: [],
  lines: [
    {
      source_line_ext_id: "l1",
      item: ref("ITEM-1", "ITEM-1-M", "Maize 50kg"),
      uom: ref("Nos", "Nos"),
      account: ref("Sales - HQ", "Purchases - MF"),
      qty: "10",
      price_unit: "116.05",
      subtotal: "1160.50",
    },
  ],
  amount: "1160.50",
  gate: { id: "W2-L6", passed: true },
}

function icApi(api: FakeApi, rows = [ready]) {
  return api
    .on("GET", "/workspace/:ws/workflows/ic-bills", () => list(rows))
    .on("GET", "/workspace/:ws/integrations/pairs", () =>
      list([
        {
          id: "pr1",
          workflow_key: "wf13_ic_bill",
          status: "active",
          source_connection_id: "c1",
        },
      ])
    )
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        { id: "e1", legal_name: "HQ Ltd" },
        { id: "e2", legal_name: "Mfg Ltd" },
      ],
    }))
}

test("sends a ready bill for approval from Flow after confirming", async ({
  page,
  api,
}) => {
  icApi(api).on("POST", "/workspace/:ws/workflows/ic-bills/:id/submit", () => ({
    data: { ...ready, status: "pending_approval", approval_request_id: "r1" },
  }))
  await page.goto("/integrations/ic-bills")
  await expectFrame(
    page,
    "Intercompany bills",
    "Send the intercompany bill for approval"
  )
  const card = page.getByTestId("ic-bill")
  await expect(card).toContainText("From HQ Ltd to Mfg Ltd (NetSuite)")
  await expect(card).toContainText("1160.50 KES before tax")
  await expectFits(page)
  await expectNoRawValues(page)

  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/ic-bills/:id/submit")[0]!.body
  ).toEqual({ target_entity_id: "e2", amount: "1160.50" })
})

test("no proposals yet: an empty state", async ({ page, api }) => {
  icApi(api, [])
  await page.goto("/integrations/ic-bills")
  await expect(page.getByText("No intercompany invoices yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("a refused submit", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/ic-bills/b1/submit", status: 409 },
      ],
    },
  })

  test("a changed proposal reads as a sentence", async ({ page, api }) => {
    icApi(api).on(
      "POST",
      "/workspace/:ws/workflows/ic-bills/:id/submit",
      () => ({
        status: 409,
        body: {
          message: "This proposal changed. Reload and check it again.",
          code: "proposal_state_changed",
        },
      })
    )
    await page.goto("/integrations/ic-bills")
    await page
      .getByTestId("ic-bill")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await expect(
      page.locator('[data-slot="notice"][data-variant="error"]')
    ).toContainText("This proposal changed. Reload and check it again.")
    await expectNoRawValues(page)
  })
})
