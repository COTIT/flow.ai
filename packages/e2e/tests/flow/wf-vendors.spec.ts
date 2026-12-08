import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import {
  expectFits,
  expectHubLink,
  link,
  list,
  needsYou,
  sources,
} from "./wf-c"

// WF-14 group vendors in Flow: the shared screen in the Flow frame, with one line on what needs
// the person now and a way back to the hub (Sample data, contracts.md §16.5 / §16.11).

const KILIMO = {
  id: "p2",
  kind: "vendor",
  label: "Kilimo Tools",
  links: [
    link("l3", "e1", "Retail Ltd", "43", "bank_hash"),
    link("l4", "e2", "Distribution Ltd", "SUP-0002", "bank_hash"),
  ],
}
const run = {
  group_run_id: "g1",
  status: "succeeded",
  sources,
  suggested_links: 2,
  candidates: [
    {
      vendor_party_id: "p1",
      vendor_label: "Mavuno Supplies",
      normalized_ref: "INV778",
      currency_ref: "KES",
      amount: "1500.00",
      bills: [
        {
          entity_id: "e1",
          record_id: "r1",
          ext_id: "61",
          label: "BILL/2026/0061",
          state: "posted",
        },
        {
          entity_id: "e2",
          record_id: "r2",
          ext_id: "ACC-PINV-2026-00001",
          label: "ACC-PINV-2026-00001",
          state: "submitted",
        },
      ],
      case_id: "c1",
    },
  ],
}
const summary = {
  group_run_id: "g1",
  status: "succeeded",
  candidates: 1,
  created_at: "2026-12-02T03:00:00Z",
}

function vdApi(api: FakeApi, r: object = run, parties = [KILIMO]) {
  return api
    .on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs", () =>
      list([summary])
    )
    .on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs/:id", () => ({
      data: r,
    }))
    .on("POST", "/workspace/:ws/workflows/vendor-dedupe/runs", () => ({
      status: 202,
      body: { data: { group_run_id: "g1" } },
    }))
    .on("GET", "/workspace/:ws/group/parties", () => list(parties))
    .on(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide",
      () => ({ data: KILIMO })
    )
}

test("group vendors in Flow: what needs you, the duplicate bill, confirm a supplier", async ({
  page,
  api,
}) => {
  vdApi(api)
  await page.goto("/integrations/vendors")
  await expect(
    page.getByRole("heading", { name: "Group vendors", level: 1 })
  ).toBeVisible()
  await expectHubLink(page)
  await expect(needsYou(page)).toHaveText(
    "Needs you now: 2 supplier matches to confirm · 1 possible duplicate bill"
  )
  const dup = page.getByRole("list", { name: "Possible duplicate bills" })
  await expect(dup).toContainText("Mavuno Supplies · INV778")
  await expect(dup).toContainText("1500.00 KES")
  await expectFits(page)
  await expectNoRawValues(page)

  const links = page.getByRole("region", { name: "Suppliers to confirm" })
  await links.getByRole("button", { name: "Same supplier" }).first().click()
  const decided = () =>
    api.callsTo(
      "POST",
      "/workspace/:ws/group/parties/:party/links/:link/decide"
    )
  await expect.poll(() => decided().length).toBe(1)
  expect(decided()[0]!.body).toEqual({ decision: "confirm", ext_id: "43" })
})

test("a clean check says nothing needs you; no check yet shows how to start", async ({
  page,
  api,
}) => {
  vdApi(api, { ...run, suggested_links: 0, candidates: [] }, [])
  await page.goto("/integrations/vendors")
  await expect(needsYou(page)).toHaveText("Nothing needs you now.")
  await expect(page.getByText("Nothing to confirm.")).toBeVisible()
  await expectFits(page)

  vdApi(api).on("GET", "/workspace/:ws/workflows/vendor-dedupe/runs", () =>
    list([])
  )
  await page.reload()
  await expect(page.getByText("No check yet")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a check that is done before the first poll still refreshes the suppliers list", async ({
  page,
  api,
}) => {
  let started = false
  vdApi(api)
    .on("GET", "/workspace/:ws/group/parties", () =>
      list(started ? [KILIMO] : [])
    )
    .on("POST", "/workspace/:ws/workflows/vendor-dedupe/runs", () => {
      started = true
      return { status: 202, body: { data: { group_run_id: "g2" } } }
    })
  await page.goto("/integrations/vendors")
  const links = page.getByRole("region", { name: "Suppliers to confirm" })
  await expect(links.getByText("Nothing to confirm.")).toBeVisible()
  await page.getByRole("button", { name: "Check suppliers and bills" }).click()
  await expect(links.getByText("Kilimo Tools")).toBeVisible()
  await expect(needsYou(page)).toContainText("2 supplier matches to confirm")
})

test.describe("refused", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/vendor-dedupe/runs", status: 403 },
      ],
    },
  })

  test("a refused check says why in words", async ({ page, api }) => {
    vdApi(api).on(
      "POST",
      "/workspace/:ws/workflows/vendor-dedupe/runs",
      () => ({ status: 403, body: { message: "This action is unauthorized." } })
    )
    await page.goto("/integrations/vendors")
    await page
      .getByRole("button", { name: "Check suppliers and bills" })
      .click()
    await expect(
      page.getByText("You do not have access to this.")
    ).toBeVisible()
    await expectFits(page)
    await expectNoRawValues(page)
  })
})
