import { s } from "./shell"
import { seedSession } from "../../src/session"
import { expect, test } from "../../src/test"
import { flowApi, mockApi } from "./api"
import { fakeAgent, v, tapOrb } from "./voice"

// SIMULATED voice: mock upstream behind Flow's real proxy + a fake ElevenLabs socket.

test.beforeEach(async ({ page }) => {
  await seedSession(page)
  await mockApi(page, flowApi())
  await page.addInitScript(() => {
    Reflect.set(window, "micRequests", 0)
    const real = navigator.mediaDevices?.getUserMedia?.bind(
      navigator.mediaDevices
    )
    if (real)
      navigator.mediaDevices.getUserMedia = (constraints) => {
        Reflect.set(
          window,
          "micRequests",
          Number(Reflect.get(window, "micRequests")) + 1
        )
        return real(constraints)
      }
  })
})

test.use({
  permissions: ["microphone"],
  launchOptions: {
    args: [
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
    ],
  },
})

test("the microphone opens only after Start, and can be muted", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  expect(await page.evaluate(() => Reflect.get(window, "micRequests"))).toBe(0)
  await tapOrb(page) // orb-first home: the orb starts voice
  await expect(page.getByRole("button", { name: v.endCall })).toBeVisible()
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, "micRequests")))
    .toBeGreaterThan(0)
  await expect.poll(() => agent.connections).toBe(1)
  const status = page.getByRole("status").filter({
    hasText: new RegExp(
      [v.activity.listening, v.activity.holdToTalk, v.activity.muted].join("|")
    ),
  })
  await expect(status.first()).toBeVisible()
})

test("voice controls have icon targets and localized hover and keyboard hints", async ({
  page,
}, info) => {
  await fakeAgent(page)
  await page.goto("/")
  await tapOrb(page)
  const tools = page.locator("[data-call-tools]")
  for (const name of [s.type, v.holdToTalk, v.transcript, v.endCall]) {
    const button = tools.getByRole("button", { name, exact: true })
    await expect(button).toBeVisible()
    await expect(button).toHaveText("")
    await expect(button.locator("svg")).toBeVisible()
    const box = (await button.boundingBox())!
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44)
    if (info.project.name === "flow-desktop") {
      await button.hover()
      await expect(page.getByRole("tooltip")).toHaveText(name)
      await page.keyboard.press("Escape")
      await expect(page.getByRole("tooltip")).toBeHidden()
    }
  }
  const hold = tools.getByRole("button", { name: v.holdToTalk, exact: true })
  const mode = tools.getByRole("combobox", { name: s.mic })
  const micBox = (await hold.boundingBox())!
  const modeBox = (await mode.boundingBox())!
  expect(Math.min(micBox.width, micBox.height)).toBeGreaterThanOrEqual(48)
  expect(Math.min(modeBox.width, modeBox.height)).toBeGreaterThanOrEqual(44)
  expect(micBox.x - modeBox.x - modeBox.width).toBeGreaterThanOrEqual(8)
  const row = (await tools.boundingBox())!
  expect(
    Math.abs(micBox.x + micBox.width / 2 - row.x - row.width / 2)
  ).toBeLessThan(1)
  const wave = tools.locator(".sf-mic-wave")
  await expect(wave).toHaveCount(0)
  const mobile = page.viewportSize()!.width < 640
  await expect(tools.locator(".lucide-chevron-down")).toBeVisible({
    visible: !mobile,
  })
  await expect(tools.locator(".lucide-sliders-horizontal")).toBeVisible({
    visible: mobile,
  })
  await hold.focus()
  await page.keyboard.down("Space")
  await expect(hold).toHaveAttribute("aria-pressed", "true")
  await expect(wave).toBeVisible()
  await page.keyboard.up("Space")
  await expect(hold).toHaveAttribute("aria-pressed", "false")
  await expect(wave).toHaveCount(0)
  await page.keyboard.press("Shift+Tab")
  await expect(tools.getByRole("combobox")).toBeFocused()
  await expect(
    page.getByRole("tooltip", { name: s.mic, exact: true })
  ).toBeVisible()
})

