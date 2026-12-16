import type { Page } from "@playwright/test"

import { mockApi, type MockReply } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role, staffLogin } from "./api"
import { batches, transfers } from "./supply.api"
import { farmerHome } from "./farmer.api"
import { officerHome } from "./officer-records.api"
import { W, crops, total, villages } from "./tower.api"

type Role = "farmer" | "field_officer" | "ops" | "admin"

/** Every surface's home reads, so a test can land anywhere; the guard still fails on anything else. */
const homes: Record<string, MockReply> = {
  ...farmerHome,
  ...officerHome,
  [`GET ${W}/villages`]: villages,
  [`GET ${W}/crops`]: crops,
  [`GET ${W}/pue-requests`]: total(2),
  [`GET ${W}/buyer-demands`]: total(1),
}

const memberships = (roles: Role[]) => roles.map((r) => role(r, r === "ops" || r === "admin" ? null : { id: "v1", name: "Ilundo" }))

/** Signed in with `roles`, every tour seen; opens `path`. */
async function as(page: Page, roles: Role[], path: string, extra: Record<string, MockReply> = {}) {
  await seedSession(page)
  await page.addInitScript(() =>
    localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["farmer:u1", "officer:u1", "ops:u1"])),
  )
  await mockApi(page, { ...homes, "GET /farm/me": me({ memberships: memberships(roles) }), ...extra })
  await page.goto(path)
}

const home: Record<Role, RegExp> = {
  farmer: /\/farm$/,
  field_officer: /\/officer$/,
  ops: /\/ops$/,
  admin: /\/ops$/,
}

for (const r of ["farmer", "field_officer", "ops", "admin"] as const) {
  test(`one ${r} role opens on its own home`, async ({ page }) => {
    await as(page, [r], "/")
    await expect(page).toHaveURL(home[r])
    await expectNoHorizontalScroll(page)
  })
}

test("ops sign in by email and land on the ops home with its queue totals", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  await mockApi(page, { ...homes, "POST /login": staffLogin, "GET /farm/me": me({ name: "Juma Ops", memberships: memberships(["ops"]) }) })
  await page.goto("/login")
  await page.getByLabel("Phone number or email").fill("juma@ruaha.test")
  await page.getByLabel("Password").fill("ops-password")
  await page.getByRole("button", { name: "Sign in" }).click()
  await expect(page).toHaveURL(/\/ops$/)
  await expect(page.getByTestId("ops-queue-requests")).toContainText("2")
})

test("two roles pick one on the role picker and land on its home", async ({ page }) => {
  await as(page, ["field_officer", "ops"], "/")
  await expect(page).toHaveURL(/\/select-role$/)
  await expect(page.getByTestId("select-role-field_officer")).toContainText("Field officer")
  await expect(page.getByTestId("select-role-ops")).toContainText("Whole project")
  // The project is named as people know it, not by its slug.
  await expect(page.getByTestId("select-role-ops")).toContainText("Ruaha demo")
  await expect(page.getByTestId("select-role-ops")).not.toContainText("ruaha-demo")
  await expectNoHorizontalScroll(page)

  await page.getByTestId("select-role-ops").click()
  await expect(page).toHaveURL(/\/ops$/)
  await expect(page.getByTestId("ops-queue-requests")).toContainText("2")
})

// The guard is UX (the API is the boundary): a screen outside the role sends the user to their own home.
const outside: [Role, string][] = [
  ["farmer", "/ops/dispatch"],
  ["farmer", "/officer/verify"],
  ["farmer", "/ops/tower"],
  ["field_officer", "/ops/villages"],
  ["field_officer", "/ops/dispatch"],
  ["field_officer", "/farm/passbook"],
  ["ops", "/farm/passbook"],
  ["admin", "/farm"],
]

for (const [r, path] of outside) {
  test(`a ${r} sent to ${path} lands on their own home`, async ({ page }) => {
    await as(page, [r], path)
    await expect(page).toHaveURL(home[r])
  })
}

test("signed out, a deep link goes to sign-in and keeps where it was going", async ({ page }) => {
  await mockApi(page, {})
  await page.goto("/ops/dispatch")
  await expect(page).toHaveURL(/\/login\?redirect=/)
  expect(decodeURIComponent(page.url())).toContain("/ops/dispatch")
})

test("admin assigns Operations to another member only after confirmation", async ({ page }) => {
  await as(page, ["admin"], "/ops", {
    [`GET ${W}/memberships`]: total(0),
    [`GET ${W}/memberships/candidates`]: { body: { data: [{ id: "u1", name: "Self" }, { id: "u2", name: "Juma" }], meta: { last_page: 1 } } },
    [`POST ${W}/memberships`]: { body: { data: {} } },
  })
  await page.getByText("Staff access", { exact: true }).click()
  const member = page.getByLabel("Workspace member")
  await member.selectOption("u2")
  await expect(member.locator('option[value="u1"]')).toHaveCount(0)
  await page.getByRole("button", { name: "Assign role" }).click()
  const request = page.waitForRequest(r => r.method() === "POST" && r.url().endsWith("/memberships"))
  await page.getByTestId("confirm-dialog-confirm").click()
  expect((await request).postDataJSON()).toEqual({ user_id: "u2", role: "ops" })
})

test("privacy reminder needs explicit consent and clears on withdrawal", async ({ page }) => {
  const notice = { revision: 3, text_en: "Current notice", accepted: false, sms: false, sms_available: true }
  await as(page, ["ops"], "/ops", {
    [`GET ${W}/privacy`]: { body: { data: notice } },
    [`PUT ${W}/privacy/choice`]: { body: { data: { ...notice, accepted: true, sms: true } } },
  })
  await page.getByTestId("user-menu-trigger").click()
  await page.getByTestId("privacy-settings").click()
  const dialog = page.getByRole("dialog")
  const checks = dialog.getByRole("checkbox")
  await expect(checks.nth(1)).toBeDisabled()
  await checks.first().check()
  await expect(checks.nth(1)).not.toBeChecked()
  await checks.nth(1).check()
  const request = page.waitForRequest(r => r.url().endsWith("/privacy/choice"))
  await dialog.getByText("Save my choices").click()
  expect((await request).postDataJSON()).toEqual({ revision: 3, accepted: true, sms: true })
  await checks.first().uncheck()
  await expect(checks.nth(1)).not.toBeChecked()
  await expect(checks.nth(1)).toBeDisabled()
})

test("trace a received lot and download only matching lots", async ({ page }) => {
  await as(page, ["ops"], "/ops", {
    [`GET ${W}/supply-batches`]: batches,
    [`GET ${W}/supply-corrections`]: total(0),
    "GET /workspace/w1/supply-transfers": transfers,
  })
  await page.getByText("Trace and export supply lots").click()
  await page.getByLabel("Inspect a lot").selectOption("b1")
  await expect(page.getByText(/AFM-R-01/)).toBeVisible()
  const download = page.waitForEvent("download")
  const button = page.getByRole("button", { name: /Download all matching lots/ })
  await button.click()
  expect((await download).suggestedFilename()).toBe("ruaha-lots.xlsx")
  await page.getByRole("searchbox").fill("unknown")
  await expect(button).toHaveCount(0)
  await expect(page.getByText(/AFM-R-01/)).toHaveCount(0)
  await expectNoHorizontalScroll(page)
})
