import officeEn from "../../../../apps/office/messages/en.json" with { type: "json" }
import {
  emptyOverview,
  expect,
  expectFits,
  expectNavItem,
  menu,
  openMenu,
  test,
} from "./fake-api"

// The assistant moved to Flow. Office keeps only the secure form Flow links to.

for (const path of ["/voice", "/voice?from=%2F"])
  test(`${path} lands on the overview`, async ({ page, api }) => {
    emptyOverview(api)
    await page.goto(path)
    await expect(page).toHaveURL(/\/$/)
    await openMenu(page)
    await expect(
      // .last(): the open page also leads Recent; the menu's own entry comes after it.
      menu(page).getByRole("link", { name: officeEn.nav.overview, exact: true }).last()
    ).toHaveAttribute("aria-current", "page")
  })

test("the menu and the header offer no voice assistant", async ({ page, api }) => {
  emptyOverview(api)
  await page.goto("/")
  await expectNavItem(page, "Voice assistant", false)
  await expect(page.locator('a[href^="/voice"]')).toHaveCount(0)
  await expectFits(page)
})

test("the secure form Flow links to still collects and submits an action", async ({
  page,
  api: _api,
}) => {
  void _api
  let descriptions = 0
  let submitted: unknown
  await page.route("**/api/voice/secure", (route) => {
    const body = route.request().postDataJSON()
    if (body.command === "describe") {
      descriptions++
      return route.fulfill({
        json: {
          id: "email_profiles_create",
          summary: "Create email connection",
          parameters: [],
          body: {
            type: "object",
            required: ["name", "password"],
            properties: {
              name: { type: "string", title: "Connection name" },
              password: { type: "string", title: "Connection password" },
            },
          },
        },
      })
    }
    submitted = body.arguments
    return route.fulfill({
      json: { status: "completed", data: { id: "connection-one" } },
    })
  })
  await page.goto("/voice/secure?operation=email_profiles_create")
  await page.getByLabel("Connection name", { exact: false }).fill("Office email")
  await page
    .getByLabel("Connection password", { exact: false })
    .fill("ui-only-value")
  await page.getByRole("button", { name: "Submit action", exact: true }).click()
  await expect
    .poll(() => submitted)
    .toEqual({
      path: {},
      query: {},
      body: { name: "Office email", password: "ui-only-value" },
    })
  await expect(
    page.getByText('"id": "connection-one"', { exact: false })
  ).toBeVisible()
  // The way back is the overview: the assistant page is gone.
  await expect(
    page
      .getByRole("main")
      .getByRole("link", { name: officeEn.nav.overview, exact: true })
  ).toHaveAttribute("href", "/")
  await expectFits(page)
  // Once, also under development Strict Mode (voice-dev.config.ts).
  expect(descriptions).toBe(1)
})
