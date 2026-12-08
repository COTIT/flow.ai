import type { Page } from "@playwright/test"

import { mockApi } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"
import { ilundo, noOfficers, OFFICERS, villageList } from "./villages.api"

/**
 * Brenda's testing round (7 Dec 2026): #4 the role was never shown, #5 ops had no way to the
 * redeem screen, #9 the ops nav was a strip cut off on a phone, #16 the bug button was a mystery,
 * #34 the login said nothing about a forgotten password.
 */
const phone = (page: Page) => page.viewportSize()!.width < 640

/** Brenda, admin on the whole project, on the villages screen. */
async function asAdmin(page: Page) {
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  await mockApi(page, {
    "GET /farm/me": me({ name: "Brenda Kiwelu", memberships: [role("admin", null)] }),
    "GET /workspace/w1/farm/villages": villageList(ilundo),
    [OFFICERS]: noOfficers,
  })
  await page.goto("/ops/villages")
  await expect(page.getByTestId("village-row")).toHaveCount(1)
}

test("the name pill says who and which role, and opens the account menu", async ({ page }) => {
  await asAdmin(page)

  const pill = page.getByTestId("user-menu-trigger")
  await expect(pill).toBeVisible()
  await expect(pill).toContainText("Brenda Kiwelu · Administrator")
  await pill.click()
  const menu = page.getByTestId("user-menu-popup")
  await expect(menu.getByTestId("user-menu-roles")).toHaveText("Administrator · Whole project")
  await expect(menu.getByTestId("language-switch")).toBeVisible()
  await expect(menu.getByTestId("user-menu-report")).toHaveText("Report a problem")
  const signOut = menu.getByTestId("sign-out")
  await expect(signOut).toBeVisible()
  // One line, never "Sign / out".
  const box = await signOut.boundingBox()
  expect(box!.height).toBeLessThan(48)
  await expectNoHorizontalScroll(page)
})

test("ops reaches every destination, Redeem voucher included", async ({ page }) => {
  await asAdmin(page)
  const nav = page.getByTestId("nav-sidebar")
  await expect(nav).toBeVisible()

  if (phone(page)) {
    // No cut-off strip: one Menu button, and the sheet lists everything.
    await expect(nav.getByRole("link")).toHaveCount(0)
    await page.getByTestId("nav-menu-open").click()
    const sheet = page.getByTestId("nav-menu-sheet")
    await expect(sheet.getByRole("link", { name: "Redeem voucher" })).toBeVisible()
    await expect(sheet.getByTestId("nav-menu-report")).toBeVisible()
    await expectNoHorizontalScroll(page)
    await sheet.getByRole("link", { name: "Villages" }).click()
    await expect(sheet).toHaveCount(0)
  } else {
    await expect(page.getByTestId("nav-menu-open")).toBeHidden()
    await expect(nav.getByRole("link", { name: "Redeem voucher" })).toBeVisible()
    await expect(nav.getByTestId("nav-report-problem")).toBeVisible()
  }
  await expectNoHorizontalScroll(page)
})

test("the bug button is gone on a phone and labelled on a laptop", async ({ page }) => {
  await asAdmin(page)
  const fab = page.getByTestId("bug-fab")
  if (phone(page)) {
    await expect(fab).toBeHidden()
  } else {
    await fab.hover()
    await expect(page.getByTestId("bug-fab-tooltip")).toBeVisible()
    await expect(page.getByTestId("bug-fab-tooltip")).toHaveText("Report a problem")
  }
})

test("the login says who resets a forgotten password", async ({ page }) => {
  await mockApi(page, {})
  await page.goto("/login")
  await expect(page.getByTestId("login-forgot")).toHaveText(
    "Forgot password? Ask your field officer or the Ruaha office."
  )
  await expectNoHorizontalScroll(page)
})
