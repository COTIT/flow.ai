import type { Page } from "@playwright/test"

import { type Api, allowLater, expect, test, unique, urls } from "../src/stack"
import { expectNoRawValues } from "../src/test"
import { ownProduct, payOnFakePage, storefront } from "./shop/shop"

type Option = {
  shipment_method_id: string
  name: string
  price_net: number
  currency: string
  decimals: number
  lead_time_hours: number | null
}
type Order = {
  id: string
  number: string
  total: number
  subtotal: number
  vat: number
  currency: string
  decimals: number
  shipping?: { name: string; net: number; vat: number } | null
}

/** No test (and no seed) gives Iceland a delivery speed: the "we don't ship there" country. */
const NOWHERE = "IS"

const money = (o: Pick<Order, "currency" | "decimals">, minor: number) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: o.currency,
  }).format(minor / 10 ** o.decimals)

/** Two speeds of the test's own (data rule 1) for the US; unique names, gone with the stack. */
async function ownSpeeds(owner: Api) {
  const tag = unique()
  const speeds = [
    { name: `Standard ${tag}`, price: "5.00", hours: 72 },
    { name: `Express ${tag}`, price: "15.00", hours: 24 },
  ]
  for (const s of speeds) {
    await owner.post(owner.ws("/shipment-methods"), {
      name: s.name,
      carrier: "e2e",
      shipping_costs: "0",
      min_weight: "0",
      max_weight: "1000",
      can_be_selected: true,
      countries: [
        {
          name: s.name,
          country: "US",
          price: s.price,
          lead_time_hours: s.hours,
        },
      ],
    })
  }
  return {
    standard: speeds[0]!.name,
    express: speeds[1]!.name,
  }
}

/** Product page → cart → checkout, address filled up to (not including) the country. */
async function toCheckout(page: Page, productId: string) {
  await page.goto(`${urls.shop}/products/${productId}`)
  await page.getByRole("button", { name: "Add to cart" }).click()
  await page.getByRole("link", { name: "View cart" }).click()
  await page.getByRole("link", { name: "Go to checkout" }).click()
  await page.getByLabel("Email").fill("buyer@e2e.test")
  await page.getByLabel("Full name").fill("Ada Buyer")
  await page.getByLabel("Address", { exact: true }).fill("1 Main St")
  await page.getByLabel("Postal code").fill("10001")
  await page.getByLabel("City").fill("New York")
}

const speeds = (page: Page) =>
  page.getByRole("group", { name: "Delivery speed" })

test("pick Express at checkout: the order carries it and the order page shows the API's shipping line", async ({
  page,
  request,
}) => {
  test.setTimeout(120_000)
  const { owner, id } = await ownProduct(request)
  const mine = await ownSpeeds(owner)
  const read = storefront(request)
  const offered = await read<Option[]>("/shipping-options?country=US")
  const express = offered.find((o) => o.name === mine.express)!
  expect(express, "Express offered for the US").toBeTruthy()

  await toCheckout(page, id)
  await expect(speeds(page)).toContainText(
    "Choose a country to see delivery options."
  )
  await page.getByLabel("Country").selectOption("US")
  const radio = speeds(page).getByRole("radio", {
    name: new RegExp(mine.express),
  })
  await expect(radio).toBeVisible()
  const row = speeds(page).locator("label").filter({ hasText: mine.express })
  await expect(row).toContainText("Arrives in 1 day")
  await expect(row).toContainText(`${money(express, express.price_net)} + tax`)
  await expect(
    speeds(page).locator("label").filter({ hasText: mine.standard })
  ).toContainText("Arrives in 3 days")
  await radio.check()
  await expect(page.getByText(`Delivery · ${mine.express}`)).toBeVisible()
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Place order" }).click()
  await page.waitForURL(/\/orders\/[0-9a-f-]{36}$/)
  const order = await read<Order>(`/orders/${page.url().split("/").pop()}`)
  expect(order.shipping?.name).toBe(mine.express)
  const totals = page.locator("dl")
  // Every figure is the API's: the shop shows, never sums.
  await expect(totals).toContainText(`Shipping · ${mine.express}`)
  await expect(totals).toContainText(money(order, order.shipping!.net))
  await expect(totals).toContainText(money(order, order.shipping!.vat))
  await expect(totals).toContainText(money(order, order.total))
  await expectNoRawValues(page)
})

test("a country with no delivery speed: told so, Place order off, and the US brings the choice back", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000)
  const { owner, id } = await ownProduct(request)
  const mine = await ownSpeeds(owner)
  await toCheckout(page, id)
  await page.getByLabel("Country").selectOption(NOWHERE)
  await expect(
    speeds(page).getByText("We don't ship to Iceland yet")
  ).toBeVisible()
  await expect(page.getByRole("button", { name: "Place order" })).toBeDisabled()
  await expectNoRawValues(page)

  await page.getByLabel("Country").selectOption("US")
  await expect(
    speeds(page).getByRole("radio", { name: new RegExp(mine.standard) })
  ).toBeVisible()
  await expect(page.getByRole("button", { name: "Place order" })).toBeEnabled()
})

