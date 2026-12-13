import { openNavigation } from "./shell"
import type { Page } from "@playwright/test"

import {
  expectNoHorizontalScroll,
  expectNoRawValues,
  expectTapTargets,
  markInjected,
} from "../../src/test"
import { paged } from "../office/fake-api"
import { expect, member, test } from "./storefront-api"

// SAMPLE data, mocked API. The hub only links to the workflow screens (built separately), so the
// tests assert each link's address and never open the screens themselves.

const ORDERS = [
  ["Intercompany orders", "/integrations/ic-orders"],
  ["Order dispatch", "/integrations/dispatch"],
  ["Goods in transit", "/integrations/in-transit"],
  ["Stock across systems", "/integrations/stock"],
  ["Replenishment", "/integrations/replenishment"],
  ["Customer returns", "/integrations/returns"],
] as const
const FINANCE = [
  ["Intercompany balances", "/integrations/intercompany"],
  ["Intercompany bills", "/integrations/ic-bills"],
  ["Exchange rates", "/integrations/fx-rates"],
  ["Customer credit", "/integrations/credit"],
  ["Bank detail changes", "/integrations/bank-changes"],
  ["Purchase matching", "/integrations/matching"],
] as const
const CONTROL = [
  ["Duplicate vendors", "/integrations/vendors"],
  ["New items", "/integrations/items"],
  ["Access review", "/integrations/access"],
  ["Sync problems", "/integrations/incidents"],
  ["Custom workflows", "/integrations/workflows"],
  ["Purchase approvals", "/approvals/purchases"],
] as const

const reviewCase = (n: number, workflow_key: string) => ({
  id: `01950000-0000-7000-8000-0000000003${String(n).padStart(2, "0")}`,
  workflow_key,
  status: "open",
})

/** What waits: 2 matching differences, 1 bank change, 3 approvals, 1 incident, 1 waiting run. */
function waiting(api: import("../office/fake-api").FakeApi) {
  api
    // Open cases only when asked for open ones: the counts prove the filter.
    .on("GET", "/workspace/:ws/review-cases", ({ query }) =>
      paged(
        query.get("status") === "open"
          ? [
              reviewCase(1, "wf02_match"),
              reviewCase(2, "wf02_match"),
              reviewCase(3, "wf18_bank_change"),
            ]
          : []
      )
    )
    .on("GET", "/workspace/:ws/approvals/requests", () =>
      paged([{ id: "r1" }, { id: "r2" }, { id: "r3" }])
    )
    .on("GET", "/workspace/:ws/workflows/incidents", () =>
      paged([{ id: "i1" }])
    )
    .on("GET", "/workspace/:ws/workflows/runs", () => paged([{ id: "run1" }]))
}

/** No sideways scroll; on a phone every control of the screen is a 44 px target. */
async function expectFits(page: Page) {
  await expectNoHorizontalScroll(page)
  if ((page.viewportSize()?.width ?? 0) < 768)
    await expectTapTargets(page, { within: "#flow-content" })
}

const tile = (page: Page, name: string) =>
  page.getByRole("link", { name: new RegExp(`^${name}`) })

test("every group workflow, grouped, with what waits on you", async ({
  page,
  api,
}) => {
  waiting(api)
  await page.goto("/workflows")
  await expect(
    page.getByRole("heading", { name: "Group workflows", level: 1 })
  ).toBeVisible()
  for (const [heading, tiles] of [
    ["Orders & stock", ORDERS],
    ["Finance", FINANCE],
    ["Suppliers & control", CONTROL],
  ] as const) {
    const section = page.getByRole("region", { name: heading })
    await expect(section.getByRole("heading", { level: 2 })).toHaveText(heading)
    for (const [name, href] of tiles)
      await expect(
        section.getByRole("link", { name: new RegExp(`^${name}`) })
      ).toHaveAttribute("href", href)
  }
  await expect(tile(page, "Purchase matching")).toContainText("2 open cases")
  await expect(tile(page, "Bank detail changes")).toContainText("1 open case")
  await expect(tile(page, "Purchase approvals")).toContainText("3 to decide")
  await expect(tile(page, "Sync problems")).toContainText("1 open problem")
  await expect(tile(page, "Custom workflows")).toContainText("1 step waits")
  await expect(tile(page, "Exchange rates")).toContainText("Nothing waiting")
  await expectNoRawValues(page)
  await expectFits(page)
})

test("navigation opens the hub", async ({ page, api }) => {
  waiting(api)
  await page.goto("/")
  await expect(
    (await openNavigation(page)).getByRole("link", { name: "Workflows" })
  ).toHaveAttribute("href", "/workflows")
})

test("a role without integration rights sees only what it may use, and asks nothing else", async ({
  page,
  api,
}) => {
  waiting(api)
  api.on("GET", "/me", () => ({ data: { user: member } }))
  await page.goto("/workflows")
  await expect(tile(page, "Purchase approvals")).toBeVisible()
  await expect(page.getByRole("link", { name: /^Exchange rates/ })).toHaveCount(
    0
  )
  await expect(page.getByRole("region", { name: "Finance" })).toHaveCount(0)
  expect(api.callsTo("GET", "/workspace/:ws/review-cases")).toHaveLength(0)
  await expectFits(page)
})

test("when what waits cannot be read, the screens stay one tap away", async ({
  page,
  api,
}) => {
  waiting(api)
  markInjected(page, /\/review-cases/)
  api.on("GET", "/workspace/:ws/review-cases", () => ({
    status: 500,
    body: { message: "Server error" },
  }))
  await page.goto("/workflows")
  await expect(
    page.getByText("We couldn't check what is waiting. The screens still open.")
  ).toBeVisible()
  await expect(tile(page, "Purchase matching")).toHaveAttribute(
    "href",
    "/integrations/matching"
  )
  await expect(tile(page, "Purchase matching")).not.toContainText(
    "Nothing waiting"
  )
  await expectFits(page)
})
