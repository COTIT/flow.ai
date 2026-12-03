import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-13 intercompany bills against the mocked API. Shapes from contracts.md §16.11 (Sample data:
// HQ Ltd invoiced Mfg Ltd 1160.50 KES; one credit note; one Odoo target, hand-off only).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const ref = (s: string, t: string | null, label?: string) => ({
  source_id: s,
  target_id: t,
  ...(label ? { label } : {}),
})
const line = (
  id: string,
  item: string,
  target: string | null,
  qty: string,
  price: string,
  sub: string
) => ({
  source_line_ext_id: id,
  item: ref(item, target, item === "ITEM-1" ? "Maize 50kg" : "Beans 25kg"),
  uom: ref("Nos", "Nos"),
  account: ref("Sales - HQ", "Purchases - MF"),
  qty,
  price_unit: price,
  subtotal: sub,
})
const base = {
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
}
const ready = {
  ...base,
  id: "b1",
  source_record_ext_id: "ACC-SINV-1",
  source_label: "ACC-SINV-1",
  target_provider: "netsuite",
  status: "draft",
  blocked_reasons: [],
  lines: [
    line("l1", "ITEM-1", "ITEM-1-M", "10", "100.00", "1000.00"),
    line("l2", "ITEM-2", "ITEM-2-M", "2", "80.25", "160.50"),
  ],
  amount: "1160.50",
  gate: { id: "W2-L6", passed: true },
}
const credit = {
  ...base,
  id: "b2",
  source_record_ext_id: "ACC-SINV-RET-1",
  source_label: "ACC-SINV-RET-1",
  target_provider: "erpnext",
  status: "blocked",
  blocked_reasons: [{ code: "credit_note", entity: null, source_id: null }],
  lines: [],
  amount: "100.00",
  gate: { id: "W2-L7", passed: false },
}
const unmapped = {
  ...ready,
  id: "b3",
  source_label: "ACC-SINV-2",
  target_provider: "erpnext",
  status: "blocked",
  blocked_reasons: [{ code: "unmapped", entity: "item", source_id: "ITEM-2" }],
  lines: [line("l3", "ITEM-2", null, "2", "80.25", "160.50")],
  amount: "160.50",
  gate: { id: "W2-L7", passed: false },
}
const handOff = {
  ...ready,
  id: "b4",
  source_label: "INV/2026/0041",
  target_provider: "odoo",
  gate: { id: "W2-L5", passed: false },
}

function icApi(api: FakeApi) {
  return api
    .on("GET", "/workspace/:ws/workflows/ic-bills", () =>
      list([ready, credit, unmapped, handOff])
    )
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
    .on("POST", "/workspace/:ws/workflows/ic-bills/scan", () => ({
      status: 202,
      body: { message: "ok" },
    }))
}

test("intercompany bills: lines, blocks, hand-off and send for approval", async ({
  page,
  api,
}) => {
  icApi(api).on("POST", "/workspace/:ws/workflows/ic-bills/:id/submit", () => ({
    data: { ...ready, status: "pending_approval", approval_request_id: "r1" },
  }))
  await page.goto("/integrations/ic-bills")
  await expect(
    page.getByRole("heading", { name: "Intercompany bills", level: 1 })
  ).toBeVisible()
  const cards = page.getByTestId("ic-bill")
  await expect(cards).toHaveCount(4)
  const first = cards.filter({ hasText: "Invoice ACC-SINV-1" }).first()
  await expect(first).toContainText("From HQ Ltd to Mfg Ltd (NetSuite)")
  await expect(first).toContainText("1160.50 KES before tax")
  await expect(first).toContainText("2 × 80.25 = 160.50")
  await expect(cards.filter({ hasText: "ACC-SINV-RET-1" })).toContainText(
    "This is a credit note. Sayla lists it but does not copy it"
  )
  await expect(cards.filter({ hasText: "ACC-SINV-2" })).toContainText(
    "Map the item ITEM-2 to the other entity first."
  )
  await expect(cards.filter({ hasText: "INV/2026/0041" })).toContainText(
    "Key this bill by hand in Odoo"
  )
  await expectFits(page)
  await expectNoRawValues(page)

  await first.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  const sent = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/ic-bills/:id/submit"
  )
  expect(sent[0]!.body).toEqual({ target_entity_id: "e2", amount: "1160.50" })
  expect(sent[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  await page.getByRole("button", { name: "Read invoices now" }).click()
  await expect(page.getByText(/Sayla is reading the invoices/)).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/ic-bills/scan")[0]!.body
  ).toEqual({
    pair_id: "pr1",
  })
})

test.describe("a refused submit", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/ic-bills/b1/submit", status: 409 },
      ],
    },
  })

  test("a changed proposal reads as a sentence, never a code", async ({
    page,
    api,
  }) => {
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
    const first = page
      .getByTestId("ic-bill")
      .filter({ hasText: "Invoice ACC-SINV-1" })
      .first()
    await first.getByRole("button", { name: "Send for approval" }).click()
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

test("no proposals yet: an empty state", async ({ page, api }) => {
  icApi(api).on("GET", "/workspace/:ws/workflows/ic-bills", () => list([]))
  await page.goto("/integrations/ic-bills")
  await expect(page.getByText("No intercompany invoices yet")).toBeVisible()
  await expectFits(page)
})
