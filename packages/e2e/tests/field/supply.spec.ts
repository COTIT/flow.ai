import type { Page } from "@playwright/test"

import { mockApi } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role, villages } from "./api"
import {
  batchInvalid,
  batchMade,
  batchOptions,
  batches,
  crops,
  currencies,
  dispatched,
  dispatchOptions,
  granted,
  honeyJar,
  links,
  lotStock,
  notLive,
  officeOnly,
  nothingToBuy,
  noShop,
  ownVerification,
  rawCoffee,
  rawProductMade,
  shop,
  transfers,
  unavailable,
} from "./supply.api"

const KEY = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/

type Reply = { status: number; body: unknown }

/**
 * Signed in as ops. The n-th transfer is answered with the n-th reply (the last one repeats).
 * Returns how many transfers reached the API and the Idempotency-Key each carried.
 */
async function open(page: Page, path: string, dispatchReplies: Reply[] = [{ status: 201, body: dispatched }], locale: "en" | "sw" = "en") {
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  await mockApi(page, {
    "GET /farm/me": me({ name: "Juma Ops", locale, memberships: [{ ...role("ops", null), can_manage_supply_links: true }] }),
    "GET /workspace/w1/farm/villages": villages,
    "GET /workspace/w1/supply-links": links,
    "POST /workspace/w1/supply-links": granted,
    "GET /workspace/w1/supply-links/partner": shop,
    "GET /workspace/w1/supply-transfers": transfers,
    "GET /workspace/w1/farm/supply-batches": batches,
    "GET /workspace/w1/farm/dispatch/options": dispatchOptions,
    "GET /workspace/w1/warehouses": officeOnly,
    "GET /workspace/w1/lots/lot1/stock": lotStock,
    "GET /workspace/w1/farm/crops": crops,
    "GET /workspace/w1/currencies": currencies,
  })
  // Registered after mockApi, so it answers first: counts sends, and answers slowly so a second tap lands in flight.
  const sends = { count: 0, keys: [] as (string | undefined)[] }
  await page.route("**/v1/workspace/w1/lots/lot1/transfers", async (route) => {
    sends.count++
    sends.keys.push(await route.request().headerValue("idempotency-key") ?? undefined)
    const dispatchReply = dispatchReplies[Math.min(sends.count, dispatchReplies.length) - 1]!
    await new Promise((resolve) => setTimeout(resolve, 400))
    await route.fulfill({
      status: dispatchReply.status,
      contentType: "application/json",
      body: JSON.stringify(dispatchReply.body),
    })
  })
  await page.goto(path)
  return sends
}

async function fill(page: Page) {
  await page.getByTestId("dispatch-tab-send").click()
  await page.getByTestId("dispatch-link").selectOption({ label: "AFM shop" })
  await page.getByTestId("dispatch-lot").selectOption({ label: "ILU-H-2026-01" })
  await page.getByTestId("dispatch-warehouse").selectOption({ label: "Iringa store" })
  await page.getByTestId("dispatch-quantity").fill("12.50")
}

test("ops see the links they granted and grant one to the shop", async ({ page }) => {
  await open(page, "/ops/supply-links")

  const rows = page.getByTestId("supply-link-row")
  await expect(rows).toHaveCount(2)
  await expect(rows.first()).toContainText("AFM shop")
  await expect(rows.first()).toContainText("Live")
  await expect(rows.first()).toContainText("Village, Number of farmers")
  await expect(rows.nth(1)).toContainText("Revoked")
  await expect(rows.nth(1).getByTestId("supply-link-revoke")).toHaveCount(0)

  // QA #11: nothing is granted until the id names a shop, and the button says which.
  await expect(page.getByTestId("supply-grant-submit")).toBeDisabled()
  await expect(page.getByTestId("supply-grant-reason")).toContainText("Enter the shop's workspace id")
  await page.getByTestId("supply-grant-to").fill("w-shop")
  await expect(page.getByTestId("supply-grant-submit")).toHaveText("Grant link to AFM shop")
  await page.getByTestId("supply-grant-field-village").check()
  const sent = page.waitForRequest(
    (r) => r.method() === "POST" && r.url().endsWith("/v1/workspace/w1/supply-links")
  )
  await page.getByTestId("supply-grant-submit").click()
  const request = await sent
  expect(request.postDataJSON()).toEqual({ to_workspace_id: "w-shop", fields: ["village"] })
  // Makes a retry after a lost reply safe: the API replays the first answer.
  expect(await request.headerValue("idempotency-key")).toMatch(KEY)
  await expect(page.getByTestId("supply-grant-to")).toHaveValue("")
  await expectNoHorizontalScroll(page)
})

