// P9: keyboard and screen-reader focus. SIMULATED API + voice.
import type { Page } from "@playwright/test"

import { focusLook } from "../../src/focus"
import { seedSession } from "../../src/session"
import { mockApi } from "./api"
import { sc } from "./scenes-api"
import { s } from "./shell"
import { api as discoveryApi, d, OWNER } from "./discovery"
import { expect, test } from "./storefront-api"
import { proposeStock, readBack, receipt, scene, stockRoutes } from "./task"
import { fakeAgent, heard, startText, v, typeInstead } from "./voice"

const controls = (page: Page) => ({
  button: page.getByRole("button", { name: typeInstead, exact: true }),
  field: page.getByLabel(v.message),
})

test.describe("P9-2: forced colours (Windows High Contrast)", () => {
  test.use({ forcedColors: "active" })
  test("focus is drawn as an outline on buttons and fields", async ({
    page,
    api,
  }) => {
    void api
    await fakeAgent(page) // "Type instead" connects: never to the real ElevenLabs
    await page.goto("/")
    for (const [name, control] of Object.entries(controls(page))) {
      // Orb-first home has no message box: the field is checked in the conversation.
      if (name === "field") await controls(page).button.click()
      const look = await focusLook(control)
      expect(look.visible, name).toBe(true)
      expect(look.outline, `${name}: no outline in forced colours`).not.toBe(
        "none"
      )
      expect(look.width, name).toBeGreaterThanOrEqual(2)
    }
  })
})

test("P9-2: the normal focus look is unchanged (ring, no outline)", async ({
  page,
  api,
}) => {
  void api
  await page.goto("/")
  const look = await focusLook(controls(page).button)
  expect(look.visible).toBe(true)
  expect(look.outline).toBe("none")
  expect(look.ring).not.toBe("none")
})

/** Presses Enter on `target` as a keyboard user would. */
async function pressByKeyboard(target: import("@playwright/test").Locator) {
  await target.page().keyboard.press("Tab")
  await target.focus()
  await target.page().keyboard.press("Enter")
}
const onBody = (page: Page) =>
  page.evaluate(() => document.activeElement === document.body)

test("P9-1: dismissing the tip by keyboard moves focus to “What can Sayla do?”", async ({
  page,
}) => {
  await seedSession(page)
  await mockApi(page, discoveryApi(OWNER))
  await page.goto("/")
  await pressByKeyboard(page.getByRole("button", { name: d.hint.dismiss }))
  await expect(page.getByRole("link", { name: d.hint.whatCanDo })).toBeFocused()
})

test.describe("P9-1: a decided review never drops focus to the page", () => {
  test.beforeEach(async ({ api }) => {
    const stock =
      readBack("120.00")["GET /workspace/w1/products/p-500/stock-with-bins"]!
    api.on(
      "GET",
      "/workspace/:ws/products/:id/stock-with-bins",
      () => stock.body as object
    )
  })

  test("Approve by keyboard: focus follows to the receipt", async ({
    page,
  }) => {
    const agent = await fakeAgent(page)
    await stockRoutes(page)
    await proposeStock(page, agent)
    await pressByKeyboard(scene(page).getByRole("button", { name: v.approve }))
    await expect(receipt(page)).toHaveAttribute("data-receipt", "completed")
    await page.waitForTimeout(200)
    expect(await onBody(page), "focus lost to <body> after Approve").toBe(false)
  })

  test("Cancel by keyboard: focus moves to the conversation it returns to", async ({
    page,
  }) => {
    const agent = await fakeAgent(page)
    await stockRoutes(page)
    await proposeStock(page, agent)
    await pressByKeyboard(
      scene(page).getByRole("button", { name: v.cancel, exact: true })
    )
    await expect(
      page.getByRole("heading", { name: "Conversation" })
    ).toBeFocused()
    // The cancel itself is read from the transcript's polite log.
    await expect(page.getByRole("log")).toContainText("Cancelled")
  })
})

