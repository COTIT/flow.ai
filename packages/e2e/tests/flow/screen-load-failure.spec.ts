// P3-5: online at the tap, the network drops while the next page's code is still loading.
// The failed page must keep Flow around it (header, dock, draft) and recover once back online.
// SIMULATED API (storefront-api) and network (routes + context offline).
import { readFileSync } from "node:fs"
import type { Page } from "@playwright/test"

import { expectNoHorizontalScroll } from "../../src/test"
import { designs, expect, test as base } from "./storefront-api"
import { dock, openNavigation, s } from "./shell"
import { notice } from "./offline"
import { sc } from "./scenes-api"
import { backToCard, scene, taskLine } from "./task"
import { fakeAgent, startText, v, watch } from "./voice"

const down = new WeakMap<Page, boolean>()

/** As offline-navigation.spec: the shared guard minus the drops this file causes on purpose. */
const test = base.extend({
  guard: async ({ page }, use) => {
    const problems: string[] = []
    page.on("pageerror", (e) => problems.push(`page error: ${e.message}`))
    page.on("console", (m) => {
      if (m.type() !== "error") return
      if (m.text().startsWith("Failed to load resource:")) return
      if (down.get(page)) return // React and Next report the code that did not arrive
      problems.push(`console error: ${m.text()}`)
    })
    page.on("requestfailed", (r) => {
      if (["net::ERR_INTERNET_DISCONNECTED", "net::ERR_ABORTED"].includes(r.failure()?.errorText ?? "")) return
      problems.push(`request failed: ${r.url()} ${r.failure()?.errorText}`)
    })
    page.on("response", (r) => {
      if (r.status() >= 400) problems.push(`HTTP ${r.status()} ${r.request().method()} ${r.url()}`)
    })
    // Keep the target route cold until the click, even when Next prefetches visible links.
    await page.route(/\/(storefront|scenes\/[^/?]+)\?/, (route) =>
      route.request().headers()["next-router-prefetch"] ? route.abort("aborted") : route.fallback()
    )
    await use()
    expect(problems, "page problems").toEqual([])
  },
})
test.beforeEach(({ api, guard }) => void [api, guard])

const DRAFT = "Half a thought about the shop"
const failed = (page: Page) => page.getByText("This page couldn't load")

// Simulate a missing Storefront module without breaking the shell or a sibling's prefetch.
// Resolve this build's scripts from Next's generated metadata without evaluating the JS.
function storefrontScripts() {
  const manifest = new URL(
    "../../../../apps/flow/.next/server/app/(app)/storefront/page_client-reference-manifest.js",
    import.meta.url
  )
  const source = readFileSync(manifest, "utf8")
  const data = JSON.parse(source.slice(source.indexOf('{"moduleLoading"')).replace(/;\s*$/, "")) as {
    entryJSFiles: Record<string, string[]>
  }
  const files = Object.entries(data.entryJSFiles)
  const isPage = ([name]: [string, string[]]) => name.endsWith("/storefront/page")
  const shared = new Set(files.filter((entry) => !isPage(entry)).flatMap(([, paths]) => paths))
  const scripts = files.filter(isPage).flatMap(([, paths]) => paths)
    .filter((path) => !shared.has(path)).map((path) => "/_next/" + path)
  expect(scripts.length, "Storefront has a separate client bundle").toBeGreaterThan(0)
  return new Set(scripts)
}

async function openStorefront(page: Page) {
  await (await openNavigation(page)).getByRole("link", { name: "Storefront", exact: true }).click()
}

/**
 * Online at the tap: the page's code is cut off as it starts loading (the browser still says
 * online), then the network is gone. Returns `back()` to bring it back.
 */
async function dropMidNavigation(page: Page, { offline = true, open = openStorefront } = {}) {
  const target = open === openStorefront ? storefrontScripts() : undefined
  const matches = (url: URL) => target ? target.has(url.pathname) : url.pathname.startsWith("/_next/static/")
  down.set(page, true)
  await page.route(matches, (route) =>
    down.get(page) ? route.abort("internetdisconnected") : route.fallback()
  )
  await Promise.all([
    page.waitForEvent("requestfailed", (request) =>
      matches(new URL(request.url())) && request.failure()?.errorText === "net::ERR_INTERNET_DISCONNECTED"
    ),
    open(page),
  ])
  if (offline) {
    // Let the route payload arrive and the missing script reach the error boundary.
    // Going offline before that point can abort navigation itself on slower runners.
    await expect(failed(page)).toBeVisible()
    await page.context().setOffline(true)
  }
  return async () => {
    down.set(page, false)
    if (offline) await page.context().setOffline(false)
  }
}

async function start(page: Page, api: Parameters<typeof designs>[0]) {
  designs(api)
  // Orb-first home has no message box: the draft is typed in a scene's dock.
  await page.goto("/scenes/pulse")
  await page.getByLabel(v.message).fill(DRAFT)
}