test.describe("a mistyped shop id", () => {
  test.use({ allow: { responses: [{ url: "/v1/workspace/w1/supply-links/partner?to_workspace_id=w-shp", status: 422 }] } })

  test("shows a localized correction and keeps grant disabled (QA #11)", async ({ page }) => {
    await open(page, "/ops/supply-links")
    await page.route("**/v1/workspace/w1/supply-links/partner?to_workspace_id=w-shp", (route) =>
      route.fulfill({ status: noShop.status, contentType: "application/json", body: JSON.stringify(noShop.body) }),
    )
    await page.getByTestId("supply-grant-to").fill("w-shp")
    await expect(page.getByTestId("supply-grant-to-error")).toContainText("Check the workspace ID with the shop")
    await expect(page.getByTestId("supply-grant-submit")).toBeDisabled()
    await expect(page.getByTestId("supply-grant-reason")).toHaveText("Check the workspace id above.")
    await expectNoHorizontalScroll(page)
  })
})

test("boxes on supply links and dispatch have inner padding (QA #14)", async ({ page }) => {
  const padded = async (testId: string) =>
    expect(await page.getByTestId(testId).locator("xpath=..").evaluate((el) => getComputedStyle(el).paddingLeft)).not.toBe("0px")
  await open(page, "/ops/supply-links")
  await padded("supply-grant")
  await page.goto("/ops/dispatch")
  await padded("batch-form")
  await page.getByTestId("dispatch-tab-send").click()
  await padded("dispatch-form")
})

test("dispatch runs in two steps, and each empty list says why (QA #10)", async ({ page }) => {
  await open(page, "/ops/dispatch")
  await page.route("**/v1/workspace/w1/farm/dispatch/options", (route) =>
    route.fulfill({ contentType: "application/json", body: JSON.stringify({ data: { links: [], lots: [], warehouses: [], receiving_warehouses: [], default_warehouse_id: null, can_create_warehouse: false, can_update_warehouse: false, can_set_default_warehouse: false } }) }),
  )
  await page.reload()
  await expect(page.getByTestId("dispatch-tab-buy")).toHaveAttribute("aria-selected", "true")
  await expect(page.getByRole("heading", { name: "Buy harvest" })).toBeVisible()
  await expect(page.getByTestId("batch-submit-reason")).toContainText("Choose a receiving warehouse")
  await expectNoHorizontalScroll(page)

  await page.getByTestId("dispatch-tab-send").click()
  await expect(page.getByRole("heading", { name: "Send lot stock to a shop" })).toBeVisible()
  await expect(page.getByTestId("dispatch-no-link")).toContainText("No shop has accepted a supply link yet.")
  await expect(page.getByTestId("dispatch-no-lots")).toContainText("Buy harvest in step 1 first.")
  await expect(page.getByTestId("dispatch-no-warehouses")).toContainText("No warehouse is set up.")
  await expect(page.getByTestId("dispatch-send")).toBeDisabled()
  await expect(page.getByTestId("dispatch-send-reason")).toHaveText("Choose a link, lot and warehouse, and enter a quantity.")
  await expectNoHorizontalScroll(page)

  await page.getByTestId("dispatch-open-links").click()
  await expect(page).toHaveURL(/\/ops\/supply-links$/)
})

