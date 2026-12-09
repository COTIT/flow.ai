import type { Page } from "@playwright/test"

import { type Api, allowLater, expect, test, unique, urls } from "../src/stack"
import { expectNoRawValues } from "../src/test"
import { ownProduct, storefront } from "./shop/shop"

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

// The parent removes this once A3 lands on plan/easypost.
test.fixme(
  true,
  "storefront_shipping_options answers 503 and orders carry no shipping until A3 merges"
)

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
  const row = speeds(page).locator("label").filter({ has: radio })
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

// Needs A2 (shipments_buy_label) and A4 (tracking) merged on plan/easypost.
test.fixme("a bought label: the order page shows status, carrier link and scans", async () => {})
