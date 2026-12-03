import { expectNoRawValues } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-15 new item onboarding against the mocked API. Shapes from contracts.md §16.11 (Sample data:
// Maize flour 2 kg for the own shop in Sayla Office and an ERPNext distribution entity).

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
  scope_ref: provider === "office" ? "office" : "Acme Ltd",
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const ENTITIES = [
  entity("e1", "office", "Own shop"),
  entity("e2", "erpnext", "Distribution Ltd"),
]
const target = (over: Record<string, unknown>) => ({
  entity_id: "e1",
  entity_label: "Own shop",
  provider: "office",
  fields: {
    name: "Maize flour 2 kg",
    code: "MF-2KG",
    uom: null,
    category: null,
    tax: null,
  },
  status: "pending",
  blocked_reasons: [],
  gate: { id: null, passed: true },
  execution: null,
  result_ext_id: null,
  ...over,
})
const proposal = (over: Record<string, unknown> = {}) => ({
  id: "ip1",
  label: "Maize flour 2 kg",
  fields: { code: "MF-2KG" },
  status: "draft",
  approval_request_id: null,
  requested_by: { user_id: "u1", name: "Rita" },
  item_party_id: null,
  targets: [
    target({}),
    target({
      entity_id: "e2",
      entity_label: "Distribution Ltd",
      provider: "erpnext",
      status: "blocked",
      blocked_reasons: [{ code: "missing_field", entity: "category" }],
      gate: { id: "W2-L10", passed: false },
    }),
  ],
  created_at: "2026-12-03T08:00:00Z",
  updated_at: "2026-12-03T08:00:00Z",
  ...over,
})

function itemsApi(api: FakeApi, rows = [proposal()]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({ data: ENTITIES }))
    .on("GET", "/workspace/:ws/workflows/item-onboarding", () => list(rows))
    .on("POST", "/workspace/:ws/workflows/item-onboarding", () => ({
      status: 201,
      body: { data: proposal() },
    }))
    .on("POST", "/workspace/:ws/workflows/item-onboarding/:id/submit", () => ({
      data: proposal({ status: "pending_approval", approval_request_id: "r1" }),
    }))
}

test("propose a new item for two entities, see the blocked one, send the rest for approval", async ({
  page,
  api,
}) => {
  itemsApi(api)
  await page.goto("/integrations/items")
  await expect(
    page.getByRole("heading", { name: "New items", level: 1 })
  ).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  const form = page.getByRole("form", { name: "New item" })
  const save = form.getByRole("button", { name: "Check and save draft" })
  await expect(save).toBeDisabled()
  await form.getByLabel("Item name").fill("Maize flour 2 kg")
  await form.getByLabel("Item code").fill("MF-2KG")
  await form.getByText("Own shop · Sayla Office").click()
  await form.getByText("Distribution Ltd · ERPNext").click()
  await save.click()
  await expect(page.getByText(/Draft saved/)).toBeVisible()
  const made = api.callsTo("POST", "/workspace/:ws/workflows/item-onboarding")
  expect(made[0]!.body).toEqual({
    label: "Maize flour 2 kg",
    fields: { code: "MF-2KG" },
    target_entity_ids: ["e1", "e2"],
  })
  expect(made[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)

  const card = page.getByTestId("item-proposal").first()
  await expect(card.getByText("Draft")).toBeVisible()
  await expect(
    card.getByText(
      "ERPNext needs the item group. Add it to this entity's item template."
    )
  ).toBeVisible()
  await expect(card.getByText("Code MF-2KG").first()).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await card.getByRole("button", { name: "Send for approval" }).click()
  const dialog = page.getByRole("alertdialog")
  await expect(dialog).toContainText(
    "Then Sayla creates the item once in: Own shop."
  )
  await dialog.getByRole("button", { name: "Send for approval" }).click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  const sent = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/item-onboarding/:id/submit"
  )
  expect(sent[0]!.body).toEqual({ target_entity_ids: ["e1"] })
  await expectFits(page)
})

test("an existing code is shown as linked, and the ERP gate is named", async ({
  page,
  api,
}) => {
  itemsApi(api, [
    proposal({
      targets: [
        target({
          entity_id: "e2",
          entity_label: "Distribution Ltd",
          provider: "erpnext",
          result_ext_id: "MF-2KG",
          gate: { id: "W2-L10", passed: false },
        }),
      ],
    }),
    proposal({
      id: "ip2",
      status: "partially_done",
      targets: [
        target({ status: "done", result_ext_id: "p-1" }),
        target({
          entity_id: "e2",
          entity_label: "Distribution Ltd",
          provider: "erpnext",
          status: "failed",
          execution: {
            id: "x2",
            status: "failed",
            phase: "done",
            reason: "validation_rejected",
            error_message:
              "ERPNext refused: Item Group Products does not exist.",
            verified: false,
            updated_at: "2026-12-03T08:00:00Z",
          },
        }),
      ],
    }),
  ])
  await page.goto("/integrations/items")
  const first = page.getByTestId("item-proposal").first()
  await expect(
    first.getByText(
      "This code is already in ERPNext. Sayla will link it, not create it again."
    )
  ).toBeVisible()
  await expect(
    first.getByText(/Writing to ERPNext is not verified yet/)
  ).toBeVisible()
  const second = page.getByTestId("item-proposal").nth(1)
  await expect(second.getByText("Partly done")).toBeVisible()
  await expect(second.getByText("Created")).toBeVisible()
  await expect(
    second.getByText(/Item Group Products does not exist/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/item-onboarding/ip1/submit",
          status: 422,
        },
      ],
    },
  })

  test("a refused submit says why in words", async ({ page, api }) => {
    itemsApi(api).on(
      "POST",
      "/workspace/:ws/workflows/item-onboarding/:id/submit",
      () => ({
        status: 422,
        body: {
          message:
            "Nobody else in this workspace can approve this. Give a second person approval rights first.",
          code: "no_eligible_approver",
        },
      })
    )
    await page.goto("/integrations/items")
    await page
      .getByTestId("item-proposal")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Send for approval" })
      .click()
    await expect(
      page.getByText(/Nobody else in this workspace can approve this/)
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})

test("no proposal yet shows the empty state", async ({ page, api }) => {
  itemsApi(api, [])
  await page.goto("/integrations/items")
  await expect(page.getByText("No item proposal yet")).toBeVisible()
  await expectFits(page)
})