test("a permitted user sets up the first warehouse before buying, without adding stock", async ({ page }) => {
  await open(page, "/ops/dispatch")
  let added = false
  await page.route("**/v1/workspace/w1/farm/dispatch/options", (route) =>
    route.fulfill({ json: { data: {
      links: [], lots: [], warehouses: [], can_create_warehouse: true, can_update_warehouse: false, can_set_default_warehouse: false,
      receiving_warehouses: added ? [{ id: "wh1", name: "Iringa" }] : [],
      default_warehouse_id: added ? "wh1" : null,
    } } }),
  )
  await page.route("**/v1/workspace/w1/warehouses", async (route) => {
    expect(route.request().method()).toBe("POST")
    expect(route.request().postDataJSON()).toEqual({ name: "Iringa" })
    added = true
    await route.fulfill({ status: 201, json: { data: { warehouse_id: "wh1" } } })
  })
  await page.reload()
  await expect(page.getByTestId("batch-submit")).toBeDisabled()
  await page.getByLabel("Warehouse name").fill("Iringa")
  await expectNoHorizontalScroll(page)
  await page.getByLabel("Warehouse name").press("Enter")
  await expect(page.getByLabel("Receiving warehouse")).toHaveValue("wh1")
  await page.getByTestId("dispatch-tab-send").click()
  await expect(page.getByTestId("dispatch-no-free-stock")).toContainText("No stock is available to send.")
  await expect(page.getByTestId("warehouse-create")).toHaveCount(0)
  await expectNoHorizontalScroll(page)
})

test("a dispatch goes through the dialog: cancel sends nothing, confirm sends one", async ({ page }) => {
  const sends = await open(page, "/ops/dispatch")

  await page.getByTestId("dispatch-tab-send").click()
  const row = page.getByTestId("supply-transfer-row")
  await expect(row).toContainText("ILU-H-2026-01 → AFM shop")
  await expect(row).toContainText("Received 39.5 kg")

  await fill(page)
  // The picked lot's stock, for reading: the API still refuses an over-send.
  await expect(page.getByTestId("dispatch-stock-row")).toHaveText("Iringa store: 35 kg available · 40 kg on hand, 5 kg held for orders")
  await page.getByTestId("dispatch-send").click()
  await expect(page.getByTestId("confirm-dialog")).toContainText("12.50 of lot ILU-H-2026-01 to AFM shop")
  await page.getByTestId("confirm-dialog-cancel").click()
  await expect(page.getByTestId("confirm-dialog")).toHaveCount(0)
  expect(sends.count).toBe(0)

  await page.getByTestId("dispatch-send").click()
  const sent = page.waitForRequest("**/v1/workspace/w1/lots/lot1/transfers")
  await page.getByTestId("confirm-dialog-confirm").dblclick()
  expect((await sent).postDataJSON()).toEqual({ link_id: "l1", warehouse_id: "wh1", quantity: "12.50" })
  await expect(page.getByTestId("dispatch-sent")).toBeVisible()
  expect(sends.count).toBe(1)
  expect(sends.keys[0]).toMatch(KEY)
  await expectNoHorizontalScroll(page)
})

test.describe("a dispatch whose reply was lost", () => {
  test.use({ allow: { responses: [{ url: "/v1/workspace/w1/lots/lot1/transfers", status: 503 }] } })

  test("is resent under the same Idempotency-Key, so the API replays one transfer", async ({ page }) => {
    const sends = await open(page, "/ops/dispatch", [
      { status: 503, body: unavailable },
      { status: 201, body: dispatched },
    ])
    await fill(page)
    await page.getByTestId("dispatch-send").click()
    await page.getByTestId("confirm-dialog-confirm").click()
    await expect(page.getByTestId("dispatch-error")).toBeVisible()

    await page.getByTestId("dispatch-send").click()
    await page.getByTestId("confirm-dialog-confirm").click()
    await expect(page.getByTestId("dispatch-sent")).toBeVisible()
    expect(sends.count).toBe(2)
    expect(sends.keys[0]).toMatch(KEY)
    expect(sends.keys[1]).toBe(sends.keys[0])
    await expectNoHorizontalScroll(page)
  })
})

