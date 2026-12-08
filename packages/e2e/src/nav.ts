import { expect, type Page } from "@playwright/test"

export const menu = (page: Page) =>
  page.getByRole("navigation", { name: "Main menu" })

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
/** A page's link name: its label, plus the count badge some carry ("Orders 12"). */
export const entryName = (label: string) =>
  new RegExp(`^${escape(label)}( \\d+)?$`)

/** On a phone the menu is a sheet behind "Open menu"; this opens it (no-op on a desktop). */
export async function openMenu(page: Page) {
  // By width, not by whether the button is drawn yet: a slow first paint skipped the click.
  if ((page.viewportSize()?.width ?? 0) >= 768) return
  // Already open (e.g. still open after picking a workspace).
  if (await menu(page).isVisible()) return
  await page.getByRole("button", { name: "Open menu" }).click()
  await expect(menu(page)).toBeVisible()
}

/** Types into "Find a page" and waits for the answer (a result count, or none found). */
async function find(page: Page, text: string) {
  await openMenu(page)
  await menu(page).getByRole("searchbox", { name: "Find a page" }).fill(text)
  await expect(
    menu(page).getByText(/^(No pages found|\d+ pages? found)$/)
  ).toBeAttached()
  return menu(page).getByRole("list", { name: "Find a page" })
}

/** Opens an Office page from the menu, by its label: Find a page, then the exact result. */
export async function goTo(page: Page, label: string) {
  const results = await find(page, label)
  // The exact result, not Enter on the first: "Returns" also finds "Purchase returns".
  await results.getByRole("link", { name: entryName(label) }).click()
}

/** The menu offers (or, with visible false, does not offer) this page: asked through Find a page. */
export async function expectNavItem(page: Page, label: string, visible = true) {
  const link = (await find(page, label)).getByRole("link", {
    name: entryName(label),
  })
  if (visible) await expect(link, label).toBeVisible()
  else await expect(link, label).toHaveCount(0)
  await menu(page).getByRole("searchbox", { name: "Find a page" }).fill("")
}

/**
 * Opens a menu group (Sell, Buy, Group, Settings…) and returns where its pages show: the flyout
 * on a desktop, the drilled-in menu (with its Back row) on a phone.
 */
export async function openGroup(page: Page, label: string) {
  await openMenu(page)
  await menu(page).getByRole("button", { name: entryName(label) }).click()
  if ((page.viewportSize()?.width ?? 0) < 768) {
    await expect(menu(page).getByRole("button", { name: "Back" })).toBeVisible()
    return menu(page)
  }
  const flyout = page.getByRole("dialog", { name: label })
  await expect(flyout).toBeVisible()
  return flyout
}
