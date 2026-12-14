import { expect, test } from "./storefront-api"
import { openNavigation } from "./shell"
import { HONEY } from "./scenes-api"

test.beforeEach(({ api }) => void api)

test("a pending destination gives feedback before the route answers", async ({
  page,
}) => {
  let release!: () => void
  const held = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route("**/dashboard**", async (route) => {
    if (route.request().headers().rsc) await held
    await route.continue()
  })
  await page.goto("/")
  const nav = await openNavigation(page)
  const link = nav.locator('a[href="/dashboard"]')
  try {
    await link.click()
    await expect(
      page.locator("[data-nav-pending], [data-route-loading]").first()
    ).toBeAttached({ timeout: 1500 })
  } finally {
    release()
  }
  await expect(page.locator(".sf-dashboard")).toBeVisible()
})

test("authorized stock survives reload and refreshes behind the visible list", async ({
  page,
}) => {
  await page.goto("/scenes/stock")
  const row = page.locator(`[data-record="${HONEY}"]`)
  await expect(row).toBeVisible()
  await expect
    .poll(() =>
      page.evaluate(async () =>
        (await indexedDB.databases()).map((db) => db.name)
      )
    )
    .toContain("genesy.query-cache")
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          new Promise<boolean>((resolve) => {
            const db = indexedDB.open("genesy.query-cache")
            db.onsuccess = () => {
              const read = db.result
                .transaction("cache")
                .objectStore("cache")
                .getAll()
              read.onsuccess = () => {
                resolve(JSON.stringify(read.result).includes("Raw Honey 500g"))
                db.result.close()
              }
            }
          })
      )
    )
    .toBe(true)
  const button = page.getByRole("button", { name: "Refresh", exact: true })
  const position = await button.boundingBox()
  let authorize!: () => void, refresh!: () => void
  const me = new Promise<void>((resolve) => {
    authorize = resolve
  })
  const stock = new Promise<void>((resolve) => {
    refresh = resolve
  })
  await page.route("**/v1/me", async (r) => {
    await me
    await r.fallback()
  })
  await page.route("**/v1/workspace/w1/attention", async (r) => {
    await stock
    await r.fallback()
  })
  try {
    await page.reload()
    await expect(row).toHaveCount(0)
    authorize()
    await expect(row).toBeVisible()
    await expect(
      page.locator('[data-freshness="refreshing"] svg')
    ).toBeVisible()
    expect(await button.boundingBox()).toEqual(position)
    await row.click()
    await expect(row).toHaveAttribute("aria-pressed", "true")
  } finally {
    authorize()
    refresh()
  }
  await expect(page.locator("[data-freshness]")).toHaveAttribute(
    "data-freshness",
    "fresh"
  )
})

test("disconnect keeps the authorized view and announces stale data, reconnect refreshes", async ({
  page,
}) => {
  await page.goto("/scenes/stock")
  const row = page.locator(`[data-record="${HONEY}"]`)
  await expect(row).toBeVisible()
  await page.context().setOffline(true)
  try {
    await expect(row).toBeVisible()
    await expect(page.locator("[data-freshness]")).toHaveAttribute(
      "data-freshness",
      "offline"
    )
  } finally {
    await page.context().setOffline(false)
  }
  await expect(page.locator("[data-freshness]")).toHaveAttribute(
    "data-freshness",
    "fresh"
  )
})

test("an already visible dashboard link opens warm content without waiting for the dynamic round trip", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto("/")
  const nav = await openNavigation(page)
  const link = nav.locator('a[href="/dashboard"]')
  await expect(link).toBeVisible()
  await page.waitForLoadState("networkidle")
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route("**/dashboard**", async (r) => {
    if (r.request().headers().rsc) await hold
    await r.continue()
  })
  try {
    await link.click()
    await expect(page.locator(".sf-dashboard")).toBeVisible({ timeout: 1500 })
  } finally {
    release()
  }
})

test("workspace reads start only after membership has been verified", async ({
  page,
}) => {
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  const reads: string[] = []
  page.on("request", (request) => {
    if (request.url().includes("/v1/workspace/")) reads.push(request.url())
  })
  await page.route("**/v1/me", async (route) => {
    await hold
    await route.fallback()
  })
  try {
    await page.goto("/scenes/stock")
    await expect(
      page.getByRole("status").filter({ hasText: "Loading" })
    ).toBeVisible()
    expect(reads).toEqual([])
  } finally {
    release()
  }
  await expect(page.locator(`[data-record="${HONEY}"]`)).toBeVisible()
})

test.describe("revocation", () => {
  test.use({
    allow: { responses: [{ url: "/v1/me/workspaces", status: 403 }] },
  })
  test("a rejected membership refresh hides the existing workspace immediately", async ({
    page,
  }) => {
    await page.goto("/scenes/stock")
    const row = page.locator(`[data-record="${HONEY}"]`)
    await expect(row).toBeVisible()
    await page.route("**/v1/me/workspaces", (r) =>
      r.fulfill({ status: 403, json: { message: "Forbidden" } })
    )
    const denied = page.waitForResponse(
      (r) => r.url().endsWith("/v1/me/workspaces") && r.status() === 403
    )
    await page.context().setOffline(true)
    await page.context().setOffline(false)
    await denied
    await expect(row).toHaveCount(0, { timeout: 1500 })
  })
})

test("pending scene link highlights its card before the route arrives", async ({
  page,
}) => {
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route("**/scenes/**", async (route) => {
    if (route.request().headers().rsc) await hold
    await route.fallback()
  })
  try {
    await page.goto("/")
    const card = page
      .locator('[aria-labelledby="your-flow-title"] a[href^="/scenes/"]')
      .first()
    await card.click()
    await expect(
      card
        .locator("[data-nav-pending]")
        .or(page.locator("[data-route-loading]"))
        .first()
    ).toBeAttached({ timeout: 1500 })
  } finally {
    release()
  }
  await expect(page).toHaveURL(/\/scenes\//)
})
