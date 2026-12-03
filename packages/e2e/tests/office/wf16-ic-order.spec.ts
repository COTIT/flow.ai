import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-16 intercompany orders against the mocked API. Shapes from contracts.md §16.11 (Sample data:
// Mfg Ltd ordered 1160.50 KES from HQ Ltd; one Odoo seller, writable once W2-L11 passes; one
// Sayla Office seller, hand-off only).

const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})
const ref = (s: string | null, t: string | null, label?: string) => ({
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
  account: ref(null, null),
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
  id: "o1",
  source_record_ext_id: "PUR-ORD-1",
  source_label: "PUR-ORD-1",
  target_provider: "odoo",
  status: "draft",
  blocked_reasons: [],
  lines: [
    line("l1", "ITEM-1", "ITEM-1-H", "10", "100.00", "1000.00"),
    line("l2", "ITEM-2", "ITEM-2-H", "2", "80.25", "160.50"),
  ],
  amount: "1160.50",
  gate: { id: "W2-L11", passed: true },
}
const unmapped = {
  ...ready,
  id: "o2",
  source_label: "PUR-ORD-2",
  target_provider: "erpnext",
  status: "blocked",
  blocked_reasons: [{ code: "unmapped", entity: "item", source_id: "ITEM-2" }],
  lines: [line("l3", "ITEM-2", null, "2", "80.25", "160.50")],
  amount: "160.50",
  gate: { id: "W2-L11", passed: false },
}
const gated = {
  ...ready,
  id: "o3",
  source_label: "PUR-ORD-3",
  target_provider: "netsuite",
  gate: { id: "W2-L11", passed: false },
}
const handOff = {
  ...ready,
  id: "o4",
  source_label: "P00041",
  target_provider: "office",
  gate: { id: "office_native", passed: false },
}
const done = {
  ...ready,
  id: "o5",
  source_label: "PUR-ORD-5",
  status: "done",
  result_ext_id: "S00012",
}

function icApi(api: FakeApi) {
  return api
    .on("GET", "/workspace/:ws/workflows/ic-orders", () =>
      list([ready, unmapped, gated, handOff, done])
    )
    .on("GET", "/workspace/:ws/integrations/pairs", () =>
      list([
        {
          id: "pr1",
          workflow_key: "wf16_ic_order",
          status: "active",
          source_connection_id: "c1",
        },
      ])
    )
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        { id: "e1", legal_name: "Mfg Ltd" },
        { id: "e2", legal_name: "HQ Ltd" },
      ],
    }))
    .on("POST", "/workspace/:ws/workflows/ic-orders/scan", () => ({
      status: 202,
      body: { message: "ok" },
    }))
}

test("intercompany orders: PO price, blocks, gate, hand-off and send for approval", async ({
  page,
  api,
}) => {
  icApi(api).on(
    "POST",
    "/workspace/:ws/workflows/ic-orders/:id/submit",
    () => ({
      data: { ...ready, status: "pending_approval", approval_request_id: "r1" },
    })
  )
  await page.goto("/integrations/ic-orders")
  await expect(
    page.getByRole("heading", { name: "Intercompany orders", level: 1 })
  ).toBeVisible()
  const cards = page.getByTestId("ic-order")
  await expect(cards).toHaveCount(5)
  const first = cards.filter({ hasText: "Purchase order PUR-ORD-1" }).first()
  await expect(first).toContainText("From Mfg Ltd to HQ Ltd (Odoo)")
  await expect(first).toContainText("1160.50 KES before tax")
  await expect(first).toContainText("2 × 80.25 = 160.50")
  await expect(cards.filter({ hasText: "PUR-ORD-2" })).toContainText(
    "Map the item ITEM-2 to the other entity first."
  )
  await expect(cards.filter({ hasText: "PUR-ORD-3" })).toContainText(
    "Writing to NetSuite is not verified yet"
  )
  await expect(cards.filter({ hasText: "P00041" })).toContainText(
    "Key this order by hand in Sayla Office"
  )
  await expect(cards.filter({ hasText: "PUR-ORD-5" })).toContainText(
    "Draft sales order S00012 created in Odoo"
  )
  await expectFits(page)
  await expectNoRawValues(page)

  await first.getByRole("button", { name: "Send for approval" }).click()
  await expect(page.getByRole("alertdialog")).toContainText(
    "one draft sales order of 1160.50 KES for HQ Ltd in Odoo"
  )
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  const sent = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/ic-orders/:id/submit"
  )
  expect(sent[0]!.body).toEqual({ target_entity_id: "e2", amount: "1160.50" })
  expect(sent[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  await page.getByRole("button", { name: "Read purchase orders now" }).click()
  await expect(
    page.getByText(/Sayla is reading the purchase orders/)
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/ic-orders/scan")[0]!.body
  ).toEqual({ pair_id: "pr1" })
})

test.describe("a refused submit", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/ic-orders/o1/submit", status: 422 },
      ],
    },
  })

  test("a gate refusal reads as a sentence, never a code", async ({
    page,
    api,
  }) => {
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
    const first = page
      .getByTestId("ic-order")
      .filter({ hasText: "Purchase order PUR-ORD-1" })
      .first()
    await first.getByRole("button", { name: "Send for approval" }).click()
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

test("no proposals yet: an empty state", async ({ page, api }) => {
  icApi(api).on("GET", "/workspace/:ws/workflows/ic-orders", () => list([]))
  await page.goto("/integrations/ic-orders")
  await expect(
    page.getByText("No intercompany purchase orders yet")
  ).toBeVisible()
  await expectFits(page)
})
