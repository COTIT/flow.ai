import type { Page } from "@playwright/test"
import { expect, member, test } from "./storefront-api"
import { openNavigation } from "./shell"
import { HONEY } from "./scenes-api"

async function waitForSavedStock(page: Page) {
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
}

// Trigger TanStack's reconnect revalidation without dropping unrelated in-flight chunks.
async function revalidate(page: Page) {
  await page.evaluate(() => {
    window.dispatchEvent(new Event("offline"))
    window.dispatchEvent(new Event("online"))
  })
}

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
  await waitForSavedStock(page)
  const button = page.getByRole("button", { name: "Refresh", exact: true })
  let position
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
    await page.evaluate(() => document.fonts.ready.then(() => true))
    position = await button.boundingBox()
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
  expect(await button.boundingBox()).toEqual(position)
})

test("disconnect keeps the authorized view and announces stale data, reconnect refreshes", async ({
  page,
}) => {
  await page.goto("/scenes/stock")
  const row = page.locator(`[data-record="${HONEY}"]`)
  await expect(row).toBeVisible()
  await page.waitForLoadState("networkidle")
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
    await revalidate(page)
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

test("a permission reduction also clears memory-only orders before refreshing", async ({
  page,
}) => {
  await page.goto("/scenes/orders")
  const order = page.locator('[data-row="o1"]')
  await expect(order).toBeVisible()
  let release!: () => void
  const hold = new Promise<void>((r) => {
    release = r
  })
  await page.route("**/v1/workspace/w1/orders?**", async (r) => {
    await hold
    await r.fallback()
  })
  await page.route("**/v1/me", (r) =>
    r.fulfill({ json: { data: { user: member } } })
  )
  try {
    const verified = page.waitForResponse((r) => r.url().endsWith("/v1/me"))
    await revalidate(page)
    await verified
    await expect(
      page.locator('[data-component="orders"] [data-loading]')
    ).toBeVisible()
    await expect(order).toHaveCount(0, { timeout: 2000 })
  } finally {
    release()
  }
})

for (const failure of ["blocked", "quota"] as const) {
  test(`stock remains usable when IndexedDB is unavailable (${failure})`, async ({
    page,
  }) => {
    await page.addInitScript((mode) => {
      if (mode === "blocked") {
        Object.defineProperty(indexedDB, "open", { value: () => ({}) })
      } else {
        Object.defineProperty(IDBObjectStore.prototype, "put", {
          value: function (this: IDBObjectStore) {
            document.body.dataset.failedWrite = "true"
            this.transaction.abort()
            throw new DOMException("Storage full", "QuotaExceededError")
          },
        })
      }
    }, failure)
    await page.goto("/scenes/stock")
    const row = page.locator(`[data-record="${HONEY}"]`)
    await expect(row).toBeVisible()
    if (failure === "quota")
      await expect(page.locator("body")).toHaveAttribute(
        "data-failed-write",
        "true"
      )
    await row.click()
    await expect(row).toHaveAttribute("aria-pressed", "true")
  })
}

test("a snapshot saved with different rights stays hidden after reload", async ({
  page,
}) => {
  await page.goto("/scenes/stock")
  await waitForSavedStock(page)
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route("**/v1/me", (r) =>
    r.fulfill({ json: { data: { user: member } } })
  )
  await page.route("**/v1/workspace/w1/attention", async (r) => {
    await hold
    await r.fallback()
  })
  try {
    await page.reload()
    await expect(
      page.locator('[data-component="stock-list"] [data-loading]')
    ).toBeVisible()
    await expect(page.locator("[data-record]")).toHaveCount(0)
  } finally {
    release()
  }
})
