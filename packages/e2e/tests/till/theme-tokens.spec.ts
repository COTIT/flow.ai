import { expectThemeGrounds } from "../../src/theme"
import { test } from "./fake-till"

test("till paints Flow light and dark surfaces", async ({ page }) => {
  await expectThemeGrounds(page, "/setup", "flow")
})
