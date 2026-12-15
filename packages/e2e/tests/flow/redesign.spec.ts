import { expect, test } from "./storefront-api"
import { fakeAgent, send, startText, v, watch } from "./voice"
import { expectNoHorizontalScroll } from "../../src/test"

test.use({ storageState: { cookies: [], origins: [] } })
test.beforeEach(({ api }) => void api)
test("opening choice, live dashboard preview, save and reload", async ({
  page,
}) => {
  await page.goto("/")
  const dialog = page.getByRole("dialog")
  await expect(
    dialog.getByRole("button", { name: /Voice Flow/ })
  ).toHaveAttribute("aria-pressed", "true")
  await dialog.getByRole("button", { name: /Dashboard/ }).click()
  await dialog.getByRole("button", { name: "Continue" }).click()
  await expect(page).toHaveURL(/\/dashboard$/)
  await page.getByText("Show monthly sales as bars", { exact: true }).click()
  await page.getByRole("button", { name: "Layout preview" }).click()
  const editor = page.locator(".sf-editor")
  await editor.getByLabel("Chart", { exact: true }).selectOption("line_chart")
  await editor.getByRole("checkbox").check()
  await editor.getByText("Save layout").click()
  await page.goto("/")
  await expect(page).toHaveURL(/\/dashboard$/)
  await expect(
    page.locator("[data-wide=true] [data-chart=line]").first()
  ).toBeVisible()
  await expectNoHorizontalScroll(page)
})
test("bell refreshes, opens priorities and removes resolved work", async ({
  page,
  api,
}) => {
  let show = false
  let calls = 0
  api.on("GET", "/workspace/w1/attention/priorities", () => {
    calls++
    return {
      data: {
        generated_at: new Date().toISOString(),
        restricted: ["invoices.overdue"],
        groups: show
          ? [
              {
                kind: "orders.open",
                actions: [],
                open_count: 2,
                count: 2,
                acknowledged_count: 0,
                snoozed_count: 0,
                headline_ref: null,
                snoozed: false,
                impact: { open_orders: null },
                items: [],
              },
            ]
          : [],
      },
    }
  })
  await page.clock.install()
  await page.goto("/")
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  const bell = page.locator(".sf-top a")
  await expect(
    page.getByText("Nothing needs your attention right now.")
  ).toBeVisible()
  await expect(bell).toHaveText("")
  show = true
  await page.clock.fastForward(31000)
  await expect(bell).toHaveText("1")
  await expect(page.locator(".sf-alert")).toContainText("2 orders")
  const before = calls
  await bell.click()
  await expect.poll(() => calls).toBeGreaterThan(before)
  await expect(page).toHaveURL(/scenes\/noticed/)
  show = false
  await page.clock.fastForward(31000)
  await expect(bell).toHaveText("")
  await expect(page.locator(".sf-alert")).toHaveCount(0)
})
test("voice controls, typed conversation and Glass preview", async ({
  page,
}) => {
  const agent = await fakeAgent(page, (text, agent) =>
    agent.say("Reply to " + text)
  )
  const sessions = watch(page, "session")
  await page.goto("/")
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  await page.getByRole("button", { name: "Bar", exact: true }).click()
  await expect(page.locator("[data-home-orb]")).toContainText("Sayla AI")
  await page.getByRole("button", { name: "Orb", exact: true }).click()
  expect(sessions).toHaveLength(0)
  await startText(page)
  await send(page, "Sales today")
  await expect.poll(() => agent.connections).toBe(1)
  await expect(page.getByRole("log")).toContainText(
    v.roles.agent + ": Reply to Sales today"
  )
  await page.goto("/glass")
  await page.getByText("Warehouse", { exact: true }).click()
  await page.getByText("Start voice demo").click()
  await page.getByText("Stop listening").click()
  await page.getByText("Check records").click()
  await expect(page.getByText(/Pick 1048/)).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.getByText(/Pick 1048/)).toHaveCount(0)
})
test("main navigation, account settings and opening view", async ({
  page,
  api,
}) => {
  api.on("GET", "/workspace/w1/product-bulk-runs/template", () => ({
    data: { fields: [{ key: "name", type: "text" }] },
  }))
  api.on("GET", "/workspace/w1/product-bulk-runs/settings", () => ({
    data: { per_run_cap_usd: null },
  }))
  await page.goto("/")
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  const menu = async () => {
    if (!(await page.locator(".sf-layout > aside").isVisible()))
      await page.getByRole("button", { name: "Menu", exact: true }).click()
  }
  await menu()
  await page.getByRole("button", { name: "Switch light or dark mode" }).click()
  await expect(page.locator("html")).toHaveClass(/dark/)
  await page.getByRole("button", { name: "Opening view" }).click()
  await page.getByRole("dialog").getByText("Dashboard", { exact: true }).click()
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  await expect(page).toHaveURL(/dashboard$/)
  for (const [name, route] of [
    ["Explore", "/explore"],
    ["Conversation history", "/history"],
    ["Voice Flow", "/"],
  ] as const) {
    await page.getByRole("link", { name, exact: true }).click()
    await expect(page).toHaveURL(new RegExp(route + "$"))
    await expectNoHorizontalScroll(page)
  }
  await menu()
  await page.getByRole("link", { name: "Product imports", exact: true }).click()
  await expect(page).toHaveURL(/imports\/products$/)
  await expect(
    page.getByRole("heading", { name: "Product imports" })
  ).toBeVisible()
  await expect(page.getByRole("button", { name: /CSV/i }).first()).toBeEnabled()
})
for (const locale of ["nl", "sw"]) {
  test(
    "translated opening and dashboard " + locale,
    async ({ page, baseURL }) => {
      await page
        .context()
        .addCookies([{ name: "NEXT_LOCALE", value: locale, url: baseURL! }])
      await page.goto("/")
      await expect(page.locator("html")).toHaveAttribute("lang", locale)
      const dialog = page.getByRole("dialog")
      await dialog.locator("button").nth(1).click()
      await dialog.locator("button").last().click()
      await page.locator(".sf-dashboard .sf-heading button").click()
      await expect(page.locator(".sf-editor")).toBeVisible()
      await expectNoHorizontalScroll(page)
    }
  )
}

