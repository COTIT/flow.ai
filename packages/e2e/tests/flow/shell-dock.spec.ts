import { expectSingleScroller } from "../../src/test"
import { expect, test, designs } from "./storefront-api"
import { fakeAgent, startText, v, watch, typeInstead } from "./voice"
import { dock, phase, s, openNavigation } from "./shell"

// SIMULATED voice: mock upstream behind Flow's real proxy + a fake ElevenLabs socket.

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    Reflect.set(window, "micRequests", 0)
    const real = navigator.mediaDevices?.getUserMedia?.bind(
      navigator.mediaDevices
    )
    if (real)
      navigator.mediaDevices.getUserMedia = (constraints) => {
        Reflect.set(window, "micRequests", Number(Reflect.get(window, "micRequests")) + 1)
        return real(constraints)
      }
  })
})

test("unsent text stays in the dock across scenes", async ({ page, api }) => {
  designs(api)
  await page.goto("/scenes/pulse") // orb-first home has no message box; a scene's dock does
  const box = dock(page).getByLabel(v.message)
  await box.fill("half a thought")
  // F2: Your Flow also has "Storefront Studio"
  await (await openNavigation(page)).getByRole("link", { name: "Storefront", exact: true }).click()
  await expect(page).toHaveURL(/\/storefront$/)
  await expect(box).toHaveText("half a thought")
  await page.getByRole("button", { name: s.backHome }).click()
  await expect(box).toHaveText("half a thought")
})

test("typing without a conversation starts a text one (never the microphone) and sends", async ({
  page,
  api,
}) => {
  designs(api)
  const sessions = watch(page, "session")
  const agent = await fakeAgent(page, (text, a) => a.say(`You said: ${text}`))
  await page.goto("/scenes/pulse") // orb-first home has no message box; a scene's dock does
  const box = dock(page).getByLabel(v.message)
  await box.fill("How are sales today?")
  await box.press("Enter")
  await expect(page.getByRole("log")).toContainText("You said: How are sales today?")
  await expect(box).toHaveText("")
  await expect(phase(page)).toHaveText(new RegExp(s.phase.live))
  expect(sessions.filter((r) => r.method === "POST")).toHaveLength(1)
  expect(agent.connections).toBe(1)
  expect(await page.evaluate(() => Reflect.get(window, "micRequests"))).toBe(0)
})

test("typed “Hey Sayla, …” starts and sends only the instruction", async ({
  page,
  api,
}) => {
  designs(api)
  const agent = await fakeAgent(page)
  await page.goto("/scenes/pulse") // orb-first home has no message box; a scene's dock does
  await dock(page).getByLabel(v.message).fill("Hey Sayla, show my pending orders")
  await dock(page).getByRole("button", { name: v.send, exact: true }).click()
  await expect
    .poll(() => agent.sent.filter((e) => e.type === "user_message").map((e) => e.text))
    .toEqual(["show my pending orders"])
})

test("text works inside a scene, in the same conversation", async ({ page, api }) => {
  designs(api)
  const agent = await fakeAgent(page, (text, a) => a.say(`Done: ${text}`))
  await page.goto("/")
  await startText(page)
  // F2: Your Flow also has "Storefront Studio"
  await (await openNavigation(page)).getByRole("link", { name: "Storefront", exact: true }).click()
  await dock(page).getByLabel(v.message).fill("Make the hero calmer")
  await dock(page).getByLabel(v.message).press("Enter")
  await expect
    .poll(() => agent.sent.filter((e) => e.type === "user_message").map((e) => e.text))
    .toEqual(["Make the hero calmer"])
  expect(agent.connections).toBe(1)
})

test("text sent while the conversation is still opening is kept and goes out once connected", async ({
  page,
  api,
}) => {
  designs(api)
  // Hold the session start so the conversation is visibly still opening.
  await page.route("**/api/voice/session", async (route) => {
    if (route.request().method() === "POST")
      await new Promise((done) => setTimeout(done, 800))
    await route.continue()
  })
  const agent = await fakeAgent(page)
  await page.goto("/")
  await page.getByRole("button", { name: typeInstead, exact: true }).click()
  const box = dock(page).getByLabel(v.message)
  await box.fill("Sent while opening")
  await box.press("Enter")
  await expect
    .poll(() => agent.sent.filter((e) => e.type === "user_message").map((e) => e.text))
    .toEqual(["Sent while opening"])
  await expect(box).toHaveText("")
})

