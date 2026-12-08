import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectHubLink, list } from "./wf-c"

// WF-15 new items in Flow: the shared screen in the Flow frame; approvals open Flow's own
// approvals page (Sample data, contracts.md §16.11).

const entity = (id: string, provider: string, name: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: provider === "office" ? "office" : "Acme Ltd",
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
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
  approval_request_id: null as string | null,
  requested_by: { user_id: "u1", name: "Rita" },
  item_party_id: null,
  targets: [target({})],
  created_at: "2026-12-03T08:00:00Z",
  updated_at: "2026-12-03T08:00:00Z",
  ...over,
})

function itemsApi(api: FakeApi, rows = [proposal()]) {
  let submitted = false
  const shown = () =>
    submitted
      ? rows.map((r) => ({
          ...r,
          status: "pending_approval",
          approval_request_id: "r1",
        }))
      : rows
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        entity("e1", "office", "Own shop"),
        entity("e2", "erpnext", "Distribution Ltd"),
      ],
    }))
    .on("GET", "/workspace/:ws/workflows/item-onboarding", () => list(shown()))
    .on("POST", "/workspace/:ws/workflows/item-onboarding", () => ({
      status: 201,
      body: { data: proposal() },
    }))
    .on("POST", "/workspace/:ws/workflows/item-onboarding/:id/submit", () => {
      submitted = true
      return { data: shown()[0] }
    })
}

test("new items in Flow: save a draft, send it for approval, open Flow's approvals", async ({
  page,
  api,
}) => {
  itemsApi(api)
  await page.goto("/integrations/items")
  await expect(
    page.getByRole("heading", { name: "New items", level: 1 })
  ).toBeVisible()
  await expectHubLink(page)
  const form = page.getByRole("form", { name: "New item" })
  await form.getByLabel("Item name").fill("Maize flour 2 kg")
  await form.getByLabel("Item code").fill("MF-2KG")
  await form.getByText("Own shop · Sayla Office").click()
  await form.getByRole("button", { name: "Check and save draft" }).click()
  await expect(page.getByText(/Draft saved/)).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/item-onboarding")[0]!.body
  ).toEqual({
    label: "Maize flour 2 kg",
    fields: { code: "MF-2KG" },
    target_entity_ids: ["e1"],
  })
  await expectFits(page)
  await expectNoRawValues(page)

  const card = page.getByTestId("item-proposal").first()
  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(page.getByText("Sent for approval.")).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Open approvals" }).first()
  ).toHaveAttribute("href", "/approvals/purchases")
  await expectFits(page)
})

test("no proposal yet shows the empty state", async ({ page, api }) => {
  itemsApi(api, [])
  await page.goto("/integrations/items")
  await expect(page.getByText("No item proposal yet")).toBeVisible()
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
    await expectFits(page)
    await expectNoRawValues(page)
  })
})
