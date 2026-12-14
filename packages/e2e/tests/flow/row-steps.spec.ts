import type { Page } from "@playwright/test"

import { expectNoHorizontalScroll } from "../../src/test"
import { rowAction } from "./lists"
import { HONEY, TEA, menuItem, moreMenu, sc, sceneWorld } from "./scenes-api"
import { expect, member, test } from "./storefront-api"
import { stockReview } from "./task"
import discoveryEn from "../../../../apps/flow/messages/en/discovery.json" with { type: "json" }
import { OFFICE, fakeAgent, send, startText } from "./voice"

const O1 = "01950000-0000-7000-8000-0000000000b1"
const O2 = "01950000-0000-7000-8000-0000000000b2"
const I1 = "01950000-0000-7000-8000-0000000000c1"
const order = (id: string, number: string) => ({
  id,
  number,
  status: "open",
  created_at: "2026-11-10T09:00:00Z",
  total: 125050,
  currency: "EUR",
  decimals: 2,
  customer: null,
})
const item = (ref_id: string, label: string) => ({
  ref_id,
  label,
  available: null,
  minimum: null,
  shortfall: null,
  open_orders: null,
  acknowledged: false,
  money: null,
  since: null,
})
const group = (kind: string, items: unknown[], actions: string[]) => ({
  kind,
  count: items.length,
  open_count: items.length,
  acknowledged_count: 0,
  snoozed_count: 0,
  snoozed: false,
  headline_ref: null,
  impact: { open_orders: null },
  actions,
  items,
})

const restock = (page: Page, id: string) =>
  page.locator(`[data-row="${id}"]`).getByRole("button", { name: /^Restock / })

test.beforeEach(({ api }) => void api)

for (const add of [false, true]) {
  test(
    add
      ? "Bulk add uses exact increments without chat"
      : "Set final stock by default without chat",
    async ({ page, api }) => {
      sceneWorld(api)
      const writes: unknown[] = []
      const sent: string[] = []
      await fakeAgent(page, (text) => sent.push(text))
      api.on("GET", "/workspace/w1/products/:id/stock-with-bins", () => ({
        data: [
          {
            id: "slot",
            warehouse: { id: "wh-main", name: "AFM Store" },
            bin: null,
            shelf: null,
            lot: null,
            reserved: "1.00",
            stock_lvl: "4.00",
            minimal_stock_level: 10,
            maximum_stock_level: 100,
          },
        ],
      }))
      api.on(
        "POST",
        add
          ? "/workspace/w1/products/:id/stocks"
          : "/workspace/w1/products/:id/set-stock-levels",
        ({ body }) => {
          writes.push(body)
          return { before: "4", after: "16", message: "ok" }
        }
      )
      await page.goto(add ? "/scenes/noticed" : "/scenes/stock")
      if (add) {
        for (const id of [HONEY, TEA])
          await page
            .locator(`[data-item="${id}"]`)
            .getByRole("checkbox")
            .check()
        await page.getByRole("button", { name: "Restock", exact: true }).click()
      } else await restock(page, HONEY).click()
      const dialog = page.getByRole("dialog")
      if (add) await dialog.getByRole("radio", { name: "Add units" }).check()
      const inputs = dialog.getByRole("textbox", {
        name: add ? "Add units" : "Set final stock",
      })
      await expect(inputs).toHaveCount(add ? 2 : 1)
      for (const input of await inputs.all()) await input.fill("12")
      await dialog.getByRole("button", { name: "Review changes" }).click()
      await expect(dialog).toContainText(add ? "4 → 16" : "4 → 12")
      expect(writes).toEqual([])
      await dialog.getByRole("button", { name: "Confirm changes" }).click()
      await expect(dialog.getByRole("status")).toContainText("Updated")
      const place = { warehouse_id: "wh-main", reason: "Restock" }
      expect(writes).toEqual(
        add
          ? Array(2).fill({ ...place, mutation_value: "12" })
          : [
              {
                warehouses: [
                  { ...place, stock_lvl: "12", expected_stock_lvl: "4.00" },
                ],
              },
            ]
      )
      expect(sent).toEqual([])
      await expectNoHorizontalScroll(page)
    }
  )
}

test("Restock is hidden without the right to set stock levels", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  api.on("GET", "/me", () => ({ data: { user: member } }))
  await page.goto("/scenes/stock")
  await expect(page.locator(`[data-row="${HONEY}"]`)).toBeVisible()
  await expect(page.getByRole("button", { name: /^Restock / })).toHaveCount(0)
})

test("while a review waits, no row can start another request", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  await page.route("**/api/voice/tools", async (route) => {
    const sent = route.request().postDataJSON() as {
      command?: string
      operationId?: string
    }
    if (sent.command === "execute" && sent.operationId === "stock_set_levels")
      return route.fulfill({ json: stockReview(20) })
    return route.fallback()
  })
  const agent = await fakeAgent(page, () =>
    agent.call("stock_set_levels", {
      path: { product: HONEY },
      body: { warehouses: [{ warehouse_id: "wh-main", stock_lvl: 20 }] },
    })
  )
  await page.goto("/scenes/stock")
  await send(page, "Adjust stock")
  // The review waits (the dock is held): no row offers another request until it is decided.
  await expect(page.locator("[data-held]").first()).toBeAttached()
  await expect(restock(page, TEA)).toHaveCount(0)
})

