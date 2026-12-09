import type { Page } from "@playwright/test"

import {
  expect,
  expectFits,
  expectNavItem,
  goTo,
  me,
  menu,
  openGroup,
  openMenu,
  paged,
  test,
  WS,
} from "./fake-api"

// The Office menu: Find a page, Pinned + Recent, direct links, and group flyouts (desktop) or
// drill-in panels (phone). Pins and recents live on the API (`api.nav`, faked per test).

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 0) < 768
const desktopOnly = (page: Page) =>
  test.skip(isPhone(page), "a phone has no hover or flyouts; it drills in")

/** Leaves a group: Back on a phone, Esc on a desktop flyout. */
async function leaveGroup(page: Page) {
  if (isPhone(page)) await menu(page).getByRole("button", { name: "Back" }).click()
  else await page.keyboard.press("Escape")
}

const region = (page: Page, name: "Pinned" | "Recent") =>
  menu(page).getByRole("region", { name })

test.beforeEach(async ({ api, page }) => {
  api
    .on("GET", "/workspace/:ws/products", () => paged([]))
    .on("GET", "/workspace/:ws/products/stocks", () => paged([]))
  await page.goto("/products")
  await expect(page.getByText("No products yet.")).toBeVisible()
})

test("a group opens its flyout on click, to the right, inside the screen, without scrolling", async ({
  page,
}) => {
  desktopOnly(page)
  // Group has the most columns, Settings sits at the foot: both must fit.
  for (const name of ["Group", "Settings"]) {
    const flyout = await openGroup(page, name)
    await expect(flyout.getByRole("link").first()).toBeVisible()
    const box = (await flyout.boundingBox())!
    const button = (await menu(page).getByRole("button", { name }).boundingBox())!
    const { w, h, y } = await page.evaluate(() => ({
      w: innerWidth,
      h: innerHeight,
      y: scrollY,
    }))
    expect(box.x, `${name} opens to the right`).toBeGreaterThanOrEqual(
      button.x + button.width
    )
    expect(box.x + box.width, `${name} fits across`).toBeLessThanOrEqual(w)
    expect(box.y, `${name} below the top`).toBeGreaterThanOrEqual(0)
    expect(box.y + box.height, `${name} fits down`).toBeLessThanOrEqual(h)
    expect(y, "the page did not scroll").toBe(0)
    await expectFits(page)
    await page.keyboard.press("Escape")
    await expect(flyout).toBeHidden()
  }
})

test("hovering a group opens its flyout; moving away closes it", async ({ page }) => {
  desktopOnly(page)
  await menu(page).getByRole("button", { name: "Sell" }).hover()
  const flyout = page.getByRole("dialog", { name: "Sell" })
  await expect(flyout).toBeVisible()
  await expect(flyout.getByRole("link", { name: "Invoices" })).toBeVisible()
  expect(await page.evaluate(() => scrollY)).toBe(0)
  await page.mouse.move(900, 700)
  await expect(flyout).toBeHidden()
})

test("keyboard: Enter or ArrowRight opens a group, arrows move, Esc and ArrowLeft close back to the button", async ({
  page,
}) => {
  desktopOnly(page)
  const sell = menu(page).getByRole("button", { name: "Sell" })
  const flyout = page.getByRole("dialog", { name: "Sell" })
  await sell.focus()
  await page.keyboard.press("ArrowRight")
  await expect(flyout).toBeVisible()
  const links = flyout.locator("[data-nav-link]")
  await expect(links.first()).toBeFocused()
  await page.keyboard.press("ArrowDown")
  await expect(links.nth(1)).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(flyout).toBeHidden()
  await expect(sell).toBeFocused()

  await page.keyboard.press("Enter")
  await expect(flyout).toBeVisible()
  await expect(links.first()).toBeFocused()
  await page.keyboard.press("ArrowLeft")
  await expect(flyout).toBeHidden()
  await expect(sell).toBeFocused()
})

test("Cmd/Ctrl+K puts the cursor in Find a page", async ({ page }) => {
  await openMenu(page)
  await page.keyboard.press("ControlOrMeta+k")
  await expect(
    menu(page).getByRole("searchbox", { name: "Find a page" })
  ).toBeFocused()
})

test("Find a page: “exchange” finds Exchange rates with where it sits; Enter opens it", async ({
  page,
  api,
}) => {
  api
    .on("GET", "/workspace/:ws/workflows/fx-rates/runs", () => paged([]))
    .on("GET", "/workspace/:ws/group/fx-tolerances", () => ({ data: [] }))
  await openMenu(page)
  const box = menu(page).getByRole("searchbox", { name: "Find a page" })
  await box.fill("exchange")
  const results = menu(page).getByRole("list", { name: "Find a page" })
  await expect(results.getByRole("link")).toHaveCount(1)
  await expect(results.getByRole("link", { name: "Exchange rates" })).toBeVisible()
  await expect(results.getByText("Group · Close & control")).toBeVisible()
  await expectFits(page)
  await box.press("Enter")
  await expect(page).toHaveURL(/\/integrations\/fx-rates$/)
})

test("Find a page: a word that matches nothing says so", async ({ page }) => {
  await openMenu(page)
  await menu(page).getByRole("searchbox", { name: "Find a page" }).fill("zzqx")
  await expect(menu(page).getByText("No page called “zzqx”")).toBeVisible()
  await expect(menu(page).getByRole("link", { name: /zzqx/ })).toHaveCount(0)
  await expectFits(page)
})

