import { expectBrand } from "../../src/brand"
import { test } from "./storefront-api"

test.beforeEach(({ api }) => void api)

test("Flow home carries the Sayla name in light and dark", async ({ page }, info) => {
  await expectBrand(page, info, { app: "flow", path: "/", title: /Sayla Flow/ })
})
