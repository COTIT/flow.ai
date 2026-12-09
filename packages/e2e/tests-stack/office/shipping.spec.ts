import { expectNoRawValues } from "../../src/test"
import {
  type Api,
  apiAs,
  cred,
  expect,
  loginOffice,
  stackAllow,
  test,
  unique,
  urls,
  workspaces,
} from "../../src/stack"

// Run alone: E2E_STACK_OFFSET=410 pnpm --filter @verzo/e2e stack:test office/shipping --workers=1

/** An open (confirmed) order of the test's own: one product in stock, one business customer. */
async function openOrder(owner: Api) {
  const tag = unique()
  const { product_id: product } = await owner.post<{ product_id: string }>(
    owner.ws("/products"),
    { name: `e2e ship jar ${tag}`, price: "5.00", has_stock: true }
  )
  const { relation_id } = await owner.post<{ relation_id: string }>(
    owner.ws("/relations"),
    { type: "business", company_name: `e2e ship customer ${tag}` }
  )
  const { order_id: id, number } = await owner.post<{
    order_id: string
    number: string
  }>(owner.ws("/orders"), {
    relation_id,
    lines: [{ product_id: product, quantity: "1" }],
  })
  const order = await owner.get<{ warehouse_id: string }>(
    owner.ws(`/orders/${id}`)
  )
  await owner.post(owner.ws(`/products/${product}/set-stock-levels`), {
    warehouses: [
      { warehouse_id: order.warehouse_id, stock_lvl: "5.00", reason: "e2e" },
    ],
  })
  await owner.post(owner.ws(`/orders/${id}/confirm`))
  return { id, number }
}

test("shipping settings: a delivery speed gets a country price, shows it, and is removed", async ({
  page,
}) => {
  await loginOffice(page, cred("office (AFM)", "owner"))
  await page.goto(`${urls.office}/settings/shipping`)
  await expect(page.getByRole("heading", { name: "Shipping" })).toBeVisible()
  await expect(page.getByLabel("EasyPost API key")).toBeVisible()
  await expect(page.getByLabel("Ship from")).toBeVisible()

  const speeds = page.getByRole("region", { name: "Delivery speeds" })
  const before = await speeds.getByTestId("shipping-speed").count()
  await speeds.getByRole("button", { name: "Add speed" }).click()
  await expect(
    page.getByRole("status").filter({ hasText: "Delivery speed saved." })
  ).toBeVisible()
  await expect(speeds.getByTestId("shipping-speed")).toHaveCount(before + 1)

  // Desktop and mobile run side by side on one seed: a lead time of the test's own finds its row.
  const hours = String(100 + Math.floor(Math.random() * 900))
  const row = speeds.getByTestId("shipping-speed").last()
  await row.getByLabel("Country (2 letters)").fill("us")
  await row.getByLabel("Price").fill("6.50")
  await row.getByLabel("Delivery time (hours)").fill(hours)
  await row.getByRole("button", { name: "Add country" }).click()
  const mine = speeds
    .getByTestId("shipping-speed")
    .filter({ hasText: `${hours} h` })
  await expect(mine).toContainText("US")
  await expectNoRawValues(page)

  await mine.getByRole("button", { name: "Remove" }).click()
  await expect(
    page.getByRole("status").filter({ hasText: "Delivery speed removed." })
  ).toBeVisible()
  await expect(mine).toHaveCount(0)
})

