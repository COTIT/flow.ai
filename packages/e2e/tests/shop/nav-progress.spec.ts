import type { Page } from "@playwright/test"

import { CATEGORY } from "../../mock/fixtures.mjs"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"

/** Holds the shop server's answer for the coffee category until `release()`. */
async function holdCoffee(page: Page) {
  let release = () => {}
  const gate = new Promise<void>((resolve) => (release = resolve))
  await page.route(
    (url) =>
      url.pathname === "/shop" &&
      url.searchParams.get("category") === CATEGORY.coffee,
    async (route) => {
      await gate
      await route.continue()
    }
  )
  return release
}

const coffeeTile = (page: Page) =>
  page
    .getByRole("region", { name: "Shop by category" })
    .getByRole("link", { name: /^Coffee/ })

test("a click shows the Updating bar above the header until the new page lands", async ({
  page,
}) => {
  // Held from the start, so a link prefetch can't answer the click early.
  const release = await holdCoffee(page)
  await page.goto("/")
  const idle = page.getByTestId("nav-progress")
  // Hydrated: the load-time bar is gone, so screenshots never catch it.
  await expect(idle).toBeHidden()
  await coffeeTile(page).scrollIntoViewIfNeeded()
  const header = await page.getByRole("banner").boundingBox()

  await coffeeTile(page).click()
  const bar = page.getByRole("progressbar", { name: "Updating" })
  await expect(bar).toBeVisible()
  // Fixed 2 px at the very top, full width, and nothing below it moved.
  const box = await bar.boundingBox()
  expect(box).toMatchObject({ x: 0, y: 0, height: 2 })
  expect(box?.width).toBe(page.viewportSize()?.width)
  expect(await page.getByRole("banner").boundingBox()).toEqual(header)
  await expectNoHorizontalScroll(page)

  release()
  await expect(page).toHaveURL(`/shop?category=${CATEGORY.coffee}`, {
    timeout: 15_000,
  })
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Coffee")
  await expect(idle).toBeHidden()
})

test("a new-tab click leaves the bar idle", async ({ page, context }) => {
  await page.goto("/")
  const idle = page.getByTestId("nav-progress")
  await expect(idle).toBeHidden()
  // Record any moment the bar shows, however brief.
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="nav-progress"]')!
    new MutationObserver(() => {
      if (!el.hasAttribute("hidden")) document.body.dataset.barShown = "yes"
    }).observe(el, { attributes: true })
  })

  const tab = context.waitForEvent("page")
  await coffeeTile(page).click({ modifiers: ["ControlOrMeta"] })
  await (await tab).close()
  await page.waitForTimeout(300)
  await expect(page.locator("body")).not.toHaveAttribute("data-bar-shown")
  await expect(page).toHaveURL("/")
})

test("with reduced motion the bar is static", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
  const release = await holdCoffee(page)
  await page.goto("/")
  await expect(page.getByTestId("nav-progress")).toBeHidden()

  await coffeeTile(page).click()
  const bar = page.getByRole("progressbar", { name: "Updating" })
  await expect(bar).toBeVisible()
  const fill = bar.locator("div")
  await expect(fill).toHaveCSS("animation-name", "none")
  expect((await fill.boundingBox())?.width).toBe(page.viewportSize()?.width)

  release()
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Coffee", {
    timeout: 15_000,
  })
  await expect(page.getByTestId("nav-progress")).toBeHidden()
})

test("the server-rendered page shows the bar until scripts take over", async ({
  browser,
  request,
}, testInfo) => {
  const noJs = await browser.newContext({
    ...testInfo.project.use,
    javaScriptEnabled: false,
  })
  const page = await noJs.newPage()
  await page.goto("/shop")
  await expect(
    page.getByRole("progressbar", { name: "Updating" })
  ).toBeVisible()
  await noJs.close()
  // The page streams behind its loading screen; without scripts only the skeleton shows,
  // but the catalogue itself is still in the HTML for crawlers and no-JS clients.
  const html = await (await request.get("/shop")).text()
  expect(html).toMatch(/<h1[^>]*>Shop<\/h1>/)
  expect(html).toContain("Ilundo Wild Forest Honey")
})