test("Order Focus: Ship is the row's step; Open in Office (under More) opens that order in a new tab; only record ids pass", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  api.on("GET", "/workspace/w1/orders", () => ({
    data: [
      order(O1, "ORD-0042"),
      { ...order(O2, "ORD-0043"), id: "not-a-record-id" },
    ],
    meta: { current_page: 1, last_page: 1, per_page: 10, total: 2 },
  }))
  await page.goto("/scenes/orders")
  const row = page.locator(`[data-row="${O1}"]`)
  await expect(row.getByRole("button", { name: "Ship ORD-0042" })).toBeVisible()
  // Narrow rows label the menu "More"; wider ones fold it into ⋯ ("Actions for …").
  await row
    .getByRole("button", { name: /^(More|Actions for) ORD-0042$/ })
    .filter({ visible: true })
    .click()
  const open = page.getByRole("menuitem", { name: "Open in Office" })
  await expect(open).toBeVisible()
  await expect(open).toHaveAttribute("href", `${OFFICE}/orders/${O1}`)
  await expect(open).toHaveAttribute("target", "_blank")
  await expect(open).toHaveAttribute("rel", /noopener/)
  await expect(
    page.locator('[data-row="not-a-record-id"]').getByRole("link")
  ).toHaveCount(0)
  await expectNoHorizontalScroll(page)
})

test("Flow noticed: each item's next step is its button; acknowledge and snooze wait under Later", async ({
  page,
  api,
}) => {
  const world = sceneWorld(api)
  const marks: unknown[] = []
  api
    .on("GET", "/workspace/w1/attention/priorities", () => ({
      data: {
        generated_at: "2026-11-11T06:00:00Z",
        restricted: [],
        groups: [
          group(
            "stock.below_minimum",
            [
              {
                ...item(HONEY, "Raw Honey 500g"),
                available: "14",
                minimum: "20",
                shortfall: "6",
              },
            ],
            ["review", "adjust", "acknowledge", "snooze"]
          ),
          group(
            "orders.open",
            [item(O1, "ORD-0042")],
            ["review", "acknowledge", "snooze"]
          ),
          group(
            "invoices.overdue",
            [item(I1, "Neema Shop")],
            ["acknowledge", "snooze"]
          ),
        ],
      },
    }))
    .on("PUT", "/workspace/w1/attention/marks", ({ body }) => {
      marks.push(body)
      return { data: { id: "m1", ...(body as object) } }
    })
  void world
  await page.goto("/scenes/noticed")
  const honey = page.locator(`[data-item="${HONEY}"]`)
  await expect(honey.getByRole("button", { name: /^Restock / })).toBeVisible()
  await expect(
    page
      .locator(`[data-item="${O1}"]`)
      .getByRole("link", { name: /^Open in Office/ })
  ).toHaveAttribute("href", `${OFFICE}/orders/${O1}`)
  await expect(
    page
      .locator(`[data-item="${I1}"]`)
      .getByRole("link", { name: /^Open in Office/ })
  ).toHaveAttribute("href", `${OFFICE}/invoices/${I1}`)
  // Acknowledge is no longer the row's button: it waits with Snooze.
  await expect(
    honey.getByRole("button", { name: sc.noticed.acknowledge, exact: true })
  ).toHaveCount(0)
  await rowAction(page, honey, "acknowledge")
  await expect
    .poll(() => marks)
    .toContainEqual({
      kind: "stock.below_minimum",
      ref_id: HONEY,
      state: "acknowledged",
    })
  await expectNoHorizontalScroll(page)
})

test("Sales: Compare with last week shows both weeks from the API's own answer", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  await page.goto("/scenes/sales")
  await moreMenu(page).click()
  const compare = menuItem(page, sc.compare.button)
  await expect(compare).toHaveAttribute("aria-checked", "false")
  await expect(page.locator("[data-compare]")).toHaveCount(0)
  await compare.click()
  // An on/off choice keeps the menu open: its state shows right there.
  await expect(compare).toHaveAttribute("aria-checked", "true")
  await page.keyboard.press("Escape")
  const panel = page.locator("[data-compare]")
  await expect(panel.getByRole("heading")).toHaveText(
    sc.compare.title.this_week
  )
  const sales = panel.locator('[data-item$="-gross"]')
  // current 12,840.00, base 10,700.00, gross_difference 2,140.00, gross_change_bp 2000.
  await expect(sales).toContainText("€12,840.00")
  await expect(sales).toContainText("€10,700.00")
  await expect(sales).toContainText("+€2,140.00")
  await expect(sales).toContainText("+20%")
  await expect(panel.locator('[data-item$="-orders"]')).toContainText(
    sc.compare.orders
  )
  await expectNoHorizontalScroll(page)
  await moreMenu(page).click()
  await compare.click()
  await expect(page.locator("[data-compare]")).toHaveCount(0)
})