test.describe("P9-4: a review or a voice upgrade never strands keyboard focus", () => {
  test.beforeEach(async ({ api }) => {
    const stock =
      readBack("120.00")["GET /workspace/w1/products/p-500/stock-with-bins"]!
    api.on(
      "GET",
      "/workspace/:ws/products/:id/stock-with-bins",
      () => stock.body as object
    )
  })

  test("P9-4a: a review arriving while the person types keeps the composer, is announced and is reachable by Tab", async ({
    page,
  }) => {
    const agent = await fakeAgent(page)
    await stockRoutes(page)
    await page.goto("/")
    await startText(page)
    const box = page.getByLabel(v.message)
    await box.focus()
    await page.keyboard.type("set honey to")
    agent.call("stock_set_levels", {
      path: { product: "p-500" },
      body: { warehouses: [{ warehouse_id: "wh-main", stock_lvl: 120 }] },
    })
    const approve = scene(page).getByRole("button", { name: v.approve })
    await expect(approve).toBeVisible()
    await page.waitForTimeout(300)
    // Never taken from someone typing; what they typed stays.
    await expect(box).toBeFocused()
    await expect(box).toHaveText("set honey to")
    // Said once, politely: a screen reader hears that a review is ready and how to reach it.
    await expect(
      page
        .locator('[aria-live="polite"], [role="status"]')
        .filter({ hasText: /^A change is ready to check/ })
    ).toHaveCount(1)
    // From the composer, Approve is reachable by keyboard (presses measured both ways).
    const presses = async (key: "Tab" | "Shift+Tab") => {
      await box.focus()
      for (let i = 1; i <= 40; i++) {
        await page.keyboard.press(key)
        if (await approve.evaluate((el) => el === document.activeElement))
          return i
      }
      return Infinity
    }
    const forward = await presses("Tab")
    const back = await presses("Shift+Tab")
    console.log(
      `[P9-4a] ${page.viewportSize()!.width}px: Approve after Tab ×${forward}, Shift+Tab ×${back}`
    )
    expect(
      Math.min(forward, back),
      "Approve unreachable by keyboard from the composer"
    ).toBeLessThan(Infinity)
  })

  test("P9-4c: Switch to voice from the dock inside a scene keeps focus in the dock", async ({
    page,
  }) => {
    await fakeAgent(page)
    await page.goto("/")
    await startText(page)
    await page.getByRole("button", { name: s.backHome }).first().click()
    await page
      .getByRole("region", { name: sc.yourFlow })
      .getByRole("link")
      .first()
      .click()
    await expect(page).toHaveURL(/\/scenes\//)
    await pressByKeyboard(page.getByRole("button", { name: s.switchVoice }))
    await page.waitForTimeout(800)
    expect(
      await onBody(page),
      "focus lost to <body> after Switch to voice in a scene"
    ).toBe(false)
    await expect(page.getByLabel(v.message)).toBeFocused()
  })

  // Seed 1199692425 (keyboard persona, loaded machine): a line held while the agent works is sent
  // when the answer lands; that send turned the focused Switch to voice disabled, focus to <body>.
  test("P9-4d: a held line sent when the answer lands keeps focus on Switch to voice", async ({
    page,
  }) => {
    const agent = await fakeAgent(page)
    await page.goto("/scenes/stock")
    const box = page.getByLabel(v.message)
    await box.fill("Sales today?")
    await box.press("Enter")
    await heard(agent, "Sales today?")
    agent.say("Sales today are 120.")
    // The agent is answering: this line is saved and held until the answer settles.
    await box.fill("And yesterday?")
    await box.press("Enter")
    await expect(page.getByRole("log", { name: v.transcript })).toContainText(
      "You: And yesterday?"
    )
    const upgrade = page.getByRole("button", { name: s.switchVoice })
    await expect(upgrade).toBeEnabled()
    await page.keyboard.press("Tab")
    await upgrade.focus()
    await expect(upgrade).toBeFocused()
    // A slow save keeps the held line's send (and the dock's hold) going while it is checked.
    let release = () => {}
    const saved = new Promise<void>((resolve) => (release = resolve))
    await page.route("**/api/voice/history", async (route) => {
      await saved
      await route.fallback()
    })
    await expect(upgrade).toBeDisabled()
    expect(
      await onBody(page),
      "focus lost to <body> when the held line was sent"
    ).toBe(false)
    await expect(upgrade).toBeFocused()
    release()
    await heard(agent, "And yesterday?")
    await expect(upgrade).toBeFocused()
  })

  test("P9-4b: Switch to voice by keyboard keeps focus on the page", async ({
    page,
  }) => {
    await fakeAgent(page)
    await page.goto("/")
    await startText(page)
    const upgrade = page
      .getByRole("button", { name: /Switch to voice|Talk instead/ })
      .first()
    await pressByKeyboard(upgrade)
    await page.waitForTimeout(800)
    expect(
      await onBody(page),
      "focus lost to <body> after Switch to voice"
    ).toBe(false)
  })
})

test("P9-5: the explorer's tab panel shows keyboard focus with the same ring as a button", async ({
  page,
}) => {
  await seedSession(page)
  await mockApi(page, discoveryApi(OWNER))
  await page.goto("/explore")
  const panel = page.getByRole("tabpanel").first()
  await expect(panel).toBeVisible()
  const look = await focusLook(panel)
  expect(look.visible).toBe(true)
  expect(look.ring, "no visible focus on the tab panel").not.toBe("none")
})

test("P9-6: Shift+Tab from the dock reaches the orb only where it can be seen (home scrolled down)", async ({
  page,
  api,
}) => {
  void api
  await page.goto("/")
  await expect(page.getByRole("region", { name: sc.yourFlow })).toBeVisible()
  await page
    .locator("[data-flow-scroll]")
    .evaluate((el) => el.scrollTo(0, el.scrollHeight))
  // Orb-first home: the orb's keyboard target is its place in the page; the dock holds the chips.
  const orb = page.getByRole("button", { name: s.tapToTalk, exact: true })
  await page
    .getByRole("region", { name: s.dock })
    .getByRole("list")
    .getByRole("button")
    .first()
    .focus()
  let reached = false
  for (let i = 0; i < 30 && !reached; i++) {
    await page.keyboard.press("Shift+Tab")
    reached = await orb
      .evaluate((el) => el === document.activeElement)
      .catch(() => false)
  }
  expect(reached, "orb unreachable by Shift+Tab").toBe(true)
  // Drawn where it is: inside the viewport and not hidden under anything (WCAG 2.4.11).
  const onScreen = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement
    const r = el.getBoundingClientRect()
    if (
      r.bottom <= 0 ||
      r.top >= innerHeight ||
      r.right <= 0 ||
      r.left >= innerWidth
    )
      return false
    const hit = document.elementFromPoint(
      r.left + r.width / 2,
      r.top + r.height / 2
    )
    // The orb itself is drawn over its button; anything else on top hides it.
    return (
      !!hit && (hit === el || el.contains(hit) || !!hit.closest("[data-orb]"))
    )
  })
  expect(onScreen, "the focused orb is off screen").toBe(true)
})

