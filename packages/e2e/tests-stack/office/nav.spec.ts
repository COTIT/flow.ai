import { menu, openGroup, openMenu } from "../../src/nav"
import { apiAs, cred, expect, loginOffice, test } from "../../src/stack"

// Pins live on the API, per user and workspace: they survive a reload and follow the user to
// another browser.
test("a pinned page stays pinned after a reload and in a new browser", async ({
  page,
  browser,
  request,
}, info) => {
  // One member per project: desktop and 375 px run at once, and pins are per user.
  const owner = info.project.name.includes("mobile")
    ? cred("office (RUAHA)", "admin")
    : cred("office (AFM)", "owner")
  const api = await apiAs(request, owner)
  await api.put(api.ws("/me/nav/pins"), { pins: [] })
  try {
    await loginOffice(page, owner)
    const sell = await openGroup(page, "Sell")
    await sell.getByRole("button", { name: "Pin Invoices" }).click()
    await expect
      .poll(async () => (await api.get<{ pins: string[] }>(api.ws("/me/nav"))).pins)
      .toEqual(["/invoices"])

    const pinned = (p: typeof page) =>
      menu(p).getByRole("region", { name: "Pinned" }).getByRole("link", { name: "Invoices" })
    await page.reload()
    await openMenu(page)
    await expect(pinned(page)).toBeVisible()

    const other = await browser.newContext({ viewport: page.viewportSize() })
    try {
      const fresh = await other.newPage()
      await loginOffice(fresh, owner)
      await openMenu(fresh)
      await expect(pinned(fresh)).toBeVisible()
    } finally {
      await other.close()
    }
  } finally {
    await api.put(api.ws("/me/nav/pins"), { pins: [] })
  }
})
