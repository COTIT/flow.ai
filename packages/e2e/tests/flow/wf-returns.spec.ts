import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-22 customer returns in Flow, mocked API (contracts.md §16.11, Sample data: Shop Ltd sold
// invoice INV/2026/1042, Depot Ltd holds the stock; 10 of 30 bags come back).

const entity = (id: string, provider: string, name: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: id,
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const step = (over: Record<string, unknown>) => ({
  step: "return_receipt",
  entity_id: "e2",
  entity_label: "Depot Ltd",
  provider: "erpnext",
  status: "pending",
  gate: { id: "W2-L13", passed: false },
  execution: null,
  result_ext_id: null,
  ...over,
})
const proposal = {
  id: "rp1",
  sale_entity_id: "e1",
  sale_entity_label: "Shop Ltd",
  stock_entity_id: "e2",
  stock_entity_label: "Depot Ltd",
  invoice_ext_id: "1042",
  invoice_label: "INV/2026/1042",
  lines: [
    {
      invoice_line_ext_id: "10421",
      item: { source_id: "3", target_id: "MAIZE-50", label: "Maize 50kg" },
      uom: "1",
      qty: "10",
      invoiced_qty: "30",
      price_unit: "33.335",
      amount: "333.35",
    },
  ],
  currency_ref: "KES",
  amount: "333.35",
  status: "draft",
  blocked_reasons: [],
  approval_request_id: null,
  requested_by: { user_id: "u1", name: "Rita" },
  steps: [
    step({}),
    step({
      step: "credit_note",
      entity_id: "e1",
      entity_label: "Shop Ltd",
      provider: "odoo",
      status: "waiting",
    }),
  ],
  as_of: "2026-12-03T08:00:00Z",
  created_at: "2026-12-03T08:00:00Z",
  updated_at: "2026-12-03T08:00:00Z",
}

function returnsApi(api: FakeApi, rows = [proposal]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        entity("e1", "odoo", "Shop Ltd"),
        entity("e2", "erpnext", "Depot Ltd"),
      ],
    }))
    .on("GET", "/workspace/:ws/workflows/returns", () => list(rows))
    .on("POST", "/workspace/:ws/workflows/returns/:id/submit", () => ({
      data: {
        ...proposal,
        status: "pending_approval",
        approval_request_id: "r1",
      },
    }))
}

test("Flow: a drafted return is sent for approval", async ({ page, api }) => {
  returnsApi(api)
  await page.goto("/integrations/returns")
  await expectFrame(
    page,
    "Customer returns",
    "Start a return for invoice INV/2026/1042"
  )
  const card = page.getByTestId("return-proposal")
  await expect(card.getByText("Maize 50kg: 10 of 30")).toBeVisible()
  await expect(card.getByText("Credit note total KES 333.35")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/returns/:id/submit")[0]!.body
  ).toEqual({ target_entity_ids: ["e2", "e1"] })
})

test("Flow: no return yet shows the empty state", async ({ page, api }) => {
  returnsApi(api, [])
  await page.goto("/integrations/returns")
  await expect(page.getByText("No return yet")).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/returns/rp1/submit", status: 422 },
      ],
    },
  })

  test("Flow: a refused submit says why in words", async ({ page, api }) => {
    returnsApi(api).on(
      "POST",
      "/workspace/:ws/workflows/returns/:id/submit",
      () => ({
        status: 422,
        body: {
          message: "Writing to ERPNext for this workflow is not verified yet.",
          code: "gate_not_passed",
        },
      })
    )
    await page.goto("/integrations/returns")
    await page
      .getByTestId("return-proposal")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await expect(
      page.getByText(
        "Writing to ERPNext for this workflow is not verified yet."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