test("pins: three fit; a fourth asks which to replace, and the new list is saved", async ({
  page,
  api,
}) => {
  const sell = await openGroup(page, "Sell")
  for (const name of ["Orders", "Invoices", "Payments"])
    await sell.getByRole("button", { name: `Pin ${name}` }).click()
  await expect
    .poll(() => api.nav.pinsSent.at(-1))
    .toEqual(["/orders", "/invoices", "/payments"])
  await sell.getByRole("button", { name: "Pin Returns" }).click()

  const dialog = page.getByRole("alertdialog", { name: "You can pin 3 pages." })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByText("Which one should Returns replace?")).toBeVisible()
  await dialog.getByRole("button", { name: "Replace Invoices" }).click()
  await expect(dialog).toBeHidden()
  await expect
    .poll(() => api.nav.pinsSent.at(-1))
    .toEqual(["/orders", "/sales-returns", "/payments"])
  expect(api.nav.pinsSent).toHaveLength(4)

  await leaveGroup(page)
  const pinned = region(page, "Pinned")
  for (const name of ["Orders", "Returns", "Payments"])
    await expect(pinned.getByRole("link", { name })).toBeVisible()
  await expect(pinned.getByRole("link", { name: "Invoices" })).toHaveCount(0)
  await expectFits(page)
})

test("recent pages: the page opened leads at once, the one before moves to second, and the order is saved", async ({
  page,
  api,
}) => {
  await expect.poll(() => api.nav.visitsSent).toContain("/products")
  const names = () => region(page, "Recent").getByRole("link")
  await goTo(page, "Stock")
  await expect(page).toHaveURL(/\/stock$/)
  await openMenu(page)
  await expect(names().nth(0)).toHaveAccessibleName("Stock")
  await expect(names().nth(1)).toHaveAccessibleName("Products")
  await expect(names().nth(0)).toHaveAttribute("aria-current", "page")
  await expect.poll(() => api.nav.visitsSent).toContain("/stock")
  await page.reload()
  await openMenu(page)
  await expect(names().nth(0)).toHaveAccessibleName("Stock")
  await expect(names().nth(1)).toHaveAccessibleName("Products")
})

test("hovering a page in a flyout never changes the flyout's width", async ({ page }) => {
  desktopOnly(page)
  const flyout = await openGroup(page, "Group")
  const link = flyout.getByRole("link", { name: "Intercompany bills" })
  await expect(link).toBeVisible()
  // Let the opening animation finish before measuring.
  await flyout.evaluate((el) => Promise.all(el.getAnimations({ subtree: true }).map((a) => a.finished)))
  const before = (await flyout.boundingBox())!.width
  await link.hover()
  await expect(flyout.getByRole("button", { name: "Pin Intercompany bills" })).toBeVisible()
  expect((await flyout.boundingBox())!.width).toBe(before)
})

for (const [pins, rows] of [
  [[], 3],
  [["/orders"], 3],
  [["/orders", "/invoices"], 2],
  [["/orders", "/invoices", "/payments"], 1],
] as const)
  test(`with ${pins.length} pins Recent shows ${rows}, the current page first (pinned left out)`, async ({
    page,
    api,
  }) => {
    api.nav.pins = [...pins]
    api.nav.recent = ["/products", "/orders", "/lots", "/stock", "/till/registers", "/settings/taxes"]
    await page.reload()
    await openMenu(page)
    await expect(region(page, "Pinned").getByRole("link")).toHaveCount(pins.length)
    const recent = region(page, "Recent").getByRole("link")
    await expect(recent).toHaveCount(rows)
    await expect(recent.first()).toHaveAccessibleName("Products")
  })

test("phone: a group drills in, Back returns to the menu", async ({ page }) => {
  test.skip(!isPhone(page), "a desktop opens a flyout instead")
  await openMenu(page)
  const panel = await openGroup(page, "Group")
  await expect(panel.getByText("Group", { exact: true })).toBeVisible()
  await expect(panel.getByRole("link", { name: "Exchange rates" })).toBeVisible()
  await expect(panel.getByRole("button", { name: "Sell" })).toHaveCount(0)
  await expectFits(page)
  await panel.getByRole("button", { name: "Back" }).click()
  await expect(menu(page).getByRole("button", { name: "Sell" })).toBeVisible()
  await expect(menu(page).getByRole("link", { name: "Exchange rates" })).toHaveCount(0)
})

test.describe("a member with only order.list", () => {
  test.beforeEach(async ({ api, page }) => {
    api.on("GET", "/me", () => ({
      data: { user: { ...me, permissions: [{ workspace: WS, permissions: ["order.list"] }] } },
    }))
    await page.goto("/orders")
    await expect(page.getByText("No orders yet.")).toBeVisible()
  })

  test("sees only pages they may open, in groups and in Find a page", async ({ page }) => {
    const sell = await openGroup(page, "Sell")
    await expect(sell.getByRole("link", { name: "Orders" })).toBeVisible()
    await expect(sell.getByRole("link", { name: "Invoices" })).toHaveCount(0)
    await leaveGroup(page)
    await expectNavItem(page, "Orders")
    for (const name of ["Invoices", "Products", "Members", "App keys"])
      await expectNavItem(page, name, false)
  })
})
