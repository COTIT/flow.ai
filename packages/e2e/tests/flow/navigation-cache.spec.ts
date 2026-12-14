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
