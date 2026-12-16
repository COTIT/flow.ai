// J3: "This opens when you're back online" is a promise. Back online, the page the person asked
// for opens by itself (once), unless they did something else meanwhile; offline lines clear.
import { expect, notice, test, tunnel } from "./offline"
import { sc } from "./scenes-api"
import { dock, s } from "./shell"
import { backToCard, scene, taskLine } from "./task"
import { fakeAgent, startText, v, typeInstead, watch } from "./voice"

test.beforeEach(({ api, guard }) => void [api, guard])

const card = (page: import("@playwright/test").Page) =>
  page.getByRole("region", { name: sc.yourFlow }).getByRole("link").first()

test("a Your Flow card tapped offline opens by itself once back online", async ({
  page,
}) => {
  const flip = await tunnel(page)
  await page.goto("/")
  await expect(card(page)).toBeVisible()
  const href = (await card(page).getAttribute("href"))!
  await flip(true)
  await card(page).click()
  await expect(notice(page)).toBeVisible()
  expect(new URL(page.url()).pathname).toBe("/")

  await flip(false)
  await expect(page).toHaveURL(new RegExp(`${href}$`))
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible()
  await expect(notice(page)).toBeHidden()
  await expect(dock(page)).toBeVisible()
})

test("something else done meanwhile: back online nothing opens by surprise", async ({
  page,
}) => {
  const flip = await tunnel(page)
  await page.goto("/")
  await expect(card(page)).toBeVisible()
  await flip(true)
  await card(page).click()
  await expect(notice(page)).toBeVisible()
  // The person moves on: a tap on something else (orb-first home has no message box).
  const tip = page.getByRole("button", { name: "Dismiss tip" })
  await tip.click()

  await flip(false)
  await expect(notice(page)).toBeHidden()
  await page.waitForTimeout(1_000)
  expect(new URL(page.url()).pathname, "no surprise navigation").toBe("/")
  await expect(tip, "the tap took effect").toHaveCount(0)
})

for (const home of ["cold", "cached"]) {
  test(`Back to home tapped offline in a scene goes home once back online, draft kept (${home})`, async ({
    page,
  }) => {
    const flip = await tunnel(page)
    if (home === "cached") {
      await page.goto("/")
      await card(page).click()
      await expect(page).toHaveURL(/\/scenes\//)
      // The shell exposes Back before the scene scripts finish loading.
      // Interrupted scene loads have separate coverage in screen-load-failure.
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible()
    } else {
      await page.goto("/scenes/orders")
    }
    const back = page.getByRole("button", { name: s.backHome })
    await expect(back).toBeVisible()
    const draft = page.getByLabel(v.message)
    await draft.fill("Draft I am still typing")
    const before = await page.evaluate(() => history.length)
    await flip(true)
    await back.click()
    await expect(notice(page)).toBeVisible()
    await expect(page).toHaveURL(/\/scenes\//)

    await flip(false)
    await expect(page).toHaveURL(/\/$/)
    await expect(notice(page)).toBeHidden()
    // The URL and persistent dock also survive a failed Home chunk.
    await expect(page.locator("[data-home-orb]")).toBeVisible()
    await expect(draft).toHaveText("Draft I am still typing")
    expect(await page.evaluate(() => history.length)).toBe(before + 1)
    await card(page).click()
    await expect(page).toHaveURL(/\/scenes\//)
  })
}

test("returning home after reconnect keeps the pending review without sending it", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  const confirms = watch(page, "confirm")
  const flip = await tunnel(page)
  await page.goto("/")
  await startText(page)
  const draft = page.getByLabel(v.message)
  await draft.fill("Check stock next")
  agent.call("orders_create", { body: { reference: "Flow e2e order" } })
  await expect(scene(page)).toContainText("Confirm action 135790")
  const pending = await taskLine(page)
  await card(page).click()
  await expect(page).toHaveURL(/\/scenes\//)
  await flip(true)
  await page.locator("[data-flow-home]").click()
  await expect(notice(page)).toBeVisible()
  await flip(false)
  await expect(page).toHaveURL(/\/$/)
  await expect(page.locator("[data-home-orb]")).toBeVisible()
  await expect(draft).toHaveText("Check stock next")
  await expect(pending).toHaveAttribute("data-task-state", "needs_approval")
  await backToCard(page)
  await expect(scene(page)).toContainText("Confirm action 135790")
  expect(confirms).toHaveLength(0)
})

test("the voice offline alert goes once the browser is back online", async ({
  page,
}) => {
  const flip = await tunnel(page)
  await page.goto("/")
  await expect(
    page.getByRole("button", { name: typeInstead, exact: true })
  ).toBeVisible()
  await flip(true)
  await page.getByRole("button", { name: typeInstead, exact: true }).click()
  const offlineAlert = dock(page)
    .getByRole("alert")
    .filter({ hasText: v.offline })
  await expect(offlineAlert).toBeVisible()

  await flip(false)
  await expect(offlineAlert).toBeHidden({ timeout: 3_000 })
})