test("Sales compare: without the API's percentage none is shown", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  const sums = (gross: number) => ({
    gross_total: gross,
    net_total: gross,
    orders: 3,
    refunded_total: 0,
    vat_total: 0,
  })
  api.on("GET", "/workspace/w1/sales/compare", () => ({
    data: {
      time_zone: "Africa/Dar_es_Salaam",
      period: { from: "2026-11-09T00:00:00Z", to: "2026-11-12T00:00:00Z" },
      compare_to_period: {
        from: "2026-11-02T00:00:00Z",
        to: "2026-11-05T00:00:00Z",
      },
      currencies: [
        {
          currency: "EUR",
          decimals: 2,
          current: sums(50000),
          base: sums(0),
          gross_difference: 50000,
          net_difference: 50000,
          orders_difference: 3,
          gross_change_bp: null,
          net_change_bp: null,
        },
      ],
    },
  }))
  await page.goto("/scenes/sales")
  await moreMenu(page).click()
  await menuItem(page, sc.compare.button).click()
  const panel = page.locator("[data-compare]")
  await expect(panel).toContainText("+€500.00")
  await expect(panel).not.toContainText("%")
})

test("Sales compare is not offered when the comparison is not readable", async ({
  page,
  api,
}) => {
  sceneWorld(api, { role: "ops" })
  await page.goto("/scenes/sales")
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible()
  await moreMenu(page).click()
  await expect(menuItem(page, sc.compare.button)).toHaveCount(0)
})

test("empty My Routines: one big Set up a weekly report asks Sayla", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  api.on("GET", "/workspace/w1/scheduled-reports", () => ({ data: [] }))
  const sent: string[] = []
  await fakeAgent(page, (text) => sent.push(text))
  await page.goto("/scenes/routines")
  await expect(page.getByText(sc.routines.emptyTitle)).toBeVisible()
  const setUp = page.getByRole("button", { name: sc.routines.setUp })
  expect((await setUp.boundingBox())!.height).toBeGreaterThanOrEqual(56)
  await setUp.click()
  await expect
    .poll(() => sent)
    .toEqual([discoveryEn.discovery.capabilities.schedule_weekly_report.prompt])
  await expectNoHorizontalScroll(page)
})

test.describe("live priority card", () => {
  test.use({
    allow: {
      responses: [
        {
          url: `/v1/workspace/w1/products/${TEA}/set-stock-levels`,
          status: 422,
        },
      ],
    },
  })
  test("review a stale stock count again without resubmitting successful items", async ({
    page,
    api,
  }) => {
    sceneWorld(api)
    const writes: string[] = []
    api.on("GET", "/workspace/w1/products/:id/stock-with-bins", () => ({
      data: [
        {
          id: "slot",
          warehouse: { id: "main", name: "Main" },
          stock_lvl: "4",
          reserved: "0",
        },
      ],
    }))
    for (const id of [HONEY, TEA])
      api.on("POST", `/workspace/w1/products/${id}/set-stock-levels`, () => {
        writes.push(id)
        return id === TEA && writes.length === 2
          ? { status: 422, body: { message: "Stock changed" } }
          : { message: "ok" }
      })
    await page.route("**/api/voice/tools", async (route) => {
      if (
        route.request().postDataJSON()?.operationId !== "attention_priorities"
      )
        return route.fallback()
      await route.fulfill({
        json: {
          status: "completed",
          data: {},
          view: {
            kind: "attention",
            sections: [
              { key: "stock_below_minimum", items: [], counts: { open: 3 } },
            ],
          },
        },
      })
    })
    const agent = await fakeAgent(page)
    await page.goto("/")
    await startText(page)
    agent.call("attention_priorities", {})
    const log = page.getByRole("log").first()
    for (const id of [HONEY, TEA])
      await log.locator(`[data-item="${id}"]`).getByRole("checkbox").check()
    await log.getByRole("button", { name: "Restock", exact: true }).click()
    const dialog = page.getByRole("dialog")
    const inputs = dialog.getByRole("textbox", { name: "Set final stock" })
    await expect(inputs).toHaveCount(2)
    for (const input of await inputs.all()) await input.fill("20")
    async function save() {
      await dialog.getByRole("button", { name: "Review changes" }).click()
      await dialog.getByRole("button", { name: "Confirm changes" }).click()
    }
    await save()
    await expect(dialog.getByRole("alert")).toContainText(
      "Review current stock"
    )
    await expect(inputs).toHaveCount(1)
    await save()
    await expect(dialog.getByRole("status")).toContainText("Updated 2")
    expect(writes).toEqual([HONEY, TEA, TEA])
  })
})