test.describe(() => {
  // Made before the test so the allowed 503 can name the order (allow is read as the test starts).
  let o: Awaited<ReturnType<typeof openOrder>>
  test.beforeAll(async ({ request }) => {
    o = await openOrder(await apiAs(request, cred("office (AFM)", "owner")))
  })
  test.use({
    // eslint-disable-next-line no-empty-pattern -- Playwright reads fixture deps from the pattern
    allow: async ({}, use) =>
      use({
        ...stackAllow,
        responses: [
          ...stackAllow.responses,
          {
            url: `${urls.office}/v1/workspace/${workspaces.AFM}/orders/${o.id}/shipping/quote`,
            status: 503,
          },
        ],
      }),
  })

  test("ship panel: carrier shipping unavailable shows the API's words and buys nothing", async ({
    page,
    request,
  }) => {
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    await loginOffice(page, cred("office (AFM)", "owner"))
    await page.goto(`${urls.office}/orders/${o.id}`)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    // A readable sentence from the API, never a status code.
    await expect(card.getByRole("alert")).toContainText(/\w+ \w+/)
    await expect(card.getByRole("alert")).not.toContainText("503")
    await expect(card.getByRole("button", { name: "Buy label" })).toHaveCount(0)
    await expectNoRawValues(page, { allow: [o.number] })
    const shipments = await owner.get<{ label: unknown }[]>(
      owner.ws(`/orders/${o.id}/shipments`)
    )
    expect(shipments.filter((s) => s.label)).toHaveLength(0)
  })
})

// The label flow (A2) and tracking refresh (A4) answer 503 until they merge; the parent turns these on then.
test.describe(() => {
  test.fixme(true, "needs Wave 1 A2 label flow and A4 tracking refresh")

  test("ship panel: rates, recommended pick, buy label, print, refresh, void", async ({
    page,
    request,
  }) => {
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    const o = await openOrder(owner)
    await loginOffice(page, cred("office (AFM)", "owner"))
    await page.goto(`${urls.office}/orders/${o.id}`)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    await expect(card.getByText("Recommended")).toBeVisible()
    await expect(card.getByTestId("ship-margin")).toBeVisible()
    await card.getByRole("button", { name: "Buy label" }).click()
    await expect(
      page.getByRole("status").filter({ hasText: "Label bought." })
    ).toBeVisible()
    await expect(card.getByRole("button", { name: "Print PDF" })).toBeVisible()
    await expect(card.getByTestId("ship-updated")).toBeVisible()
    await card.getByRole("button", { name: "Refresh now" }).click()
    await expect(card.getByRole("button", { name: "Refresh now" })).toBeEnabled()
    await expectNoRawValues(page, { allow: [o.number] })
    await card.getByRole("button", { name: "Void label" }).click()
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Void label" })
      .click()
    await expect(
      page.getByRole("status").filter({ hasText: "Label voided." })
    ).toBeVisible()
  })

  test("ship panel: a key the carrier refuses gives a readable message and buys nothing", async ({
    page,
    request,
  }) => {
    // The fake refuses `fake_bad_key` (docs/api/shipping.md): Get rates answers a readable 422.
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    const o = await openOrder(owner)
    await loginOffice(page, cred("office (AFM)", "owner"))
    await page.goto(`${urls.office}/settings/shipping`)
    await page.getByLabel("EasyPost API key").fill("fake_bad_key")
    await page.getByRole("button", { name: "Save" }).click()
    await expect(
      page.getByRole("status").filter({ hasText: "Shipping settings saved." })
    ).toBeVisible()
    await page.goto(`${urls.office}/orders/${o.id}`)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    await expect(card.getByRole("alert")).toBeVisible()
    await expect(card.getByRole("alert")).not.toContainText("422")
    await expect(card.getByRole("button", { name: "Buy label" })).toHaveCount(0)
    await expectNoRawValues(page, { allow: [o.number] })
  })

  test("ship panel: a product without weight gets a readable message", async ({
    page,
    request,
  }) => {
    // openOrder's product has no weight: the quote is refused with the API's sentence.
    const o = await openOrder(
      await apiAs(request, cred("office (AFM)", "owner"))
    )
    await loginOffice(page, cred("office (AFM)", "owner"))
    await page.goto(`${urls.office}/orders/${o.id}`)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    await expect(card.getByRole("alert")).toContainText(/weight/i)
    await expect(card.getByRole("button", { name: "Buy label" })).toHaveCount(0)
  })
})
