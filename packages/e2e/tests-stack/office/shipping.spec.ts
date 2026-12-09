import { expectNoRawValues } from "../../src/test"
import {
  type Api,
  allowLater,
  apiAs,
  cred,
  expect,
  loginOffice,
  test,
  unique,
  urls,
} from "../../src/stack"

// REAL API with SHIPPING_PROVIDER=fake (docs/api/shipping.md): quote, buy, refresh, void.
// Run alone: E2E_STACK_OFFSET=410 pnpm --filter @verzo/e2e stack:test office/shipping --workers=1

const GOOD_KEY = "fake_test_key"

/** An open order of 2 jars for a US customer; `weighed: false` leaves the product without a weight. */
async function openOrder(owner: Api, weighed = true) {
  const tag = unique()
  const { product_id: product } = await owner.post<{ product_id: string }>(
    owner.ws("/products"),
    {
      name: `e2e ship jar ${tag}`,
      price: "5.00",
      has_stock: true,
      ...(weighed
        ? { weight: "0.45", hs_code: "0409.00", country_of_origin: "TZ" }
        : {}),
    }
  )
  const { relation_id } = await owner.post<{ relation_id: string }>(
    owner.ws("/relations"),
    {
      type: "business",
      company_name: `e2e ship customer ${tag}`,
      contact: {
        first_name: "Ada",
        last_name: `Miller ${tag}`,
        email: `ship-${tag}@example.test`,
      },
      addresses: [
        {
          address: "Market St",
          house_number: "1",
          zipcode: "80202",
          city: "Denver",
          state: "CO",
          country: "US",
          type: "billing",
          main_address: true,
        },
      ],
    }
  )
  const { order_id: id, number } = await owner.post<{
    order_id: string
    number: string
  }>(owner.ws("/orders"), {
    relation_id,
    lines: [{ product_id: product, quantity: "2" }],
  })
  const order = await owner.get<{ warehouse_id: string }>(
    owner.ws(`/orders/${id}`)
  )
  await owner.post(owner.ws(`/products/${product}/set-stock-levels`), {
    warehouses: [
      { warehouse_id: order.warehouse_id, stock_lvl: "10.00", reason: "e2e" },
    ],
  })
  await owner.post(owner.ws(`/orders/${id}/confirm`))
  return { id, number }
}

/** A warehouse of the test's own with a full Denver address, to ship from. */
async function shipFrom(owner: Api) {
  const name = `e2e ship-from ${unique()}`
  const { warehouse_id: id } = await owner.post<{ warehouse_id: string }>(
    owner.ws("/warehouses"),
    {
      name,
      location: {
        address: "Larimer St",
        house_number: "1600",
        city: "Denver",
        state: "CO",
        zipcode: "80202",
        country: "US",
      },
    }
  )
  return { id, name }
}

/** Sets the EasyPost key (and the ship-from warehouse), keeping every other integration setting. */
async function setShipping(owner: Api, key: string, from?: string) {
  const integrations = await owner.get<Record<string, unknown>>(
    owner.ws("/settings?type=integrations")
  )
  const shipping = (integrations.shipping ?? {}) as Record<string, unknown>
  await owner.post(owner.ws("/settings"), {
    integrations: {
      ...integrations,
      shipping: {
        ...shipping,
        ...(from ? { ship_from_warehouse_id: from } : {}),
        easypost: {
          ...(shipping.easypost as Record<string, unknown> | undefined),
          api_key: key,
        },
      },
    },
  })
}

