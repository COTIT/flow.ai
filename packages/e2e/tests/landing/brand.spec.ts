import { expectBrand } from "../../src/brand"
import { test } from "../../src/test"

test("landing home carries the Sayla name in light and dark", async ({
  page,
}, info) => {
  await expectBrand(page, info, {
    app: "landing",
    path: "/",
    title: /^Sayla \|/,
  })
})