test("one composer switches mic modes and toggles the transcript without reconnecting", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  await tapOrb(page)
  const end = page.getByRole("button", { name: v.endCall })
  await expect(end).toBeVisible()
  const toggle = page.getByRole("button", { name: v.transcript })
  await expect(toggle).toHaveAttribute("aria-expanded", "false")
  await expect(page.locator("[data-conversation-header]")).toHaveCount(0)
  await expect(
    page.locator("[data-dock-layer]").getByRole("button", { name: v.endCall })
  ).toBeVisible()
  await expect(
    page.getByRole("button", { name: v.send, exact: true })
  ).toBeHidden()
  await expect(
    page.getByRole("button", { name: v.holdToTalk, exact: true })
  ).toBeVisible()
  await page.locator("[data-call-tools] select").selectOption("open")
  await expect(
    page.getByRole("button", { name: v.mute, exact: true })
  ).toBeVisible()
  const wave = page.locator(".sf-mic-wave")
  await expect(wave).toBeVisible()
  await page.getByRole("button", { name: v.mute, exact: true }).click()
  await expect(wave).toHaveCount(0)
  await page.getByRole("button", { name: v.unmute, exact: true }).click()
  await expect(
    page.getByRole("status").filter({ hasText: v.activity.listening }).first()
  ).toBeVisible()
  await page.getByRole("button", { name: s.type, exact: true }).click()
  await expect(
    page.getByRole("button", { name: v.unmute, exact: true })
  ).toBeVisible()
  const editor = page.getByLabel(v.message)
  await editor.fill("Sales")
  await editor.press("ControlOrMeta+a")
  await page.getByRole("button", { name: "Toggle formatting" }).click()
  await page.getByRole("button", { name: "Bold", exact: true }).click()
  await expect(editor.locator("strong")).toHaveText("Sales")
  await page.getByRole("button", { name: s.hideTyping }).click()
  agent.say("A spoken answer")
  await expect(page.locator("[data-call-view]")).toBeVisible()
  await expect(page.getByRole("log")).toHaveCount(0)
  await expect(
    page.getByRole("button", { name: v.send, exact: true })
  ).toBeHidden()
  await toggle.press("Enter")
  await expect(page.getByRole("log")).toContainText("A spoken answer")
  await page.getByRole("button", { name: s.type, exact: true }).click()
  await expect(editor.locator("strong")).toHaveText("Sales")
  await expect(editor).toBeFocused()
  await toggle.press("Space")
  await expect(page.getByRole("log")).toHaveCount(0)
  await expect(end).toBeVisible()
  expect(agent.connections).toBe(1)
  await end.click()
  await expect(toggle).toBeHidden()
})

test("voice leaves room for typing on a short phone", async ({ page }) => {
  await fakeAgent(page)
  await page.goto("/")
  await tapOrb(page)
  await expect(page.getByRole("button", { name: v.endCall })).toBeVisible()
  await page.getByRole("button", { name: s.type, exact: true }).click()
  for (const [width, height] of [
    [640, 375],
    [320, 568],
    [375, 380],
  ] as const) {
    await page.setViewportSize({ width, height })
    const box = page.getByLabel(v.message)
    await expect
      .poll(async () => (await box.boundingBox())?.width ?? 0)
      .toBeGreaterThan(100)
    await expect(page.locator("[data-call-tools] select")).toBeInViewport({
      ratio: 0.99,
    })
    for (const name of [v.send, v.holdToTalk, v.endCall]) {
      await expect(
        page.getByRole("button", { name, exact: true })
      ).toBeInViewport({ ratio: 0.99 })
    }
  }
})

test("voice-first home lets the user choose a mic mode and review a proposal without opening chat", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  await expect(page.getByLabel(v.message)).toBeHidden()
  await page.getByRole("combobox", { name: s.mic }).selectOption("open")
  expect(await page.evaluate(() => Reflect.get(window, "micRequests"))).toBe(0)
  await page.getByRole("button", { name: s.talkSayla }).click()
  await expect(
    page.getByRole("button", { name: v.mute, exact: true })
  ).toBeVisible()
  await expect(page.locator("[data-pill]").first()).toBeVisible()
  agent.say("Would you like to create an order?")
  await expect(page.locator("[data-call-view]")).toContainText(
    "Would you like to create an order?"
  )
  agent.call("orders_create", { body: { reference: "Flow e2e order" } })
  const review = page.locator("[data-inline-task]:not(:empty)")
  await expect(review).toContainText("Flow e2e order")
  await expect(review.getByRole("button", { name: v.approve })).toBeInViewport()
  await expect(page.getByRole("log")).toHaveCount(0)
  await expect(page.getByLabel(v.message)).toBeHidden()
  await review.getByRole("button", { name: v.approve }).click()
  await expect(review.getByRole("button", { name: v.approve })).toHaveCount(0)
  await expect(page.locator("[data-pill]").first()).toBeVisible()
  expect(agent.connections).toBe(1)
})
