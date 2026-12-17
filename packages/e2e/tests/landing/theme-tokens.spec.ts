import { expect, test } from "../../src/test"

test("the Sayla theme uses light and dark backgrounds with matching text", async ({
  page,
}) => {
  for (const [scheme, background, color] of [
    ["light", "rgb(255, 255, 255)", "rgb(23, 32, 25)"],
    ["dark", "rgb(23, 26, 25)", "rgb(245, 247, 244)"],
  ] as const) {
    await page.emulateMedia({ colorScheme: scheme })
    await page.goto("/")
    await expect(page.locator("body")).toHaveCSS("background-color", background)
    await expect(page.locator("body")).toHaveCSS("color", color)
  }
})
