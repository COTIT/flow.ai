import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectFrame, list } from "./wf-frame"

// WF-10 in transit in Flow, mocked API (contracts.md §16.11, Sample data).

const entity = (id: string, name: string, provider: string) => ({
  id,
  connection_id: `c-${id}`,
  provider,
  scope_ref: "1",
  legal_name: name,
  functional_currency_ref: "KES",
  status: "active",
})
const run = {
  group_run_id: "g1",
  status: "succeeded",
  as_of: "2026-12-02",
  sources: [
    {
      entity_id: "e1",
      entity_label: "Retail Ltd",
      status: "succeeded",
      reason: null,
      as_of: "2026-12-02T05:00:00Z",
    },
  ],
  counts: {
    open: 0,
    partly_received: 1,
    received: 0,
    over_received: 0,
    unlinked: 0,
    ambiguous: 0,
  },
  lines: [
    {
      entity_id: "e1",
      counterparty_entity_id: "e2",
      shipment_label: "WH/OUT/00021",
      item_label: "Maize flour 2kg",
      item_party_id: "p1",
      shipped_on: "2026-11-20",
      shipped_qty: "10",
      received_qty: "6",
      open_qty: "4",
      days_in_transit: 12,
      late: true,
      state: "partly_received",
      case_id: "c1",
    },
  ],
}

function itApi(api: FakeApi, runs = [run]) {
  return api
    .on("GET", "/workspace/:ws/group/entities", () => ({
      data: [
        entity("e1", "Retail Ltd", "odoo"),
        entity("e2", "Distribution Ltd", "erpnext"),
      ],
    }))
    .on("GET", "/workspace/:ws/group/in-transit-rules", () => ({
      data: [
        {
          id: "r1",
          entity_id: "e1",
          counterparty_entity_id: "e2",
          link_rule: "ref_template",
          template: "{shipment}",
          window_days: 7,
        },
      ],
    }))
    .on("GET", "/workspace/:ws/workflows/in-transit/runs", () =>
      list(
        runs.map((r) => ({
          group_run_id: r.group_run_id,
          status: r.status,
          as_of: r.as_of,
          late: 1,
          created_at: "2026-12-02T05:00:00Z",
        }))
      )
    )
    .on("GET", "/workspace/:ws/workflows/in-transit/runs/:id", () => ({
      data: run,
    }))
    .on("POST", "/workspace/:ws/workflows/in-transit/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
}

test("Flow: shows what is on the way and starts a check", async ({
  page,
  api,
}) => {
  itApi(api)
  await page.goto("/integrations/in-transit")
  await expectFrame(page, "In transit", "What is still in transit?")
  const maize = page
    .getByRole("list", { name: "Shipped lines" })
    .getByRole("listitem")
    .filter({ hasText: "WH/OUT/00021" })
  await expect(maize).toContainText("Shipped 10 · received 6 · open 4")
  await expect(maize.getByText("Late", { exact: true })).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Check now" }).click()
  await expect
    .poll(
      () =>
        api.callsTo("POST", "/workspace/:ws/workflows/in-transit/runs").length
    )
    .toBe(1)
})

test("Flow: no check yet shows the empty state", async ({ page, api }) => {
  itApi(api, [])
  await page.goto("/integrations/in-transit")
  await expect(page.getByText("No check yet")).toBeVisible()
  await expectFits(page)
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/in-transit/runs", status: 422 },
      ],
    },
  })

  test("Flow: a refused check says why in words", async ({ page, api }) => {
    itApi(api).on("POST", "/workspace/:ws/workflows/in-transit/runs", () => ({
      status: 422,
      body: {
        message: "This entity is paused. Turn it on in group settings first.",
        code: "entity_not_active",
      },
    }))
    await page.goto("/integrations/in-transit")
    await page.getByRole("button", { name: "Check now" }).click()
    await expect(
      page.getByText(
        "This entity is paused. Turn it on in group settings first."
      )
    ).toBeVisible()
    await expectNoRawValues(page)
  })
})
