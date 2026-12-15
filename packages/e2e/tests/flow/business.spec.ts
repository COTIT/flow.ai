import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { seedSession } from "../../src/session"
import { AMINA, flowApi, mockApi } from "./api"

test("Business directory respects membership and opens tax profiles inside Flow", async ({
  page,
}) => {
  await seedSession(page)
  await mockApi(
    page,
    flowApi({
      "GET /me": {
        body: {
          data: {
            user: {
              ...AMINA,
              permissions: [
                {
                  workspace: "w1",
                  permissions: ["taxprofile.read", "payment.read"],
                },
              ],
            },
          },
        },
      },
      "GET /workspace/w1/tax-profiles": {
        body: { data: [], meta: { page: 1, last_page: 1, total: 0 } },
      },
    })
  )
  await page.goto("/business")
  const directory = page.getByRole("navigation", {
    name: "Business",
    exact: true,
  })
  await expect(directory.getByRole("link", { name: "Purchases" })).toHaveCount(
    0
  )
  const office = page.getByRole("navigation", { name: "Open in Office" })
  await expect(office.getByRole("link")).toHaveCount(1)
  await expect(office.getByRole("link")).toHaveAttribute(
    "href",
    "https://office.genesy.test/payments"
  )
  await directory.getByRole("link", { name: "Taxes" }).click()
  await expect(page).toHaveURL(/\/settings\/taxes$/)
  await expect(page.locator("main h1")).toBeVisible()
  await expectNoHorizontalScroll(page)
})
