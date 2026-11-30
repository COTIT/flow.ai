import { expectBrand } from "../../src/brand"
import { seedTill, test } from "./fake-till"

test("Till sale screen carries the Sayla name in light and dark", async ({ page, api }, info) => {
  void api
  await seedTill(page)
  await expectBrand(page, info, { app: "till", path: "/sale", title: /Sayla Till/ })
})
