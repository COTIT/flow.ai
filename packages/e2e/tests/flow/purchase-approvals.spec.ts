import { createHash } from "node:crypto"
import { readFileSync } from "node:fs"

import { expectNoRawValues, test as guarded } from "../../src/test"
import {
  approvalsApi,
  hex64,
  r1,
  r10Dispatch,
  r2,
  r9Replenish,
} from "../business-approvals/fixtures"
import { expect, test } from "./storefront-api"

// Sample data from contracts.md §5.7 (mocked API, C5). Business approvals in Flow are a route of
// their own: one primary action (Approve), and the agent-task approval scene left as it was.

test("approves from Flow with one primary action; the order is shown apart from the approval", async ({
  page,
  api,
}) => {
  approvalsApi(api, [r1])
  await page.goto("/approvals/purchases")
  await expect(
    page.getByRole("heading", { name: "Purchase approvals", level: 1 })
  ).toBeVisible()
  await page.getByRole("button", { name: /Odoo order 17/ }).click()

  const card = page.getByTestId("purchase-approval-card")
  await expect(
    card.getByText("Odoo estimate; NetSuite calculates tax")
  ).toBeVisible()
  // Approve is the one filled button; send back and reject are secondary.
  const approve = card.getByRole("button", { name: "Approve" })
  await expect(approve).toHaveClass(/\bbg-primary\b/)
  for (const name of ["Send back", "Reject"])
    await expect(card.getByRole("button", { name })).not.toHaveClass(
      /\bbg-primary\b/
    )

  await approve.click()
  await expect(
    page.getByText("Approved. The NetSuite order is queued.")
  ).toBeVisible()
  await expect(
    card.getByTestId("execution-status").getByText("Queued")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/approvals/requests/:id/approve")[0]!
      .body
  ).toEqual({
    fingerprint: hex64("9f2c"),
  })
  await expectNoRawValues(page)
})

test("a blocked request links each missing match to Office's mappings", async ({
  page,
  api,
}) => {
  approvalsApi(api, [r2])
  await page.goto("/approvals/purchases")
  await page.getByRole("button", { name: "All", exact: true }).click()
  await page.getByRole("button", { name: /Odoo order 18/ }).click()
  await expect(page.getByText("Vendor 43 has no NetSuite match")).toBeVisible()
  await expect(
    page.getByRole("link", { name: "Fix in mappings" }).first()
  ).toHaveAttribute(
    "href",
    "https://office.genesy.test/settings/integrations/p1/mappings?entity=vendor"
  )
  await expectNoRawValues(page)
})

// T37: reviewed latest-answer selection. The approval and receipt controls stay unchanged.
// task-review.spec.ts and offline-approve.spec.ts cover their behavior.
guarded("T37: the agent-task approval scene is unchanged", () => {
  const blob = (path: string) => {
    const data = readFileSync(
      new URL(`../../../../apps/flow/${path}`, import.meta.url)
    )
    return createHash("sha1")
      .update(`blob ${data.length}\0`)
      .update(data)
      .digest("hex")
  }
  expect(blob("components/task/approval-scene.tsx")).toBe(
    "96b9ddb08566d49832e30cf42f93c99b651bf4aa"
  )
  // Reviewed the dock focus recovery and review lock. Purchase approval stays separate.
  expect(blob("components/frame/dock.tsx")).toBe(
    "e9737f7d40d7efc882e7474769817ec619104af4"
  )
})

test("a replenishment proposal is approved from Flow with its own card", async ({
  page,
  api,
}) => {
  approvalsApi(api, [r9Replenish])
  await page.goto("/approvals/purchases")
  await page.getByRole("button", { name: /Replenishment proposal/ }).click()
  await expect(
    page.getByRole("heading", {
      name: "Replenishment proposal: Sayla Maize 50kg",
    })
  ).toBeVisible()
  const card = page.getByTestId("replenish-approval")
  await expect(card.getByText("WH/Stock")).toBeVisible()
  await expect(card.getByText("20.03 EUR")).toBeVisible()
  await page.getByRole("button", { name: "Approve" }).click()
  await expect(
    page.getByText("Approved. Odoo will draft the request for quotation.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/approvals/requests/:id/approve")[0]!
      .body
  ).toEqual({ fingerprint: hex64("6b1d") })
  await expectNoRawValues(page)
})

test("a dispatch plan is approved from Flow with its own card and no money", async ({
  page,
  api,
}) => {
  approvalsApi(api, [r10Dispatch])
  await page.goto("/approvals/purchases")
  await page.getByRole("button", { name: /Order dispatch/ }).click()
  await expect(
    page.getByRole("heading", { name: "Order dispatch S00042" })
  ).toBeVisible()
  const card = page.getByTestId("dispatch-approval")
  await expect(
    card.getByText(/Reserve stock on pick list WH\/OUT\/00012/)
  ).toBeVisible()
  await expect(
    card.getByText(/56 Units now · 24 Units backorder/)
  ).toBeVisible()
  await expect(page.getByText("XXX")).toHaveCount(0)
  await page.getByRole("button", { name: "Approve" }).click()
  await expect(
    page.getByText("Approved. Sayla will prepare the order in Odoo.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/approvals/requests/:id/approve")[0]!
      .body
  ).toEqual({ fingerprint: hex64("d8a1") })
  await expectNoRawValues(page)
})