test.describe("a refused dispatch", () => {
  test.use({ allow: { responses: [{ url: "/v1/workspace/w1/lots/lot1/transfers", status: 403 }] } })

  test("shows the API's message as written", async ({ page }) => {
    const sends = await open(page, "/ops/dispatch", [{ status: 403, body: notLive }])
    await fill(page)
    await page.getByTestId("dispatch-send").click()
    await page.getByTestId("confirm-dialog-confirm").click()

    await expect(page.getByTestId("dispatch-error")).toContainText("The supply link is not live.")
    await expect(page.getByTestId("confirm-dialog")).toHaveCount(0)
    expect(sends.count).toBe(1)
    await expectNoHorizontalScroll(page)
  })
})

test.describe("buying harvest when the crop has no raw product yet", () => {
  test("ops create one in the dialog, it is selected, and the batch is bought", async ({ page }) => {
    await open(page, "/ops/dispatch")
    // The options read answers without a coffee product until one is made.
    let made = false
    await page.route("**/v1/workspace/w1/farm/supply-batches/options**", (route) =>
      route.fulfill({
        contentType: "application/json",
        body: JSON.stringify(batchOptions({ products: made ? [rawCoffee, honeyJar] : [honeyJar], canCreate: true }).body),
      }),
    )
    await page.route("**/v1/workspace/w1/farm/supply-batches/raw-product", async (route) => {
      made = true
      await route.fulfill({ status: 201, contentType: "application/json", body: JSON.stringify(rawProductMade.body) })
    })
    await page.route("**/v1/workspace/w1/farm/supply-batches", (route) =>
      route.request().method() === "POST"
        ? route.fulfill({ status: 201, contentType: "application/json", body: JSON.stringify(batchMade.body) })
        : route.fallback(),
    )

    await page.getByTestId("batch-village").selectOption({ label: "Ilundo" })
    await page.getByTestId("batch-crop").selectOption({ label: "Coffee" })
    await expect(page.getByTestId("batch-no-raw-product")).toContainText("No raw product for Coffee yet")
    await expectNoHorizontalScroll(page)

    await page.getByTestId("batch-create-raw").click()
    await expect(page.getByTestId("raw-product-name")).toHaveValue("Raw Coffee")
    const rawSent = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/farm/supply-batches/raw-product"))
    await page.getByTestId("confirm-dialog-confirm").click()
    expect((await rawSent).postDataJSON()).toEqual({ name: "Raw Coffee" })
    await expect(page.getByTestId("confirm-dialog")).toHaveCount(0)
    await expect(page.getByTestId("batch-product")).toHaveValue("p9")
    await expect(page.getByTestId("batch-no-raw-product")).toHaveCount(0)

    await expect(page.getByTestId("batch-kg-h1")).toHaveValue("200.00")
    await page.getByTestId("batch-code").fill("ILU-C-01")
    await page.getByTestId("batch-price").fill("8000")
    await page.getByTestId("batch-submit").click()
    const batchSent = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/farm/supply-batches"))
    await page.getByTestId("confirm-dialog-confirm").click()
    const body = (await batchSent).postDataJSON()
    expect(body).toMatchObject({
      village_id: "v1",
      crop_id: "crop1",
      code: "ILU-C-01",
      raw_product_id: "p9",
      warehouse_id: "wh1",
      price_per_kg: 800000,
      currency_id: "tzs",
      lines: [{ harvest_report_id: "h1", kg: "200.00" }],
    })
    expect(body.client_ref).toMatch(KEY)
    await expect(page.getByTestId("batch-made")).toContainText("ILU-C-01")
    await expectNoHorizontalScroll(page)
  })

  test("without the right, the notice says who can add one and offers no button", async ({ page }) => {
    await open(page, "/ops/dispatch")
    await page.route("**/v1/workspace/w1/farm/supply-batches/options**", (route) =>
      route.fulfill({ contentType: "application/json", body: JSON.stringify(batchOptions({ products: [], canCreate: false }).body) }),
    )
    await page.getByTestId("batch-village").selectOption({ label: "Ilundo" })
    await page.getByTestId("batch-crop").selectOption({ label: "Coffee" })
    await expect(page.getByTestId("batch-no-raw-product")).toContainText("Office → Products")
    await expect(page.getByTestId("batch-create-raw")).toHaveCount(0)
    await expectNoHorizontalScroll(page)
  })
})