const quoteUrl = (owner: Api, order: string) =>
  `${urls.office}/v1${owner.ws(`/orders/${order}/shipping/quote`)}`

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

  // Desktop and mobile run on one seed: a lead time of the test's own finds its row.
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
  // Every quote stops on "no complete shipping address" until Office orders fall back to the
  // relation's address (fix child ep-fix-office-address); the coordinator turns these on then.
  test.fixme(true, "waits on Office address fallback")
  const late = allowLater()
  test.use({ allow: late.allow })

  test("ship panel: rates, recommended pick, buy label, print, refresh, void", async ({
    page,
    request,
  }) => {
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    const o = await openOrder(owner)
    const from = await shipFrom(owner)
    await loginOffice(page, cred("office (AFM)", "owner"))

    // The key goes in through the settings page, like a merchant connecting EasyPost.
    await page.goto(`${urls.office}/settings/shipping`)
    await page.getByLabel("EasyPost API key").fill(GOOD_KEY)
    await page.getByLabel("Ship from").selectOption({ label: from.name })
    await page.getByLabel("Weight (kg)").fill("0.3")
    await page.getByRole("button", { name: "Save", exact: true }).click()
    await expect(
      page.getByRole("status").filter({ hasText: "Shipping settings saved." })
    ).toBeVisible()

    await page.goto(`${urls.office}/orders/${o.id}`)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    await expect(card.getByText("Recommended")).toBeVisible()
    await expect(card.getByRole("radio", { checked: true })).toHaveCount(1)
    await expect(card.getByTestId("ship-margin")).toBeVisible()
    await expectNoRawValues(page, { allow: [o.number] })

    await card.getByRole("button", { name: "Buy label" }).click()
    await expect(
      page.getByRole("status").filter({ hasText: "Label bought." })
    ).toBeVisible()
    await expect(card.getByTestId("ship-label")).toBeVisible()
    await expect(card.getByTestId("ship-updated")).toBeVisible()

    // Print opens the signed label file in a new tab.
    const popup = page.waitForEvent("popup")
    await card.getByRole("button", { name: "Print PDF" }).click()
    await expect.poll(async () => (await popup).url()).toMatch(/^https?:\/\//)
    await (await popup).close()

    // Refresh straight after the buy may be "too soon" (429): either way it ends readable.
    const [shipment] = (
      await owner.get<{ id: string; label: unknown }[]>(
        owner.ws(`/orders/${o.id}/shipments`)
      )
    ).filter((s) => s.label)
    late.add(
      `${urls.office}/v1${owner.ws(`/orders/${o.id}/shipments/${shipment!.id}/tracking/refresh`)}`,
      429
    )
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
    // The fake refuses `fake_bad_key`: Get rates answers a readable 422.
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    const o = await openOrder(owner)
    await setShipping(owner, "fake_bad_key", (await shipFrom(owner)).id)
    try {
      await loginOffice(page, cred("office (AFM)", "owner"))
      await page.goto(`${urls.office}/orders/${o.id}`)
      late.add(quoteUrl(owner, o.id), 422)
      const card = page.getByRole("region", { name: "Shipping" })
      await card.getByRole("button", { name: "Get rates" }).click()
      await expect(card.getByRole("alert")).toBeVisible()
      await expect(card.getByRole("alert")).not.toContainText("422")
      await expect(card.getByRole("button", { name: "Buy label" })).toHaveCount(
        0
      )
      await expectNoRawValues(page, { allow: [o.number] })
    } finally {
      // Other stack specs ship from this workspace too.
      await setShipping(owner, GOOD_KEY)
    }
  })

  test("ship panel: a product without weight gets a readable message", async ({
    page,
    request,
  }) => {
    const owner = await apiAs(request, cred("office (AFM)", "owner"))
    await setShipping(owner, GOOD_KEY, (await shipFrom(owner)).id)
    const o = await openOrder(owner, false)
    await loginOffice(page, cred("office (AFM)", "owner"))
    await page.goto(`${urls.office}/orders/${o.id}`)
    late.add(quoteUrl(owner, o.id), 422)
    const card = page.getByRole("region", { name: "Shipping" })
    await card.getByRole("button", { name: "Get rates" }).click()
    await expect(card.getByRole("alert")).toBeVisible()
    await expect(card).toContainText(/weight/i)
    await expect(card.getByRole("button", { name: "Buy label" })).toHaveCount(0)
    const shipments = await owner.get<{ label: unknown }[]>(
      owner.ws(`/orders/${o.id}/shipments`)
    )
    expect(shipments.filter((s) => s.label)).toHaveLength(0)
  })
})