test.describe("a start that fails", () => {
  test.use({
    allow: { responses: [{ url: "/api/voice/session", status: 503 }] },
  })

  test("forgets the text it was going to send; a later conversation never sends it", async ({
    page,
    api,
  }) => {
    designs(api)
    let refuse = true
    await page.route("**/api/voice/session", async (route) => {
      if (route.request().method() === "POST" && refuse) {
        refuse = false
        return route.fulfill({
          status: 503,
          contentType: "application/json",
          body: JSON.stringify({ error: "unavailable" }),
        })
      }
      await route.continue()
    })
    const agent = await fakeAgent(page)
    await page.goto("/scenes/pulse") // orb-first home has no message box; a scene's dock does
    const box = dock(page).getByLabel(v.message)
    await box.fill("Old question")
    await box.press("Enter")
    // The start fails and says so.
    await expect(dock(page).getByRole("alert")).toBeVisible()
    await expect(phase(page)).not.toHaveText(new RegExp(s.phase.live))
    // The text stays in the box for the person to decide.
    await expect(box).toHaveText("Old question")
    await page.getByRole("button", { name: s.backHome }).click()
    await page.getByRole("button", { name: typeInstead, exact: true }).click()
    await expect(dock(page).getByRole("button", { name: v.addFiles })).toBeVisible()
    await page.waitForTimeout(700)
    expect(agent.sent.filter((e) => e.type === "user_message")).toEqual([])
  })
})

test("Enter before the readiness answer still starts the text conversation and sends", async ({
  page,
  api,
}) => {
  designs(api)
  await page.route("**/api/voice/readiness", async (route) => {
    await new Promise((done) => setTimeout(done, 1000))
    await route.continue()
  })
  const agent = await fakeAgent(page)
  await page.goto("/scenes/pulse") // orb-first home has no message box; a scene's dock does
  const box = dock(page).getByLabel(v.message)
  await box.fill("Early question")
  await box.press("Enter")
  await expect
    .poll(() => agent.sent.filter((e) => e.type === "user_message").map((e) => e.text))
    .toEqual(["Early question"])
  await expect(box).toHaveText("")
})

test("conversation formatting opens above the field and keeps the selection", async ({ page, api }) => {
  designs(api)
  await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  const panel = dock(page)
  const box = panel.getByRole("textbox", { name: v.message })
  await box.fill("Sales")
  await box.press("ControlOrMeta+a")
  const toggle = panel.getByRole("button", { name: s.format.toggle })
  await toggle.click()
  await expect(toggle).toHaveAttribute("aria-expanded", "true")
  const bold = panel.getByRole("button", { name: s.format.bold, exact: true })
  await expect(bold).toBeInViewport({ ratio: 1 })
  await expect.poll(() => bold.evaluate((button) => {
    const form = button.closest("form")!.getBoundingClientRect()
    return button.getBoundingClientRect().top >= form.top
  })).toBe(true)
  await bold.click()
  await expect(box.locator("strong")).toHaveText("Sales")
  await panel.getByRole("button", { name: s.format.strike }).click()
  await expect(box.locator("s")).toHaveText("Sales")
  await toggle.click()
  await expect(bold).toBeHidden()
  await expect(box.locator("s")).toHaveText("Sales")
})

test("format a multiline prompt and send Markdown", async ({ page, api }) => {
  designs(api)
  const agent = await fakeAgent(page)
  await page.goto("/scenes/pulse")
  const box = dock(page).getByLabel(v.message)
  await box.fill("Sales")
  await dock(page).getByRole("button", { name: "Toggle formatting" }).click()
  await box.press("ControlOrMeta+a")
  await dock(page).getByRole("button", { name: "Bold", exact: true }).click()
  await expect(box.locator("strong")).toHaveText("Sales")
  await box.press("ArrowRight")
  await box.press("ControlOrMeta+b")
  await box.press("Shift+Enter")
  await page.keyboard.type("today")
  await box.press("Enter")
  await expect.poll(() => agent.sent.find(e => e.type === "user_message")?.text).toMatch(/^\*\*Sales\*\*\s+today$/)
  await expect(page.getByRole("log").locator("strong")).toContainText("Sales")
})

test("link editing rejects unsafe URLs and never submits the prompt", async ({page, api}) => {
  designs(api)
  const agent = await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  const box = dock(page).getByLabel(v.message)
  await box.fill("Example")
  const toggle = dock(page).getByRole("button", { name: "Toggle formatting" })
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click()
  await box.press("ControlOrMeta+a")
  await dock(page).getByRole("button", { name: "Link", exact: true }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByRole("textbox").fill("javascript:alert(1)")
  await expect(dialog.getByRole("button", { name: "Apply" })).toBeDisabled()
  await dialog.getByRole("textbox").fill("https://example.com")
  await dialog.getByRole("textbox").press("Enter")
  await expect(box.locator("a")).toHaveAttribute("href", "https://example.com")
  expect(agent.connections).toBe(1)
  expect(agent.sent.filter(e => e.type === "user_message")).toHaveLength(0)
})

test("a long draft scrolls inside the editor and keeps Send visible", async ({ page, api }) => {
  designs(api)
  await fakeAgent(page)
  await page.goto("/")
  await startText(page)
  const box = dock(page).getByLabel(v.message)
  await box.fill("A long draft with several lines of text. ".repeat(50))
  expect(await box.evaluate(el => el.scrollHeight > el.clientHeight)).toBe(true)
  await expect(dock(page).getByRole("button", { name: v.send, exact: true })).toBeInViewport()
  await expectSingleScroller(page)
})
