import type { Page } from "@playwright/test"

import { PRODUCT } from "../../mock/fixtures.mjs"
import {
  expect,
  expectNoHorizontalScroll,
  expectNoLayoutShift,
  test,
} from "../../src/test"

// Revisits show the page this browser saved (IndexedDB) while the server renders the
// fresh one; first visits show a skeleton. The server is "slow" here because the browser
// holds back the page's RSC response (prefetches pass, so the loading screen is ready).
const HONEY = "Ilundo Wild Forest Honey"

async function slowPage(page: Page, path: string, ms = 2500) {
  await page.route(
    (url) => url.pathname === path,
    async (route) => {
      const headers = route.request().headers()
      if (headers.rsc && !headers["next-router-prefetch"])
        await new Promise((done) => setTimeout(done, ms))
      await route.continue().catch(() => undefined)
    }
  )
}

/** Waits for the router to prefetch `path`'s loading screen; register before goto. */
function watchPrefetch(page: Page) {
  // The route tree alone (`/_tree`) does not carry the loading screen.
  const done = new Set<string>()
  page.on("response", (response) => {
    const request = response.request()
    const headers = request.headers()
    const segment = headers["next-router-segment-prefetch"]
    if (
      headers["next-router-prefetch"] &&
      (headers["next-router-state-tree"] || (segment && segment !== "/_tree"))
    )
      done.add(new URL(request.url()).pathname)
  })
  // Best effort: a route already in the router's cache is not prefetched again.
  return (path: string) =>
    expect
      .poll(() => done.has(path), { timeout: 5000 })
      .toBe(true)
      .catch(() => undefined)
}

/** Keys the shop saved in this browser's page cache. */
const savedKeys = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<string[]>((resolve) => {
        const open = indexedDB.open("genesy.shop-pages", 1)
        open.onupgradeneeded = () => open.result.createObjectStore("pages")
        open.onsuccess = () => {
          const req = open.result
            .transaction("pages")
            .objectStore("pages")
            .getAllKeys()
          req.onsuccess = () => {
            open.result.close()
            resolve(req.result.map(String))
          }
        }
      })
  )

const saved = (page: Page, key: string) =>
  expect.poll(() => savedKeys(page)).toContain(key)

test("first visit shows a skeleton in the page's shape, then the products", async ({
  page,
}) => {
  const prefetched = watchPrefetch(page)
  await page.goto(`/products/${PRODUCT.honey}`)
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(HONEY)
  await slowPage(page, "/shop")
  await prefetched("/shop")

  await page.getByRole("link", { name: "Back to the shop" }).click()
  const skeleton = page.locator("[data-page-skeleton][aria-busy='true']")
  await expect(skeleton).toBeVisible()
  await expectNoHorizontalScroll(page)

  await expect(page.getByRole("link", { name: new RegExp(HONEY) })).toBeVisible(
    { timeout: 15_000 }
  )
  await expect(page.locator("[aria-busy='true']")).toHaveCount(0)
  await expect(page.locator("[data-cached-page]")).toHaveCount(0)
  // The swap lands > 500 ms after the click, so any shift it causes counts.
  await expectNoLayoutShift(page)
})

for (const path of ["/shop", `/products/${PRODUCT.honey}`])
  test(`a full load of ${path} does not shift the page`, async ({ page }) => {
    await page.goto(path)
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible()
    await page.waitForLoadState("networkidle")
    await expectNoLayoutShift(page)
  })

// The same skeletons stream first on a full load (CI paints them): the page that replaces
// one must not move what stays (the footer). A slow client visit shows that swap reliably.
for (const [name, from, link, to] of [
  ["home", "/shop", "African Farmers Market home", "/"],
  ["product", "/shop", HONEY, `/products/${PRODUCT.honey}`],
] as const)
  test(`the ${name} skeleton gives way to the page without a layout shift`, async ({
    page,
  }) => {
    const prefetched = watchPrefetch(page)
    await page.goto(from)
    await slowPage(page, to)
    const target = page.getByRole("link", { name: new RegExp(link) }).first()
    await target.scrollIntoViewIfNeeded()
    await prefetched(to)
    await page.evaluate(() => window.scrollTo(0, 0))
    await target.click()
    await expect(page.locator("[data-page-skeleton]")).toBeVisible()
    await expect(page.locator("[data-page-skeleton]")).toHaveCount(0, {
      timeout: 15_000,
    })
    await expectNoLayoutShift(page)
  })

test("a revisit shows the saved catalogue at once, then the fresh page", async ({
  page,
}) => {
  const prefetched = watchPrefetch(page)
  await page.goto("/shop")
  await saved(page, "/shop")
  await page.getByRole("link", { name: new RegExp(HONEY) }).click()
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(HONEY, {
    timeout: 15_000,
  })

  await slowPage(page, "/shop")
  await prefetched("/shop")
  await page.getByRole("link", { name: "Back to the shop" }).click()
  const cached = page.locator("[data-cached-page]")
  // Long before the 2.5 s server delay ends.
  await expect(
    cached.getByRole("link", { name: new RegExp(HONEY) })
  ).toBeVisible({ timeout: 1500 })
  await expect(page.locator("[aria-busy='true']")).toHaveCount(0)
  await expectNoHorizontalScroll(page)

  await expect(cached).toHaveCount(0, { timeout: 15_000 })
  await expect(
    page.getByRole("link", { name: new RegExp(HONEY) })
  ).toBeVisible()
})

test("a saved product keeps add-to-cart off until the fresh page lands", async ({
  page,
}) => {
  const prefetched = watchPrefetch(page)
  await page.goto(`/products/${PRODUCT.honey}`)
  await saved(page, `/products/${PRODUCT.honey}`)
  await page.getByRole("link", { name: "Back to the shop" }).click()
  await expect(page).toHaveURL("/shop", { timeout: 15_000 })

  await slowPage(page, `/products/${PRODUCT.honey}`)
  const card = page.getByRole("link", { name: new RegExp(HONEY) })
  // Links prefetch their loading screen once on screen; a phone shows the card lower down.
  await card.scrollIntoViewIfNeeded()
  await prefetched(`/products/${PRODUCT.honey}`)
  await card.click()
  const cached = page.locator("[data-cached-page]")
  await expect(cached.getByRole("heading", { level: 1 })).toHaveText(HONEY, {
    timeout: 1500,
  })
  await expect(
    cached.getByRole("button", { name: "Add to cart" })
  ).toBeDisabled()
  await expectNoHorizontalScroll(page)

  await expect(cached).toHaveCount(0, { timeout: 15_000 })
  await expect(
    page.getByRole("button", { name: "Add to cart" }).first()
  ).toBeEnabled()
})

test("cart, checkout, orders and passports are never saved", async ({
  page,
}) => {
  await page.goto("/shop")
  await saved(page, "/shop")
  for (const path of ["/cart", "/checkout", "/b"]) {
    await page.goto(path)
    await page.waitForLoadState("networkidle")
  }
  const keys = await savedKeys(page)
  expect(keys.length).toBeGreaterThan(0)
  for (const key of keys)
    expect(key).toMatch(
      /^(\/s\/[0-9a-f-]+)?(\/|\/shop|\/products\/[^/?]+)?(\?.*)?$/
    )
  expect(
    keys.some((k) => /\/(cart|checkout|orders|preview|b)(\/|\?|$)/.test(k))
  ).toBe(false)
})