/** Ops on /ops/dispatch with one harvest to buy (or `options`); the n-th batch POST gets the n-th answer. Returns the bodies sent. */
async function buying(
  page: Page,
  answers: Reply[],
  options = batchOptions({ products: [honeyJar, rawCoffee], canCreate: true }),
  locale: "en" | "sw" = "en",
) {
  await open(page, "/ops/dispatch", undefined, locale)
  await page.route("**/v1/workspace/w1/farm/supply-batches/options**", (route) =>
    route.fulfill({ status: options.status ?? 200, contentType: "application/json", body: JSON.stringify(options.body) }),
  )
  const sent: Record<string, unknown>[] = []
  await page.route("**/v1/workspace/w1/farm/supply-batches", async (route) => {
    if (route.request().method() !== "POST") return route.fallback()
    sent.push(route.request().postDataJSON())
    const answer = answers[Math.min(sent.length, answers.length) - 1]!
    await route.fulfill({ status: answer.status, contentType: "application/json", body: JSON.stringify(answer.body) })
  })
  await page.getByTestId("batch-village").selectOption({ label: "Ilundo" })
  await page.getByTestId("batch-crop").selectOption({ label: locale === "sw" ? "Kahawa" : "Coffee" })
  return sent
}

async function buy(page: Page) {
  await page.getByTestId("batch-product").selectOption({ label: "Coffee cherries (raw) · kg" })
  await page.getByTestId("batch-code").fill("ILU-C-01")
  await page.getByTestId("batch-price").fill("8000")
  await page.getByTestId("batch-submit").click()
  await page.getByTestId("confirm-dialog-confirm").click()
}

test("ops buy verified harvest with an existing raw product: the farmer's kg left, partly bought", async ({ page }) => {
  const sent = await buying(page, [batchMade as Reply])
  await expect(page.getByTestId("batch-no-raw-product")).toHaveCount(0)
  await expect(page.getByTestId("batch-line-h1")).toContainText("Neema Mwakalinga · Shamba A · 200 kg left")
  await page.getByLabel("Receiving warehouse").selectOption({ label: "Mgama shed" })
  await page.getByTestId("batch-kg-h1").fill("150.50")
  await buy(page)
  await expect(page.getByTestId("batch-made")).toContainText("Bought into lot ILU-C-01.")
  expect(sent).toHaveLength(1)
  expect(sent[0]).toMatchObject({ raw_product_id: "p9", warehouse_id: "wh2", price_per_kg: 800000, lines: [{ harvest_report_id: "h1", kg: "150.50" }] })
  await expectNoHorizontalScroll(page)
})

test("with nothing left to buy, the card says why and cannot be sent", async ({ page }) => {
  const sent = await buying(page, [batchMade as Reply], nothingToBuy)
  await expect(page.getByTestId("batch-no-harvests")).toContainText("No harvest to buy")
  await page.getByTestId("batch-product").selectOption({ label: "Coffee cherries (raw) · kg" })
  await page.getByTestId("batch-code").fill("ILU-C-01")
  await page.getByTestId("batch-price").fill("8000")
  await expect(page.getByTestId("batch-submit")).toBeDisabled()
  expect(sent).toHaveLength(0)
  await expectNoHorizontalScroll(page)
})