test("P3-5 a page that couldn't load keeps Flow around it and loads once back online", async ({ page, api }) => {
  await start(page, api)
  const back = await dropMidNavigation(page)
  await expect(failed(page)).toBeVisible()
  // Flow stays: the header, the dock with the draft, a way home. Never "Nothing was changed" as a crash.
  await expect(page.getByRole("banner")).toBeAttached()
  await expect(dock(page)).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
  await expect(page.getByRole("link", { name: "Go to the start" })).toBeVisible()
  await expect(page.getByText("This screen stopped working")).toHaveCount(0)
  await expectNoHorizontalScroll(page)
  await page.waitForTimeout(2_500)
  await back() // the `online` event retries once by itself
  await expect(page.getByRole("heading", { level: 1, name: "Storefront design" })).toBeVisible()
  await expect(page).toHaveURL(/\/storefront$/)
  await expect(dock(page)).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
})

test("P3-5 Try again offline stays put and says why; online it loads the page", async ({ page, api }) => {
  await start(page, api)
  const back = await dropMidNavigation(page)
  await expect(failed(page)).toBeVisible()
  const retry = page.getByRole("button", { name: "Try again" })
  await retry.click()
  await expect(failed(page)).toBeVisible()
  await expect(page.getByText("You're offline. This page loads again once you're back online.")).toBeVisible()
  await expect(dock(page)).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)

  // Back online: the `online` event loads it by itself.
  await back()
  await expect(page.getByRole("heading", { level: 1, name: "Storefront design" })).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
})

test("P3-5 the code failed but the browser stayed online: Try again loads that page for real", async ({ page, api }) => {
  await start(page, api)
  const back = await dropMidNavigation(page, { offline: false })
  await expect(failed(page)).toBeVisible()
  await expect(page.getByText("Check your connection, then try again. Nothing was changed.")).toBeVisible()
  await back() // no `online` event: only Try again can bring the page
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(page.getByRole("heading", { level: 1, name: "Storefront design" })).toBeVisible()
  await expect(page).toHaveURL(/\/storefront$/)
  await expect(dock(page)).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
})

test("P3-5 a failed scene retries its code in place", async ({ page, api }) => {
  // The draft is typed on the storefront (its own code), so no scene's code has loaded yet.
  designs(api)
  await page.goto("/storefront")
  await page.getByLabel(v.message).fill(DRAFT)
  await page.getByRole("button", { name: "Back to home" }).click()
  await expect(page.getByRole("region", { name: sc.yourFlow })).toBeVisible()
  const back = await dropMidNavigation(page, {
    offline: false,
    open: (p) => p.getByRole("region", { name: sc.yourFlow }).getByRole("link").first().click(),
  })
  await expect(failed(page)).toBeVisible()
  await expect(page).toHaveURL(/\/scenes\//)
  await back()
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(failed(page)).toHaveCount(0)
  await expect(page.getByText(sc.sceneError)).toHaveCount(0)
  await expect(page.locator("#scene-title")).toBeVisible()
  await expect(page).toHaveURL(/\/scenes\//)
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
})

test("a queued return home takes priority over reloading the failed scene", async ({ page }) => {
  await page.goto("/")
  const card = page.getByRole("region", { name: sc.yourFlow }).getByRole("link").first()
  await expect(card).toBeVisible()
  const reconnect = await dropMidNavigation(page, { open: () => card.click() })
  await page.getByLabel(v.message).fill(DRAFT)
  await page.getByRole("button", { name: s.backHome }).click()
  await expect(notice(page)).toBeVisible()

  const reloads: string[] = []
  page.on("request", (request) => {
    if (request.isNavigationRequest() && request.frame() === page.mainFrame())
      reloads.push(request.url())
  })
  await reconnect()
  await expect(page.locator("[data-home-orb]")).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
  expect(reloads).toEqual([])

  // Next may remember the rejected module even though the connection is back.
  await card.click()
  await expect(page).toHaveURL(/\/scenes\//)
  await expect(page.locator("#scene-title")).toBeVisible()
  await expect(failed(page)).toHaveCount(0)
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
  expect(reloads).toEqual([])
})

test("a failed scene can reopen with a pending review and the same session", async ({ page }) => {
  const agent = await fakeAgent(page)
  const decisions = watch(page, "confirm")
  await page.goto("/")
  await startText(page)
  await page.getByLabel(v.message).fill(DRAFT)
  agent.call("orders_create", { body: { reference: "Flow e2e order" } })
  await expect(scene(page)).toContainText("Confirm action 135790")
  await taskLine(page)
  const card = page.getByRole("region", { name: sc.yourFlow }).getByRole("link").first()
  const reconnect = await dropMidNavigation(page, { open: () => card.click() })
  await page.locator("[data-flow-home]").click()
  await expect(notice(page)).toBeVisible()
  await reconnect()
  await expect(card).toBeVisible()
  await card.click()
  await expect(page.locator("#scene-title")).toBeVisible()
  await expect(page.getByLabel(v.message)).toHaveText(DRAFT)
  await taskLine(page)
  await backToCard(page)
  await expect(scene(page)).toContainText("Confirm action 135790")
  expect(agent.connections).toBe(1)
  expect(decisions).toEqual([])
})
