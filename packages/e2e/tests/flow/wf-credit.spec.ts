import { expectNoRawValues } from "../../src/test"
import { type FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-group-b"

// WF-17 group credit in Flow (Sample data, contracts.md §16.11): Duka Bora owes 3060.50 KES
// across two entities against a 3000.00 KES limit. Amounts come from the API as text.

const confirmed = (id: string, entity: string, label: string) => ({
  id,
  entity_id: entity,
  entity_label: label,
  ext_id: "7",
  match_basis: "tax_id",
  status: "confirmed",
  decided_by: { user_id: "u1", name: "Rita" },
  decided_at: "2026-11-30T08:00:00Z",
})
const DUKA = {
  id: "p1",
  kind: "customer",
  label: "Duka Bora",
  links: [
    confirmed("l1", "e1", "Retail Ltd"),
    confirmed("l2", "e2", "Distribution Ltd"),
  ],
}
const run = {
  group_run_id: "g1",
  status: "succeeded",
  party_id: "p1",
  sources: [
    {
      entity_id: "e1",
      entity_label: "Retail Ltd",
      status: "succeeded",
      reason: null,
      as_of: "2026-12-02T09:00:00Z",
    },
  ],
  per_currency: [
    {
      currency_ref: "KES",
      limit_minor: 300000,
      decimals: 2,
      exposure: "3060.50",
      over: true,
      entities: [
        {
          entity_id: "e1",
          open_invoices: "2060.50",
          open_orders: "1000.00",
          fresh: true,
          erp_limit: null,
        },
      ],
    },
  ],
}

function creditApi(api: FakeApi, parties = [DUKA]) {
  return api
    .on("GET", "/workspace/:ws/group/parties", () => list(parties))
    .on("GET", "/workspace/:ws/group/parties/:party/credit-limits", () => ({
      data: [
        { currency_ref: "KES", limit_minor: 300000, currency_decimals: 2 },
      ],
    }))
    .on("POST", "/workspace/:ws/workflows/credit-exposure/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/workflows/credit-exposure/runs/:id", () => ({
      data: run,
    }))
}

test("picks a customer and checks its exposure in every entity from Flow", async ({
  page,
  api,
}) => {
  creditApi(api)
  await page.goto("/integrations/credit")
  await expectFrame(page, "Group credit", "Check a customer's group credit")
  await expectFits(page)
  await page.getByRole("link", { name: /Duka Bora/ }).click()
  await expect(page).toHaveURL(/\/integrations\/credit\/p1$/)
  await expectFrame(page, "Group credit", "Check a customer's group credit")
  await expect(page.getByRole("heading", { name: "Duka Bora" })).toBeVisible()

  await page.getByRole("button", { name: "Check exposure now" }).click()
  const cur = page
    .getByRole("region", { name: "Exposure" })
    .getByRole("list", { name: "Exposure per currency" })
  await expect(cur).toContainText("Open 3060.50 KES · group limit 3000.00 KES")
  await expect(cur.getByText("Over the limit")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/credit-exposure/runs")[0]!
      .body
  ).toEqual({ party_id: "p1" })
  await expectFits(page)
  await expectNoRawValues(page)
})

test("no group customers yet: an empty state", async ({ page, api }) => {
  creditApi(api, [])
  await page.goto("/integrations/credit")
  await expect(page.getByText("No group customers yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/group/parties/p1/credit-limits", status: 403 },
      ],
    },
  })

  test("a refused save says why in words", async ({ page, api }) => {
    creditApi(api).on(
      "POST",
      "/workspace/:ws/group/parties/:party/credit-limits",
      () => ({ status: 403, body: { message: "This action is unauthorized." } })
    )
    await page.goto("/integrations/credit/p1")
    await page.getByRole("button", { name: "Save limits" }).click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
