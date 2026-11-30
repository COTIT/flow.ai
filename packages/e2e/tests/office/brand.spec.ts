import { expectBrand } from "../../src/brand"
import { emptyOverview, test } from "./fake-api"

test.beforeEach(({ api }) => emptyOverview(api))

test("Office home carries the Sayla name in light and dark", async ({ page }, info) => {
  await expectBrand(page, info, { app: "office", path: "/", title: /Sayla Office/ })
})
