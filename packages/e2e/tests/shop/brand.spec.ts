import { expectBrand } from "../../src/brand"
import { expect, test } from "../../src/test"

// The shop is AFM's storefront: AFM's name stays; only the platform credit says Sayla.
test("shop home keeps AFM's name and credits Sayla in light and dark", async ({ page }, info) => {
  await expectBrand(page, info, { app: "shop", path: "/", title: /.+/ })
  await expect(page.locator("footer")).toContainText("Batches traced with Sayla")
})