test("a buyer reads the card in Swahili", async ({ page }) => {
  await buying(page, [batchMade as Reply], nothingToBuy, "sw")
  await expect(page.getByRole("heading", { name: "Nunua mavuno" })).toBeVisible()
  await expect(page.getByTestId("batch-no-harvests")).toContainText("Hakuna mavuno ya kununua")
  await expectNoHorizontalScroll(page)
})

test.describe("a refused batch", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/farm/supply-batches", status: 422 },
        { url: "/v1/workspace/w1/farm/supply-batches", status: 403 },
        { url: "/v1/workspace/w1/farm/supply-batches", status: 503 },
      ],
    },
  })

  test("422: each message sits at its own field, the harvest's at its kg", async ({ page }) => {
    await buying(page, [batchInvalid as Reply])
    await buy(page)
    await expect(page.getByTestId("batch-code-error")).toContainText("The code has already been taken.")
    await expect(page.getByTestId("batch-price-error")).toContainText("The price per kg must be at least 1.")
    await expect(page.getByTestId("batch-kg-h1-error")).toContainText("current, verified actual figure")
    await expect(page.getByTestId("batch-made")).toHaveCount(0)
    await expectNoHorizontalScroll(page)
  })

  test("403 four eyes: the verifier is told someone else must buy it, as the API wrote it", async ({ page }) => {
    await buying(page, [ownVerification as Reply])
    await buy(page)
    await expect(page.getByTestId("batch-error")).toContainText("A harvest you verified must be bought by someone else.")
    await expect(page.getByTestId("batch-made")).toHaveCount(0)
  })

  test("a lost reply is retried under the same client_ref, and the replay is the one batch", async ({ page }) => {
    const sent = await buying(page, [{ status: 503, body: unavailable }, batchMade as Reply])
    await buy(page)
    await expect(page.getByTestId("batch-error")).toBeVisible()
    await page.getByTestId("batch-submit").click()
    await page.getByTestId("confirm-dialog-confirm").click()
    await expect(page.getByTestId("batch-made")).toContainText("ILU-C-01")
    expect(sent).toHaveLength(2)
    expect(sent[0]!.client_ref).toMatch(KEY)
    expect(sent[1]).toEqual(sent[0])
  })
})

test.describe("options that fail to load", () => {
  test.use({ allow: { responses: [{ url: "/v1/workspace/w1/farm/supply-batches/options?village_id=v1&crop_id=crop1", status: 503 }] } })

  test("show the error with a retry, not an empty card", async ({ page }) => {
    await buying(page, [batchMade as Reply], { status: 503, body: unavailable })
    await expect(page.getByRole("alert")).toBeVisible()
    await expect(page.getByTestId("batch-no-harvests")).toHaveCount(0)
  })
})

test("warehouse update permission allows rename without default or creation access", async ({ page }) => {
  await open(page, "/ops/dispatch")
  let name = "Hill"
  await page.route("**/v1/workspace/w1/farm/dispatch/options", route => route.fulfill({
    json: { data: {
      links: [], lots: [], warehouses: [], receiving_warehouses: [{ id: "wh1", name }], default_warehouse_id: null,
      can_create_warehouse: false, can_update_warehouse: true, can_set_default_warehouse: false,
    } },
  }))
  await page.route("**/v1/workspace/w1/warehouses/wh1", async route => {
    expect(route.request().postDataJSON()).toEqual({ name: "Hill store" })
    name = "Hill store"
    await route.fulfill({ json: { message: "ok" } })
  })
  await page.reload()
  await page.getByRole("button", { name: "Manage warehouses" }).click()
  await expect(page.getByRole("button", { name: /Set as default|Add warehouse/ })).toHaveCount(0)
  await page.getByRole("button", { name: "Rename Hill" }).click()
  await page.getByTestId("warehouse-name").fill("Hill store")
  await page.getByTestId("warehouse-rename").click()
  await expect(page.getByRole("button", { name: "Rename Hill store" })).toBeVisible()
  await expectNoHorizontalScroll(page)
})