const late = allowLater()
test.describe("errors", () => {
  test.use({ allow: late.allow })

  test("no speed picked: the form says so under the choice and places no order", async ({
    page,
    request,
  }) => {
    test.setTimeout(90_000)
    const { owner, id } = await ownProduct(request)
    const mine = await ownSpeeds(owner)
    await toCheckout(page, id)
    await page.getByLabel("Country").selectOption("US")
    await expect(
      speeds(page).getByRole("radio", { name: new RegExp(mine.express) })
    ).toBeVisible()
    await page.getByRole("button", { name: "Place order" }).click()
    await expect(
      page.getByText("Please choose a delivery speed.")
    ).toBeVisible()
    await expect(page).toHaveURL(/\/checkout$/)
  })

  test("delivery speeds fail to load: an error with Try again, which recovers", async ({
    page,
    request,
  }) => {
    test.setTimeout(90_000)
    const { owner, id } = await ownProduct(request)
    const mine = await ownSpeeds(owner)
    await toCheckout(page, id)
    // The shop's server asks the API; break that one browser → shop call once.
    late.add(`${urls.shop}/checkout`, 500)
    await page.route(
      `${urls.shop}/checkout`,
      (route) =>
        route.request().method() === "POST"
          ? route.fulfill({ status: 500, body: "" })
          : route.continue(),
      { times: 1 }
    )
    await page.getByLabel("Country").selectOption("US")
    await expect(
      page.getByText("We couldn't load delivery options.")
    ).toBeVisible()
    await page.getByRole("button", { name: "Try again" }).click()
    await expect(
      speeds(page).getByRole("radio", { name: new RegExp(mine.standard) })
    ).toBeVisible()
  })
})

type Quote = {
  shipment_id: string
  shipment_version: number
  post_review: { review_fingerprint: string }
}
type Tracking = {
  carrier: string
  tracking_code: string | null
  public_url: string | null
  status: string
  events: { message: string }[]
}

/**
 * What a label needs (docs/api/shipping.md): the fake carrier's key, an empty box, a ship-from
 * warehouse with an address, and a weight on the product. Same values every run.
 */
async function readyToShip(owner: Api, productId: string) {
  const [warehouse] = await owner.get<{ id: string; name: string }[]>(
    owner.ws("/warehouses")
  )
  await owner.post(owner.ws(`/warehouses/${warehouse!.id}`), {
    name: warehouse!.name,
    location: {
      address: "Main St",
      house_number: "1",
      zipcode: "80202",
      city: "Denver",
      country: "US",
    },
  })
  await owner.post(owner.ws("/settings"), {
    integrations: {
      shipping: {
        easypost: { api_key: "EZTK_test" },
        default_parcel: { weight: "0.1" },
        ship_from_warehouse_id: warehouse!.id,
      },
    },
  })
  await owner.post(owner.ws(`/products/${productId}`), { weight: "0.25" })
}

test("a bought label: the order page shows status, carrier link and scans", async ({
  page,
  request,
}) => {
  test.setTimeout(180_000)
  const { owner, id } = await ownProduct(request)
  const mine = await ownSpeeds(owner)
  await readyToShip(owner, id)
  const read = storefront(request)

  await toCheckout(page, id)
  await page.getByLabel("Country").selectOption("US")
  await speeds(page)
    .getByRole("radio", { name: new RegExp(mine.standard) })
    .check()
  await page.getByRole("button", { name: "Place order" }).click()
  await page.waitForURL(/\/orders\/[0-9a-f-]{36}$/)
  const orderId = page.url().split("/").pop()!
  await payOnFakePage(page, "Pay")
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Thank you! Your payment is in" })
  ).toBeVisible({ timeout: 30_000 })
  // No label yet: no tracking section.
  await expect(page.getByRole("heading", { name: "Tracking" })).toHaveCount(0)

  // The team buys the label in the office (the API path the Ship panel takes).
  const quote = await owner.post<Quote>(
    owner.ws(`/orders/${orderId}/shipping/quote`),
    {}
  )
  const bought = await request.post(
    `${urls.api}/v1${owner.ws(`/orders/${orderId}/shipments/${quote.shipment_id}/label`)}`,
    {
      headers: {
        Authorization: `Bearer ${owner.token}`,
        "Idempotency-Key": unique(),
      },
      data: {
        client_ref: crypto.randomUUID(),
        expected_version: quote.shipment_version,
        payload: {
          quote_rate_id: null,
          accounting_date: new Date().toISOString().slice(0, 10),
          review_fingerprint: quote.post_review.review_fingerprint,
        },
      },
    }
  )
  expect(bought.status(), await bought.text()).toBeLessThan(300)

  const { tracking } = await read<{ tracking: Tracking | null }>(
    `/orders/${orderId}`
  )
  expect(tracking, "tracking once a label exists").toBeTruthy()
  await page.reload()
  const section = page.getByRole("region", { name: "Tracking" })
  await expect(section).toBeVisible()
  await expect(section).toContainText(tracking!.carrier)
  if (tracking!.tracking_code)
    await expect(section).toContainText(tracking!.tracking_code)
  if (tracking!.public_url)
    await expect(
      section.getByRole("link", { name: "Track your parcel" })
    ).toHaveAttribute("href", tracking!.public_url)
  // Scans, newest first, as the API lists them.
  await expect(
    section
      .getByRole("list", { name: "Tracking updates" })
      .getByRole("listitem")
  ).toHaveCount(tracking!.events.length)
  await expectNoRawValues(page)
})