// At 200% zoom the editor leaves room only for the Suggestions trigger.
// Back re-ranks its items. The keyboard must still reach them without clipping.
test.describe("P9-7: 200% zoom", () => {
  test.use({ viewport: { width: 640, height: 400 }, deviceScaleFactor: 2 })
  test("the focused suggestions menu stays in view when actions re-rank", async ({
    page,
    api,
  }) => {
    void api
    await fakeAgent(page)
    await page.goto("/")
    await startText(page)
    await page.getByRole("button", { name: s.backHome }).first().click()
    await page
      .getByRole("region", { name: sc.yourFlow })
      .getByRole("link", { name: /Stock/ })
      .first()
      .click()
    await expect(page).toHaveURL(/\/scenes\/stock$/)
    await page.getByRole("button", { name: s.backHome }).first().click()
    await expect(page).toHaveURL(/\/$/)
    // In the conversation the short-screen dock is one row: the pills share it with the message box.
    await page.locator("[data-orb]").click()
    await expect(page.getByLabel(v.message)).toBeVisible()
    const pills = page
      .getByRole("region", { name: s.dock })
      .getByRole("list")
      .getByRole("button")
    const focused = pills.filter({ hasText: d.moreSuggestions })
    await focused.press("Enter")
    const items = page.getByRole("menuitem")
    await expect(items).toHaveCount(3)
    const previous = await items.allTextContents()
    await page.keyboard.press("Escape")
    await expect(focused).toBeFocused()
    await page.goBack()
    await expect(page).toHaveURL(/\/scenes\/stock$/)
    await expect(focused).toBeFocused()
    await expect
      .poll(() =>
        focused.evaluate((el) => {
          const r = el.getBoundingClientRect()
          const row = el.closest("ul")!.getBoundingClientRect()
          return (
            r.left >= Math.max(0, row.left) - 1 &&
            r.right <= Math.min(innerWidth, row.right) + 1 &&
            r.top >= 0 &&
            r.bottom <= innerHeight
          )
        })
      )
      .toBe(true)
    await page.keyboard.press("Enter")
    await expect(items.first()).toBeInViewport()
    await expect(items.first()).toBeFocused()
    await expect(items.first()).toHaveCSS("outline-style", "solid")
    await expect(items).not.toHaveText(previous)
    await page.keyboard.press("Escape")
    await expect(focused).toBeFocused()
  })
})
