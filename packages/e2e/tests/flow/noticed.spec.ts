// F2: Flow noticed prioritisation over a SIMULATED API. Production test E; checklist B, S.
import { expect, test } from "./storefront-api"
import { rowAction } from "./lists"
import { HONEY, SPICES, TEA, sc, sceneWorld } from "./scenes-api"

// Every test signs in and gets the stand-in API, also those that never touch `api`.
test.beforeEach(({ api }) => void api)

test("acknowledge keeps the alert, snooze hides it, a cleared condition removes it, home follows", async ({
  page,
  api,
}) => {
  const world = sceneWorld(api)
  await page.goto("/scenes/noticed")
  const stock = page.locator('[data-group="stock.below_minimum"]')
  await expect(stock).toContainText(
    "3 products below their minimum stock levels"
  )
  await expect(stock).toContainText("3 open orders".replace("3", "8"))
  // Only the actions the API offers for this kind.
  await expect(
    page.locator('[data-group="orders.open"]').getByRole("button")
  ).toHaveCount(0)

  const honey = stock.locator(`[data-item="${HONEY}"]`)
  await rowAction(page, honey, "acknowledge")
  await expect(honey.locator("[data-acknowledged]:visible")).toHaveText(
    sc.noticed.acknowledged
  )
  expect(api.callsTo("PUT", "/workspace/w1/attention/marks")[0]!.body).toEqual({
    kind: "stock.below_minimum",
    ref_id: HONEY,
    state: "acknowledged",
  })

  await rowAction(page, stock.locator(`[data-item="${TEA}"]`), "week")
  await expect(stock.locator(`[data-item="${TEA}"]`)).toHaveCount(0)
  await expect(stock).toContainText(
    "2 products below their minimum stock levels"
  )

  // Stock raised above the minimum (the real fix happens through a reviewed action, F4).
  world.resolve(SPICES)
  await page.getByRole("button", { name: sc.refresh }).click()
  await expect(stock.locator(`[data-item="${SPICES}"]`)).toHaveCount(0)
  await expect(honey).toBeVisible()

  await page.goto("/")
  await expect(
    page.getByRole("region", { name: sc.noticed.label })
  ).toContainText("1 product below its minimum stock level")
})

test("a row menu whose trigger scrolls out of the pane never stretches the page", async ({
  page,
  api,
}, info) => {
  test.skip(info.project.name !== "flow-mobile", "the pane is short on a phone")
  sceneWorld(api)
  // The briefing puts its chart above the list, so the last row sits low in the pane.
  await page.goto("/scenes/pulse")
  const pane = page.locator("main[data-flow-scroll]")
  const trigger = page
    .locator(`[data-item="${SPICES}"] [aria-haspopup="menu"]`)
    .filter({ visible: true })
    .first()
  await trigger.click()
  await expect(page.getByRole("menu")).toBeVisible()
  // The pane scrolls back up with the menu open: the trigger leaves the screen below.
  await pane.evaluate((el) => el.scrollTo(0, 0))
  await expect
    .poll(async () => (await trigger.boundingBox())?.y ?? 0)
    .toBeGreaterThan(page.viewportSize()!.height)
  // The guard then checks that only the pane scrolls, never the page.
})

test("nothing to notice is said calmly, not as an empty box", async ({
  page,
  api,
}) => {
  api.on("GET", "/workspace/w1/attention/priorities", () => ({
    data: { generated_at: "2026-11-11T06:00:00Z", groups: [], restricted: [] },
  }))
  await page.goto("/")
  await expect(
    page.getByRole("region", { name: sc.noticed.label })
  ).toContainText(sc.noticed.calm)
  await page.goto("/scenes/noticed")
  await expect(page.getByText(sc.noticed.calm)).toBeVisible()
})

test.describe("priorities down", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/attention/priorities", status: 503 },
      ],
    },
  })
  test("a failed priorities call offers a retry inside the scene", async ({
    page,
    api,
  }) => {
    api.on("GET", "/workspace/w1/attention/priorities", () => ({
      status: 503,
      body: { message: "down" },
    }))
    await page.goto("/scenes/noticed")
    // The query retries a few times (backoff) before it says it failed.
    await expect(page.getByRole("button", { name: sc.retry })).toBeVisible({
      timeout: 15_000,
    })
  })
})

test("a restricted attention or report panel says so and never asks for its data", async ({
  page,
  api,
}) => {
  const scene = (key: string, id: string, type: string) => ({
    scene: key,
    position: 0,
    hidden: false,
    saved: false,
    schema_version: 1,
    config: { components: [{ id, type }] },
    restricted: [id],
  })
  api.on("GET", "/workspace/w1/flow/scenes", () => ({
    data: [
      scene("noticed", "attention", "attention_panel"),
      scene("routines", "reports", "report_list"),
    ],
  }))
  for (const [path, title] of [
    ["/scenes/noticed", "Needs your attention"],
    ["/scenes/routines", "Scheduled reports"],
  ] as const) {
    await page.goto(path)
    await expect(
      page.getByRole("heading", { level: 1, name: title })
    ).toBeVisible()
    await expect(page.locator("[data-restricted]")).toContainText(sc.restricted)
    await expect(page.getByText(sc.noticed.calm)).toHaveCount(0)
  }
  // Priorities are still read by F3's dock to rank its suggestions (the API filters them per
  // member; attention_panel needs no extra right), so only the report list proves the panel skipped.
  expect(api.callsTo("GET", "/workspace/w1/scheduled-reports")).toHaveLength(0)
})

