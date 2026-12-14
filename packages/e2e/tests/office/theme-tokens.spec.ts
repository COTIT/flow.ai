import { expectThemeGrounds } from "../../src/theme"
import { test } from "../../src/test"

test("office paints Flow light and dark surfaces", async ({ page }) => {
  await expectThemeGrounds(page, "/login", "flow")
})
