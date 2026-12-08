import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-16 intercompany orders in Flow, mocked API (contracts.md §16.11, Sample data: Mfg Ltd ordered
// 1160.50 KES from HQ Ltd). Same shared screen as Office; Flow adds its frame.

const ready = {
  id: "o1",
  pair_id: "pr1",
  source_entity_id: "e1",
  target_entity_id: "e2",
  source_record_ext_id: "PUR-ORD-1",
  source_label: "PUR-ORD-1",
  target_provider: "odoo",
  status: "draft",
  blocked_reasons: [],
  lines: [
    {
      source_line_ext_id: "l1",
      item: { source_id: "ITEM-1", target_id: "ITEM-1-H", label: "Maize 50kg" },
      uom: { source_id: "Nos", target_id: "Nos" },
      account: { source_id: null, target_id: null },
      qty: "10",
      price_unit: "116.05",
      subtotal: "1160.50",
    },
  ],
  currency_ref: "KES",
  amount: "1160.50",
  gate: { id: "W2-L11", passed: true },
  approval_request_id: null,
  execution: null,
  result_ext_id: null,
  as_of: "2026-12-02T09:00:00Z",
  created_at: "2026-12-02T09:00:00Z",
  updated_at: "2026-12-02T09:00:00Z",
}

function icApi(api: FakeApi, rows = [ready]) {
  return api
    .on("GET", "/workspace/:ws/workflows/ic-orders", () => list(rows))
    .on("GET", "/workspace/:ws/integrations/pairs", () =>
      list([{ id: "pr1", workflow_key: "wf16_ic_order", status: "active" }])
    )
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        { id: "e1", legal_name: "Mfg Ltd" },
        { id: "e2", legal_name: "HQ Ltd" },
      ],
    }))
    .on("POST", "/workspace/:ws/workflows/ic-orders/:id/submit", () => ({
      data: { ...ready, status: "pending_approval", approval_request_id: "r1" },
    }))
}

test("Flow: an intercompany order is sent for approval from its card", async ({
  page,
  api,
}) => {
  icApi(api)
  await page.goto("/integrations/ic-orders")
  await expectFrame(
    page,
    "Intercompany orders",
    "Read the intercompany purchase orders now"
  )
  const card = page.getByTestId("ic-order")
  await expect(card).toContainText("From Mfg Ltd to HQ Ltd (Odoo)")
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
    api.callsTo("POST", "/workspace/:ws/workflows/ic-orders/:id/submit")[0]!
      .body
  ).toEqual({ target_entity_id: "e2", amount: "1160.50" })
})

test("Flow: no intercompany order yet shows the empty state", async ({
  page,
  api,
}) => {
  icApi(api, [])
  await page.goto("/integrations/ic-orders")
  await expect(
    page.getByText("No intercompany purchase orders yet")
  ).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/ic-orders/o1/submit", status: 422 },
      ],
    },
  })

  test("Flow: a refused submit reads as a sentence", async ({ page, api }) => {
    icApi(api).on(
      "POST",
      "/workspace/:ws/workflows/ic-orders/:id/submit",
      () => ({
        status: 422,
        body: {
          message: "Writing to Odoo for this workflow is not verified yet.",
          code: "gate_not_passed",
        },
      })
    )
    await page.goto("/integrations/ic-orders")
    await page.getByRole("button", { name: "Send for approval" }).click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await expect(
      page.locator('[data-slot="notice"][data-variant="error"]')
    ).toContainText("Writing to Odoo for this workflow is not verified yet.")
    await expectNoRawValues(page)
  })
})