test("bulk marks affect only selected rows, skip seen items and clear selection", async ({
  page,
  api,
}) => {
  sceneWorld(api)
  await page.goto("/scenes/noticed")
  const stock = page.locator('[data-group="stock.below_minimum"]')
  const all = stock.getByRole("checkbox", { name: "Select 3 shown" })
  const row = (id: string) =>
    stock.locator(`[data-item="${id}"]`).getByRole("checkbox")
  await all.check()
  await stock.getByRole("button", { name: "Clear selection" }).click()
  await expect(all).not.toBeChecked()
  await row(HONEY).press("Space")
  await row(TEA).check()
  await expect(all).toHaveJSProperty("indeterminate", true)
  await stock
    .getByRole("button", { name: sc.noticed.acknowledge, exact: true })
    .click()
  await expect(stock.locator("[data-acknowledged]:visible")).toHaveCount(2)
  await all.check()
  await stock
    .getByRole("button", { name: sc.noticed.acknowledge, exact: true })
    .click()
  await expect(stock.locator("[data-acknowledged]:visible")).toHaveCount(3)
  await expect(all).not.toBeChecked()
  await all.check()
  await stock.getByRole("button", { name: "Tomorrow", exact: true }).click()
  await expect(stock).toHaveCount(0)
  const writes = api
    .callsTo("PUT", "/workspace/w1/attention/marks")
    .map((c) => c.body)
  expect(writes).toHaveLength(6)
  for (const ref_id of [HONEY, TEA, SPICES]) {
    expect(writes).toContainEqual({
      kind: "stock.below_minimum",
      ref_id,
      state: "acknowledged",
    })
    expect(writes).toContainEqual({
      kind: "stock.below_minimum",
      ref_id,
      state: "snoozed",
      snooze: "until_tomorrow",
    })
  }
})

test.describe("partial webhook update", () => {
  test.use({
    allow: {
      responses: [{ url: "/v1/workspace/w1/attention/marks", status: 422 }],
    },
  })
  test("webhooks show readable events and times, retry only failed visible deliveries", async ({
    page,
    api,
  }) => {
    sceneWorld(api)
    const items = [
      "product.changed",
      "product.changed",
      "shipment.status_changed",
    ].map((label, index) => ({
      label,
      ref_id: String(index),
      since: `2026-11-1${index}T06:00:00Z`,
      acknowledged: false,
      available: null,
      minimum: null,
    }))
    api.on("GET", "/workspace/w1/attention/priorities", () => ({
      data: {
        restricted: [],
        groups: [
          {
            kind: "webhooks.failed",
            count: 36,
            impact: { open_orders: null },
            actions: ["snooze"],
            items,
          },
        ],
      },
    }))
    let fail = true
    api.on("PUT", "/workspace/w1/attention/marks", ({ body }) => {
      if ((body as { ref_id: string }).ref_id === "1" && fail) {
        fail = false
        return { status: 422, body: { message: "Failed" } }
      }
      return { data: body }
    })
    await page.goto("/scenes/noticed")
    const group = page.locator('[data-group="webhooks.failed"]')
    await expect(group).not.toContainText("product.changed")
    await expect(group.getByText(/^Product changed · /)).toHaveCount(2)
    await expect(group).toContainText("Shipment status changed")
    await group.getByRole("checkbox", { name: "Select 3 shown" }).check()
    await expect(
      group.getByRole("button", { name: sc.noticed.acknowledge })
    ).toHaveCount(0)
    await page.evaluate(() => {
      window.open = (url) => {
        document.body.dataset.tabs = (document.body.dataset.tabs ?? "") + String(url)
        return null
      }
    })
    await group.getByRole("button", { name: "Open in Office", exact: true }).click()
    const fallback = group.getByRole("status").getByRole("link")
    await expect(fallback).toHaveCount(1)
    expect(await page.locator("body").getAttribute("data-tabs")).toEqual(await fallback.getAttribute("href"))
    const week = group.getByRole("button", { name: "In a week", exact: true })
    await week.click()
    await expect(group.getByText(/Couldn’t update 1 item/)).toBeVisible()
    await expect(
      group.locator('[data-item="1"]').getByRole("checkbox")
    ).toBeChecked()
    await expect(group.getByText("1 selected")).toBeVisible()
    await week.click()
    await expect(week).toHaveCount(0)
    const writes = api
      .callsTo("PUT", "/workspace/w1/attention/marks")
      .map((c) => c.body)
    expect(writes).toHaveLength(4)
    expect(writes[3]).toEqual({
      kind: "webhooks.failed",
      ref_id: "1",
      state: "snoozed",
      snooze: "seven_days",
    })
  })
})
