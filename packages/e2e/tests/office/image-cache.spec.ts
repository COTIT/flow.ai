import type { Page } from "@playwright/test"

import { FILES_ORIGIN } from "../../mock/fixtures.mjs"
import { mockApi } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, test } from "../../src/test"
import { officeApi } from "./api"

// A real raster (1x1 PNG): createImageBitmap needs one; the cache never scales it up.
const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64"
)
const file = `${FILES_ORIGIN}/files/honey.png`
// Every API answer signs the link afresh; the cache must still match it.
const signed = (sig: string) =>
  `${file}?X-Amz-Expires=600&X-Amz-Signature=${sig}`

function products(url: string) {
  return officeApi([
    {
      id: "p1",
      name: "Ilundo Wild Forest Honey",
      product_nr: "P-001",
      reference: null,
      price_incl: "9.00",
      status: "active",
      thumbnail: { url, expires_at: "2099-01-01T00:00:00Z" },
    },
  ])
}

/** The bucket, with the CORS rule the READMEs add; counts what reaches it. */
async function bucket(page: Page) {
  const hits: string[] = []
  await page.route(`${FILES_ORIGIN}/files/**`, (route) => {
    hits.push(route.request().url())
    return route.fulfill({
      contentType: "image/png",
      headers: { "Access-Control-Allow-Origin": "*" },
      body: png,
    })
  })
  return hits
}

const cached = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        const open = indexedDB.open("genesy.images")
        open.onsuccess = () => {
          const db = open.result
          if (!db.objectStoreNames.contains("images")) return resolve(0)
          const count = db.transaction("images").objectStore("images").count()
          count.onsuccess = () => resolve(count.result)
        }
        open.onerror = () => resolve(0)
      })
  )

test.beforeEach(async ({ page }) => {
  await seedSession(page)
})

test("a product thumbnail is fetched once, then shown from the browser's image cache", async ({
  page,
}) => {
  const hits = await bucket(page)
  const api = products(signed("first"))
  await mockApi(page, api)

  await page.goto("/products")
  await expect(
    page.getByRole("cell", { name: "Ilundo Wild Forest Honey" })
  ).toBeVisible()
  await expect.poll(() => hits.length).toBeGreaterThan(0)
  await expect.poll(() => cached(page)).toBe(1)

  // Next visit: a new signature for the same file, served from IndexedDB with no request.
  hits.length = 0
  Object.assign(api, products(signed("second")))
  await page.reload()
  const thumb = page
    .getByRole("row")
    .filter({ hasText: "Ilundo Wild Forest Honey" })
    .locator("img")
  await expect(thumb).toHaveAttribute("src", /^blob:/)
  expect(hits).toEqual([])
})

test("when the browser can't shrink images, the thumbnail still shows from its link", async ({
  page,
}) => {
  // Any failure in the cache (no CORS on the bucket, no OffscreenCanvas, full disk) takes
  // this path; Playwright's fulfilled responses skip CORS checks, so drop OffscreenCanvas.
  await page.addInitScript(() => {
    // @ts-expect-error simulating an older browser
    delete globalThis.OffscreenCanvas
  })
  const hits = await bucket(page)
  await mockApi(page, products(signed("first")))

  await page.goto("/products")
  const thumb = page
    .getByRole("row")
    .filter({ hasText: "Ilundo Wild Forest Honey" })
    .locator("img")
  await expect(thumb).toHaveAttribute("src", signed("first"))
  await expect.poll(() => hits.length).toBeGreaterThan(0)
  expect(await cached(page)).toBe(0)
})