test("urgent exceptions remain visible beyond the first three groups", async ({
  page,
  api,
}) => {
  api.on("GET", "/workspace/w1/attention/priorities", () => ({
    data: {
      generated_at: new Date().toISOString(),
      restricted: [],
      groups: [
        "stock.below_minimum",
        "orders.open",
        "till.open_shifts",
        "lots.quarantined",
        "webhooks.failed",
        "invoices.overdue",
      ].map((kind) => ({
        kind,
        actions: [],
        count: 1,
        open_count: 1,
        acknowledged_count: 0,
        snoozed_count: 0,
        snoozed: false,
        headline_ref: null,
        impact: { open_orders: null },
        items: [],
      })),
    },
  }))
  await page.goto("/")
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  await expect(page.locator(".sf-top a")).toHaveText("6")
  const urgent = page.locator('.sf-notices [data-issue="true"]')
  await expect(urgent).toHaveCount(3)
  await expect(urgent).toContainText([
    "1 lot in quarantine",
    "1 webhook failing",
    "1 overdue invoice",
  ])
  await urgent.last().click()
  await expect(page).toHaveURL(/scenes\/noticed#priority-invoices\.overdue$/)
  await expect(page.locator('[id="priority-invoices.overdue"]')).toBeVisible()
})

test("socket delivers shipping and invoice exceptions immediately and catches up after disconnect", async ({
  page,
  api,
}) => {
  let current: string[] = []
  api.on("GET", "/workspace/w1/attention/priorities", () => ({
    data: {
      generated_at: new Date().toISOString(),
      restricted: [],
      groups: current.map((kind) => ({
        kind,
        actions: [],
        count: 1,
        open_count: 1,
        acknowledged_count: 0,
        snoozed_count: 0,
        snoozed: false,
        headline_ref: null,
        impact: { open_orders: null },
        items: [],
      })),
    },
  }))
  const streams: import("@playwright/test").WebSocketRoute[] = []
  await page.routeWebSocket("**/v1/workspace/w1/attention/live", (stream) => {
    expect(stream.url()).not.toContain("e2e-token")
    stream.onMessage((token) => {
      expect(token).toBe("e2e-token")
      streams.push(stream)
      stream.send("ready")
    })
  })
  await page.goto("/")
  await page.getByRole("button", { name: "Continue", exact: true }).click()
  await expect.poll(() => streams.length).toBe(1)
  await expect(
    page.getByText("Nothing needs your attention right now.")
  ).toBeVisible()
  current = [
    "shipping.blocked",
    "invoices.delivery",
    "shipping.exception",
    "shipping.stale",
    "shipping.webhook",
  ]
  streams[0]!.send("changed")
  await expect(page.locator(".sf-top a")).toHaveText("5")
  await expect(page.locator(".sf-notices [data-issue=true]")).toContainText([
    "1 order blocked from shipping",
    "1 invoice delivery needs review",
    "1 parcel with a delivery problem",
    "1 parcel without a carrier update",
    "Carrier tracking updates stopped",
  ])
  await streams[0]!.close()
  current = []
  await expect.poll(() => streams.length).toBe(2)
  await expect(page.locator(".sf-top a")).toHaveText("")
})
