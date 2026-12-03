import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-22 customer returns against the mocked API. Shapes from contracts.md §16.11 (Sample data:
// Shop Ltd sold invoice INV/2026/1042, Depot Ltd holds the stock; 10 of 30 bags come back).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const entity = (id: string, provider: string, name: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: id,
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const ENTITIES = [
  entity("e1", "odoo", "Shop Ltd"),
  entity("e2", "erpnext", "Depot Ltd"),
]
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
const credit = (over: Record<string, unknown>) =>
  step({
    step: "credit_note",
    entity_id: "e1",
    entity_label: "Shop Ltd",
    provider: "odoo",
    status: "waiting",
    ...over,
  })
const proposal = (over: Record<string, unknown> = {}) => ({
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
  steps: [step({}), credit({})],
  as_of: "2026-12-03T08:00:00Z",
  created_at: "2026-12-03T08:00:00Z",
  updated_at: "2026-12-03T08:00:00Z",
  ...over,
})
const execution = (over: Record<string, unknown>) => ({
  id: "x1",
  status: "awaiting_reconciliation",
  phase: "verifying",
  reason: null,
  resolution: null,
  error_class: "transient",
  error_message: null,
  target_ref: null,
  verified: false,
  updated_at: "2026-12-03T08:00:00Z",
  ...over,
})

function returnsApi(api: FakeApi, rows = [proposal()]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: ENTITIES }))
    .on("GET", "/workspace/:ws/workflows/returns", () => list(rows))
    .on("POST", "/workspace/:ws/workflows/returns", () => ({
      status: 201,
      body: { data: proposal() },
    }))
    .on("POST", "/workspace/:ws/workflows/returns/:id/submit", () => ({
      data: proposal({ status: "pending_approval", approval_request_id: "r1" }),
    }))
}

