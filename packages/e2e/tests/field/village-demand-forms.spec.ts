import type { Page } from "@playwright/test"

import { mockApi, type MockReply } from "../../src/api-mock"
import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"
import { currencies } from "./equipment.api"
import { buyers, crops, demand, demands, iringa } from "./market.api"
import { ilundo, ilundoCapacity, noOfficers, OFFICERS, villageList } from "./villages.api"

/**
 * QA findings of 7 Dec 2026 on the ops forms: Villages and Record demand.
 * #7 saved form shouting "Required" · #8 "50.000 kW" · #12 red bar on the first keystroke ·
 * #15 two Close buttons, price without its currency · #18 date fields narrower on phones ·
 * #19 end before start · #20 village GPS · #22 Set capacity starting from 1.000.
 */

const W = "/workspace/w1/farm"
const VILLAGES = `${W}/villages`

async function signIn(page: Page, path: string, routes: Record<string, MockReply>) {
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  await mockApi(page, { "GET /farm/me": me({ name: "Omari Ops", memberships: [role("ops", null)] }), [OFFICERS]: noOfficers, ...routes })
  await page.goto(path)
}

test.describe("villages", () => {
  const fifty = { ...ilundo, capacity: { ...ilundoCapacity, capacity_kw: "50.00", basis: "nameplate", simultaneity_factor: "0.800" } }

  test("kW and factor read plainly; Set capacity starts from the village's own figures", async ({ page }) => {
    await signIn(page, "/ops/villages", { [`GET ${VILLAGES}`]: villageList(fifty) })

    const row = page.getByTestId("village-row")
    await expect(row).toContainText("50 kW")
    await expect(row).not.toContainText("50.000")
    await expect(row).toContainText("0.8")
    await expect(row).not.toContainText("0.800")

    await row.getByTestId("village-set-capacity").click()
    await expect(page.getByTestId("village-capacity")).toHaveValue("50")
    await expect(page.getByTestId("village-simultaneity")).toHaveValue("0.8")
    await expect(page.getByTestId("village-basis-select")).toContainText("Nameplate")
    await expect(page.getByTestId("village-create-panel").getByRole("button", { name: "Close" })).toHaveCount(1)
    await expectNoHorizontalScroll(page)
  })

  test("a new village takes the phone's location when asked, with one Close", async ({ page, context }) => {
    await context.grantPermissions(["geolocation"])
    await context.setGeolocation({ latitude: -7.912345, longitude: 35.62 })
    await signIn(page, "/ops/villages", { [`GET ${VILLAGES}`]: villageList(ilundo) })

    await page.getByTestId("village-create-open").click()
    await expect(page.getByRole("button", { name: "Close" })).toHaveCount(1)
    await page.getByTestId("village-use-location").click()
    await expect(page.getByTestId("village-latitude")).toHaveValue("-7.912345")
    await expect(page.getByTestId("village-longitude")).toHaveValue("35.620000")
    // Unsaved is calm grey, and the submit button does not move when it appears.
    await expect(page.getByTestId("unsaved-draft-badge")).toHaveText("Not saved yet")
    await expectNoHorizontalScroll(page)
  })
})

test.describe("record demand", () => {
  const routes = (extra: Record<string, MockReply> = {}): Record<string, MockReply> => ({
    [`GET ${W}/demand-limit`]: { body: { data: { quantity_kg: null } } },
    [`GET ${W}/buyer-demands`]: demands(),
    [`GET ${W}/buyers`]: buyers(iringa),
    [`GET ${W}/crops`]: crops,
    "GET /workspace/w1/currencies": currencies,
    ...extra,
  })

  test("one Close, the price names its currency, dates as wide as the rest, no jump on typing", async ({ page }) => {
    await signIn(page, "/ops/demand", routes())
    await page.getByTestId("demand-create-open").click()

    const panel = page.getByTestId("demand-create-panel")
    await expect(page.getByRole("button", { name: "Close" })).toHaveCount(1)
    await expect(panel.getByLabel("Indicative price per kg (TZS)")).toBeVisible()

    const width = async (testId: string) => (await page.getByTestId(testId).boundingBox())!.width
    const quantity = await width("demand-quantity")
    expect(Math.abs((await width("demand-window-start")) - quantity)).toBeLessThan(1)
    expect(Math.abs((await width("demand-window-end")) - quantity)).toBeLessThan(1)

    const submitTop = async () => (await page.getByTestId("demand-create-submit").boundingBox())!.y
    const before = await submitTop()
    await page.getByTestId("demand-quantity").fill("12")
    await expect(page.getByTestId("unsaved-draft-badge")).toHaveText("Not saved yet")
    expect(await submitTop()).toBe(before)
    await expectNoHorizontalScroll(page)
  })

  test.describe("refused", () => {
    test.use({ allow: { responses: [{ url: `/v1${W}/buyer-demands`, status: 422 }] } })

    test("every field's error shows together, the end date carrying the API's message", async ({ page }) => {
      await signIn(page, "/ops/demand", routes({
        [`POST ${W}/buyer-demands`]: {
          status: 422,
          body: {
            message: "The given data was invalid.",
            errors: {
              buyer_id: ["The buyer id field is required."],
              crop_id: ["The crop id field is required."],
              window_end: ["The window end must be a date after or equal to window start."],
            },
          },
        },
      }))
      await page.getByTestId("demand-create-open").click()
      await page.getByTestId("demand-quantity").fill("500")
      await page.getByTestId("demand-window-start").fill("2026-10-10")
      await expect(page.getByTestId("demand-window-end")).toHaveAttribute("min", "2026-10-10")
      await page.getByTestId("demand-window-end").fill("2026-10-01")
      await page.getByTestId("demand-create-submit").click()

      await expect(page.getByTestId("demand-window-end-error")).toContainText("The end date must be on or after the start date.")
      await expect(page.getByTestId("demand-buyer-error")).toBeVisible()
      await expect(page.getByTestId("demand-crop-error")).toBeVisible()
      await expect(page.getByTestId("unsaved-draft-badge")).toHaveText("3 fields need attention")
      await expectNoHorizontalScroll(page)
    })
  })

  test("a saved demand closes the form; the next one starts clean", async ({ page }) => {
    await signIn(page, "/ops/demand", routes({ [`POST ${W}/buyer-demands`]: { status: 201, body: { data: demand } } }))
    await page.getByTestId("demand-create-open").click()
    await page.getByTestId("demand-buyer").click()
    await page.getByRole("option", { name: "Iringa Grain" }).click()
    await page.getByTestId("demand-crop").click()
    await page.getByRole("option", { name: "Maize" }).click()
    await page.getByTestId("demand-quantity").fill("9000")
    await page.getByTestId("demand-window-start").fill("2026-09-01")
    await page.getByTestId("demand-window-end").fill("2026-10-31")
    await page.getByTestId("demand-create-submit").click()

    await expect(page.getByTestId("demand-create-panel")).toHaveCount(0)
    await expect(page.getByTestId("demand-saved")).toBeVisible()
    await page.getByTestId("demand-create-open").click()
    await expect(page.getByTestId("demand-quantity")).toHaveValue("")
    await expect(page.getByTestId("demand-quantity-error")).toHaveCount(0)
    await expect(page.getByTestId("demand-buyer-error")).toHaveCount(0)
    await expectNoHorizontalScroll(page)
  })
})
