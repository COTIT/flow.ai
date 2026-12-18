import { expect, test, designs } from "./storefront-api"
import { fakeAgent, startText, typeInstead } from "./voice"
import { dock, expectOrbClear, orb, orbAt, phase, s, openNavigation, homeOrb } from "./shell"

// SIMULATED voice: mock upstream behind Flow's real proxy + a fake ElevenLabs socket.
// Design tests 1, 2 (storefront as the scene), 6, 7 and 10 (every project width).

test("one orb moves home → conversation → scene → conversation → home, never over the frame", async ({
  page,
  api,
}) => {
  designs(api)
  const agent = await fakeAgent(page, (text, a) => a.say(`Answer: ${text}`))
  await page.goto("/")
  const header = page.locator("[data-flow-header]")
  await orbAt(page, "ambient")
  await expect(orb(page)).toHaveCount(1)
  // The Sayla orb, its state in words for assistive tech only (the caption shows it on screen).
  const sayla = orb(page).locator("[data-sayla-orb]")
  await expect(sayla).toHaveCount(1)
  await expect(sayla).toHaveAttribute("data-state", "idle")
  // On home the orb is drawn over its keyboard button (named by its words), so this picture is
  // hidden from assistive tech there; its state words are still in the drawing.
  await expect(sayla.locator('[role="status"]')).toHaveText(s.orb.idle)
  await expect(sayla.locator("canvas")).toHaveCount(1)
  const canvas = await sayla.locator("canvas").elementHandle()
  await expectOrbClear(page, [
    header,
    dock(page),
    page.getByRole("heading", { level: 1 }),
    page.getByRole("button", { name: typeInstead }),
  ])

  // 1: home → voice: the orb grows into the conversation.
  await startText(page)
  await orbAt(page, "immersive")
  await expectOrbClear(page, [header, dock(page), page.getByRole("log")])
  await expect(phase(page)).toHaveText(new RegExp(s.phase.live))

  // 2: a scene opens: the orb shrinks to the upper right of the content, same connection.
  await (await openNavigation(page)).getByRole("link", { name: "Storefront" }).click()
  await expect(page).toHaveURL(/\/storefront$/)
  await orbAt(page, "compact")
  expect(await canvas?.evaluate((node) => node.isConnected)).toBe(true)
  const heading = page.getByRole("heading", { level: 1 })
  await expect(heading).toBeVisible()
  await expectOrbClear(page, [header, dock(page), heading])
  const ball = (await orb(page).boundingBox())!
  const { width, height } = page.viewportSize()!
  if (width < 640)
    // Phone: the conversation sheet holds it, in its peek at the bottom (PhoneSheet board).
    expect(ball.y).toBeGreaterThan(height / 2)
  else expect(ball.x + ball.width / 2).toBeGreaterThan(width / 2)

  // 6: the compact orb opens the same conversation again.
  await page.getByRole("button", { name: s.orbOpen }).click()
  await expect(page).toHaveURL(/\/$/)
  await orbAt(page, "immersive")
  await expect(page.getByRole("log")).toBeVisible()

  // 7: back home: ambient orb (in the sheet on a phone), still connected.
  await page.getByRole("button", { name: s.backHome }).click()
  await orbAt(page, homeOrb(page))
  await expect(phase(page)).toHaveText(new RegExp(s.phase.live))
  expect(agent.connections).toBe(1)
})

test.describe("reduced motion", () => {
  test.use({ reducedMotion: "reduce" })

  test("the orb changes place instantly", async ({ page, api }) => {
    designs(api)
    await fakeAgent(page)
    await page.goto("/")
    await orbAt(page, "ambient")
    await startText(page)
    await expect(orb(page)).toHaveAttribute("data-orb", "immersive")
    expect(await orb(page).evaluate((el) => el.getAnimations().length)).toBe(0)
    expect(await orb(page).evaluate((el) => getComputedStyle(el).transitionDuration)).toBe("0s")
    // The still orb's words stay off screen: nothing spills over the caption below the slot.
    await expect(orb(page).locator("[data-sayla-orb]")).toHaveAttribute("data-still", "true")
    await expect(orb(page).locator("canvas")).toHaveCount(0)
    const words = (await orb(page).locator(".sayla-orb-label").boundingBox())!
    expect(words.width).toBeLessThanOrEqual(1)
  })
})

test("Aperture falls back when its WebGL context is lost", async ({ page, api }) => {
  designs(api)
  await fakeAgent(page)
  await page.goto("/")
  const ring = orb(page).locator("[data-sayla-orb]")
  await expect(ring).toHaveAttribute("data-still", "false")
  await ring.locator("canvas").evaluate((canvas: HTMLCanvasElement) => {
    canvas.getContext("webgl2")!.getExtension("WEBGL_lose_context")!.loseContext()
  })
  await expect(ring).toHaveAttribute("data-still", "true")
  await expect(ring.locator('[role="status"]')).toHaveText(s.orb.idle)
  await startText(page)
  await orbAt(page, "immersive")
})

test("without WebGL the still ring keeps its label and tracks the conversation", async ({ page, api }) => {
  designs(api)
  await fakeAgent(page)
  await page.addInitScript(() => {
    const canvas = HTMLCanvasElement.prototype
    canvas.getContext = new Proxy(canvas.getContext, {
      apply(getContext, target, args) {
        if (args[0] === "webgl2") {
          target.dataset.unavailable = "true"
          return null
        }
        return Reflect.apply(getContext, target, args)
      },
    })
  })
  await page.goto("/")
  const ring = orb(page).locator("[data-sayla-orb]")
  await expect(ring.locator("canvas")).toHaveAttribute("data-unavailable", "true")
  await expect(ring).toHaveAttribute("data-still", "true")
  await expect(ring.locator('[role="status"]')).toHaveText(s.orb.idle)
  await startText(page)
  await orbAt(page, "immersive")
  await expect(ring).toHaveAttribute("data-still", "true")
})

test("Aperture briefly marks each confirmed result and returns to the current activity", async ({ page, api }) => {
  designs(api)
  const agent = await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  const ring = orb(page).locator("[data-sayla-orb]")
  for (const status of ["completed", "failed"]) {
    await page.route("**/api/voice/tools", (route) => route.fulfill({ json: { status } }), { times: 1 })
    agent.call("orders_list")
    const result = status === "completed" ? "success" : "error"
    await expect(ring).toHaveAttribute("data-state", result)
    // The tool finished, but the agent may still be preparing its answer.
    if (status === "completed")
      await expect(ring).toHaveAttribute("data-state", "thinking", { timeout: 3000 })
    agent.say(status === "completed" ? "Here are your orders." : "I couldn't load the orders.")
    await expect(ring).toHaveAttribute("data-state", "idle", { timeout: 3000 })
  }
})

test("opening the conversation from the orb moves focus into it, never onto a hidden element", async ({
  page,
  api,
}) => {
  designs(api)
  await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  await (await openNavigation(page)).getByRole("link", { name: "Storefront" }).click()
  await orbAt(page, "compact")
  await page.getByRole("button", { name: s.orbOpen }).click()
  await orbAt(page, "immersive")
  const focus = () =>
    page.evaluate(() => {
      const el = document.activeElement
      return {
        hidden: !!el?.closest('[aria-hidden="true"]'),
        body: el === document.body,
        text: el?.textContent ?? "",
      }
    })
  await expect.poll(focus).toEqual({ hidden: false, body: false, text: s.conversation })
})