test("propose a return from an invoice, check the draft, send it for approval", async ({
  page,
  api,
}) => {
  returnsApi(api)
  await page.goto("/integrations/returns")
  await expect(
    page.getByRole("heading", { name: "Customer returns", level: 1 })
  ).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  const form = page.getByRole("form", { name: "New return" })
  const save = form.getByRole("button", {
    name: "Check invoice and save draft",
  })
  await expect(save).toBeDisabled()
  await form.getByLabel("Sold by").selectOption({ label: "Shop Ltd · Odoo" })
  await form
    .getByLabel("Goods go back to")
    .selectOption({ label: "Depot Ltd · ERPNext" })
  await form.getByLabel("Invoice number").fill("1042")
  await form.getByLabel("Item or invoice line 1").fill("Maize 50kg")
  await form.getByLabel("Quantity 1").fill("10")
  await save.click()
  await expect(page.getByText(/Draft saved/)).toBeVisible()
  const made = api.callsTo("POST", "/workspace/:ws/workflows/returns")
  expect(made[0]!.body).toEqual({
    sale_entity_id: "e1",
    stock_entity_id: "e2",
    invoice_ext_id: "1042",
    lines: [{ invoice_line_ext_id: "Maize 50kg", qty: "10" }],
  })
  expect(made[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  const card = page.getByTestId("return-proposal").first()
  await expect(
    card.getByRole("heading", { name: "Return from invoice INV/2026/1042" })
  ).toBeVisible()
  await expect(card.getByText("Draft")).toBeVisible()
  await expect(card.getByText("Maize 50kg: 10 of 30")).toBeVisible()
  await expect(card.getByText("Credit note total KES 333.35")).toBeVisible()
  const steps = card.getByTestId("return-step")
  await expect(steps.nth(0)).toContainText(
    "Return receipt · Depot Ltd · ERPNext"
  )
  await expect(steps.nth(0)).toContainText("Ready")
  await expect(steps.nth(1)).toContainText("Credit note · Shop Ltd · Odoo")
  await expect(steps.nth(1)).toContainText("Waits for the goods")
  await expect(
    steps.nth(0).getByText(/Writing to ERPNext is not verified yet/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await card.getByRole("button", { name: "Send for approval" }).click()
  const dialog = page.getByRole("alertdialog")
  await expect(dialog).toContainText(
    "The credit note of KES 333.35 in Shop Ltd follows only after the goods are received."
  )
  await dialog.getByRole("button", { name: "Send for approval" }).click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  const sent = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/returns/:id/submit"
  )
  expect(sent[0]!.body).toEqual({ target_entity_ids: ["e2", "e1"] })
  await expectFits(page)
})

test("blocked, waiting for the goods, and no credit after a failed receipt read as sentences", async ({
  page,
  api,
}) => {
  returnsApi(api, [
    proposal({
      status: "blocked",
      blocked_reasons: [
        { code: "unmapped", entity: "item", source_id: "3" },
        { code: "unmapped", entity: "item", source_id: "4" },
        { code: "counterparty_not_set" },
      ],
    }),
    proposal({
      id: "rp2",
      status: "executing",
      approval_request_id: "r2",
      steps: [
        step({
          status: "executing",
          gate: { id: "W2-L13", passed: true },
          execution: execution({
            error_message:
              "The return receipt is in the stock ERP and waits to be booked in there. Sayla makes the credit note once the goods are received.",
          }),
        }),
        credit({ gate: { id: "W2-L13", passed: true } }),
      ],
    }),
    proposal({
      id: "rp3",
      status: "failed",
      approval_request_id: "r3",
      steps: [
        step({
          status: "failed",
          execution: execution({
            status: "failed",
            reason: "validation_rejected",
            error_class: "validation",
            error_message: "ERPNext refused: Stock is frozen.",
          }),
        }),
        credit({ status: "skipped" }),
      ],
    }),
  ])
  await page.goto("/integrations/returns")
  const cards = page.getByTestId("return-proposal")
  await expect(cards.nth(0).getByText("Blocked")).toBeVisible()
  await expect(
    cards.nth(0).getByText(/is not linked to the stock entity's ERP/)
  ).toHaveCount(1)
  await expect(
    cards
      .nth(0)
      .getByText(/not set up as a partner in the stock entity's books/)
  ).toBeVisible()
  await expect(
    cards.nth(0).getByRole("button", { name: "Send for approval" })
  ).toHaveCount(0)
  await expect(
    cards.nth(1).getByText(/waits to be booked in there/)
  ).toBeVisible()
  await expect(
    cards
      .nth(1)
      .getByText("Waits until the return receipt shows the goods received.")
  ).toBeVisible()
  await expect(cards.nth(2).getByText("Not made")).toBeVisible()
  await expect(cards.nth(2).getByText(/Stock is frozen/)).toBeVisible()
  await expect(
    cards.nth(2).getByText(/so no credit note is made/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/returns/rp1/submit", status: 422 },
        { url: "/v1/workspace/w1/workflows/returns", status: 422 },
      ],
    },
  })

  test("a refused submit and a refused quantity say why in words", async ({
    page,
    api,
  }) => {
    returnsApi(api)
      .on("POST", "/workspace/:ws/workflows/returns/:id/submit", () => ({
        status: 422,
        body: {
          message: "Writing to ERPNext for this workflow is not verified yet.",
          code: "gate_not_passed",
        },
      }))
      .on("POST", "/workspace/:ws/workflows/returns", () => ({
        status: 422,
        body: {
          message: "The given data was invalid.",
          errors: {
            "lines.0.qty": [
              "This is more than was invoiced and not yet returned.",
            ],
          },
        },
      }))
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
    const form = page.getByRole("form", { name: "New return" })
    await form.getByLabel("Sold by").selectOption({ label: "Shop Ltd · Odoo" })
    await form
      .getByLabel("Goods go back to")
      .selectOption({ label: "Depot Ltd · ERPNext" })
    await form.getByLabel("Invoice number").fill("1042")
    await form.getByLabel("Item or invoice line 1").fill("Maize 50kg")
    await form.getByLabel("Quantity 1").fill("31")
    await form
      .getByRole("button", { name: "Check invoice and save draft" })
      .click()
    await expect(
      page.getByText("This is more than was invoiced and not yet returned.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

test("no return yet shows the empty state", async ({ page, api }) => {
  returnsApi(api, [])
  await page.goto("/integrations/returns")
  await expect(page.getByText("No return yet")).toBeVisible()
  await expectFits(page)
})
