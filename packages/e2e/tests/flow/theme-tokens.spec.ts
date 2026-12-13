import { expect, test } from "../../src/test"

test("Flow paints the Sayla light and dark grounds", async ({ page }) => {
  for (const [scheme, background, foreground] of [
    ["light", "rgb(255, 255, 255)", "rgb(23, 32, 25)"],
    ["dark", "rgb(23, 26, 25)", "rgb(245, 247, 244)"],
  ] as const) {
    await page.emulateMedia({ colorScheme: scheme })
    await page.goto("/login")
    await expect(page.locator("body")).toHaveCSS("background-color", background)
    await expect(page.locator("body")).toHaveCSS("color", foreground)
  }
})
