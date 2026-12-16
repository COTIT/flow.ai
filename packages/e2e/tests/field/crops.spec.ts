import type { Page } from "@playwright/test"

import type { MockReply } from "../../src/api-mock"
import { mockApi } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"

const CROPS = "/workspace/w1/farm/crops"
const meta = (total: number) => ({ current_page: 1, from: total ? 1 : null, to: total || null, last_page: 1, per_page: 100, total })
const crop = (over: Record<string, unknown>) => ({
  id: "c1", code: "MAIZE", name_en: "Maize", name_sw: "Mahindi", measured_by: "area", is_active: true,
  created_at: "2026-12-01T00:00:00Z", updated_at: "2026-12-01T00:00:00Z", ...over,
})
const list = (...rows: unknown[]): MockReply => ({ body: { data: rows, meta: meta(rows.length) } })

type Sent = { key: string; body: unknown }

/** Signed in as ops on /ops/crops. Writes are recorded; `effects` update reads before a write is answered. */
async function open(
  page: Page,
  { crops = list(), extra = {}, effects = {} }: {
    crops?: MockReply
    extra?: Record<string, MockReply>
    effects?: Record<string, (routes: Record<string, MockReply>) => void>
  } = {},
) {
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  const routes: Record<string, MockReply> = {
    "GET /farm/me": me({ name: "Omari Ops", memberships: [role("ops", null)] }),
    [`GET ${CROPS}`]: crops,
    ...extra,
  }
  await mockApi(page, routes)
  const sent: Sent[] = []
  await page.route("**/v1/**", async (route) => {
    const request = route.request()
    const key = `${request.method()} ${new URL(request.url()).pathname.replace(/^\/v1/, "")}`
    if (request.method() !== "GET") sent.push({ key, body: request.postDataJSON() })
    effects[key]?.(routes)
    await route.fallback()
  })
  await page.goto("/ops/crops")
  return sent
}

test("no crops yet: the page says what crops are for and how to add one", async ({ page }) => {
  await open(page)
  await expect(page.getByRole("heading", { name: "Crops" })).toBeVisible()
  const empty = page.getByTestId("empty-state")
  await expect(empty).toContainText("No crops yet")
  await expect(empty).toContainText("Record demand")
  await expect(empty).toContainText("Buy harvest")
  await expect(empty).toContainText("registration")
  await expectNoHorizontalScroll(page)
})

test("the Crops item is in the ops menu", async ({ page }) => {
  await open(page, { crops: list(crop({})) })
  await expect(page.locator('a[href="/ops/crops"]').first()).toBeAttached()
})

test("ops adds a crop", async ({ page }) => {
  const added = crop({ id: "c2", code: "BEANS", name_en: "Beans", name_sw: "Maharage" })
  const sent = await open(page, {
    crops: list(crop({})),
    extra: { [`POST ${CROPS}`]: { status: 201, body: { data: added } } },
    effects: { [`POST ${CROPS}`]: (routes) => { routes[`GET ${CROPS}`] = list(crop({}), added) } },
  })
  const rows = page.getByTestId("crop-row")
  await expect(rows).toHaveCount(1)
  await expect(rows.first()).toContainText("Mahindi")

  await page.getByTestId("crop-create-open").click()
  await page.getByTestId("crop-code").fill("BEANS")
  await page.getByTestId("crop-name-en").fill("Beans")
  await page.getByTestId("crop-name-sw").fill("Maharage")
  await page.getByTestId("crop-limit").fill("1000")
  await page.getByTestId("crop-submit").click()

  await expect(rows).toHaveCount(2)
  await expect(page.getByTestId("crop-saved")).toBeVisible()
  await expect(page.getByTestId("crop-panel")).toHaveCount(0)
  expect(sent.find((s) => s.key === `POST ${CROPS}`)!.body).toEqual({
    code: "BEANS", name_en: "Beans", name_sw: "Maharage", measured_by: "area", kg_per_ha_limit: "1000",
  })
  await expectNoHorizontalScroll(page)
})

test.describe("a refused crop", () => {
  test.use({ allow: { responses: [{ url: `/v1${CROPS}`, status: 422 }] } })

  test("the API's refusal lands on its field", async ({ page }) => {
  await open(page, {
    crops: list(crop({})),
    extra: {
      [`POST ${CROPS}`]: {
        status: 422,
        body: { message: "The given data was invalid.", errors: { code: ["The code has already been taken."] } },
      },
    },
  })
  await page.getByTestId("crop-create-open").click()
  await page.getByTestId("crop-code").fill("MAIZE")
  await page.getByTestId("crop-name-en").fill("Maize")
  await page.getByTestId("crop-name-sw").fill("Mahindi")
  await page.getByTestId("crop-submit").click()
  await expect(page.getByTestId("crop-code-error")).toContainText("already been taken")
  })
})

test("ops edits a crop's names and measure", async ({ page }) => {
  const edited = crop({ name_sw: "Mahindi meupe", measured_by: "unit_count" })
  const sent = await open(page, {
    crops: list(crop({})),
    extra: { [`PATCH ${CROPS}/c1`]: { body: { data: edited } } },
    effects: { [`PATCH ${CROPS}/c1`]: (routes) => { routes[`GET ${CROPS}`] = list(edited) } },
  })
  await page.getByTestId("crop-edit").click()
  await expect(page.getByTestId("crop-name-sw")).toHaveValue("Mahindi")
  await page.getByTestId("crop-name-sw").fill("Mahindi meupe")
  await page.getByTestId("crop-measured-by").click()
  await page.getByRole("option", { name: "Number of units" }).click()
  await page.getByTestId("crop-submit").click()

  await expect(page.getByTestId("crop-row").first()).toContainText("Mahindi meupe")
  expect(sent.find((s) => s.key === `PATCH ${CROPS}/c1`)!.body).toEqual({
    code: "MAIZE", name_en: "Maize", name_sw: "Mahindi meupe", measured_by: "unit_count",
  })
})

test("ops deactivates a crop and turns it back on", async ({ page }) => {
  const off = crop({ is_active: false })
  const sent = await open(page, {
    crops: list(crop({})),
    extra: { [`PATCH ${CROPS}/c1`]: { body: { data: off } } },
    effects: {
      [`PATCH ${CROPS}/c1`]: (routes) => {
        const wasOn = (routes[`GET ${CROPS}`]!.body as { data: Array<{ is_active: boolean }> }).data[0]!.is_active
        routes[`GET ${CROPS}`] = list(crop({ is_active: !wasOn }))
        routes[`PATCH ${CROPS}/c1`] = { body: { data: crop({ is_active: !wasOn }) } }
      },
    },
  })
  const row = page.getByTestId("crop-row").first()
  await expect(row.getByTestId("crop-status")).toHaveText("Active")
  await row.getByTestId("crop-toggle").click()
  await expect(row.getByTestId("crop-status")).toHaveText("Inactive")
  await row.getByTestId("crop-toggle").click()
  await expect(row.getByTestId("crop-status")).toHaveText("Active")
  expect(sent.filter((s) => s.key === `PATCH ${CROPS}/c1`).map((s) => s.body)).toEqual([
    { is_active: false },
    { is_active: true },
  ])
})
