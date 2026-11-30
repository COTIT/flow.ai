import { expectBrand } from "../../src/brand"
import { test } from "../../src/test"

// Field is RUAHA's own app: it keeps the Ruaha 360 name and never shows the platform name.
test("Field sign-in keeps the Ruaha 360 name in light and dark", async ({ page }, info) => {
  await expectBrand(page, info, { app: "field", path: "/login", title: /Ruaha 360/ })
})
