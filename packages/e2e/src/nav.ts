import { expect, type Page } from "@playwright/test"

const menu = (page: Page) => page.getByRole("navigation", { name: "Main menu" })

// The entry's own name, plus the count badge some entries carry ("Orders 12").
const entry = (page: Page, label: string) =>
  menu(page).getByRole("link", {
    name: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}( \\d+)?$`),
  })

/** On a phone the menu is a sheet behind "Open menu"; this opens it (no-op on a desktop). */
export async function openMenu(page: Page) {
  // By width, not by whether the button is drawn yet: a slow first paint skipped the click.
  if ((page.viewportSize()?.width ?? 0) >= 768) return
  // Already open (e.g. still open after picking a workspace).
  if (await menu(page).isVisible()) return
  await page.getByRole("button", { name: "Open menu" }).click()
  await expect(menu(page)).toBeVisible()
}

/** Opens an Office page from the sidebar, by its menu label. */
export async function goTo(page: Page, label: string) {
  // shortcut: clicks the flat sidebar link; when entries move into group flyouts, change only
  // this body (type the label into the "Find a page" searchbox + Enter, or hover the group, click).
  await openMenu(page)
  await entry(page, label).click()
}

/** The sidebar offers (or, with visible false, does not offer) this entry. */
export async function expectNavItem(page: Page, label: string, visible = true) {
  // shortcut: reads the flat sidebar; with flyouts, change only this body (search or open the group).
  await openMenu(page)
  if (visible) await expect(entry(page, label), label).toBeVisible()
  else await expect(entry(page, label), label).toHaveCount(0)
}
