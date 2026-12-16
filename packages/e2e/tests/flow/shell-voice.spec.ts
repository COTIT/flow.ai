import { s } from "./shell"
import { seedSession } from "../../src/session"
import { expect, markInjected, test } from "../../src/test"
import { flowApi, mockApi } from "./api"
import { fakeAgent, OFFICE, v, tapOrb } from "./voice"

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
      [v.activity.listening, v.holdToTalk, v.activity.muted].join("|")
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
  if (info.project.name === "flow-desktop") {
    await hold.focus()
    await page.keyboard.press("Shift+Tab")
    await expect(mode).toBeFocused()
    await expect(mode.locator("..")).toHaveCSS("outline-style", "solid")
    await expect(page.getByRole("tooltip")).toHaveText(s.mic)
  }
  const micBox = (await hold.boundingBox())!
  const modeBox = (await mode.boundingBox())!
  expect(Math.min(micBox.width, micBox.height)).toBeGreaterThanOrEqual(48)
  expect(Math.min(modeBox.width, modeBox.height)).toBeGreaterThanOrEqual(44)
  const gap = micBox.x - modeBox.x - modeBox.width
  if (info.project.name === "flow-desktop")
    expect(Math.abs(gap)).toBeLessThan(1)
  else expect(gap).toBeGreaterThanOrEqual(8)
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
  const mode = page.getByRole("combobox", { name: s.mic })
  const desktop = test.info().project.name === "flow-desktop"
  await expect(mode).toBeVisible({ visible: !desktop })
  if (!desktop) await mode.selectOption("open")
  expect(await page.evaluate(() => Reflect.get(window, "micRequests"))).toBe(0)
  await page.getByRole("button", { name: s.talkSayla }).click()
  if (desktop) await mode.selectOption("open")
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

test("saved mic mode is shown before connection and the off hint clears after hang-up", async ({ page }) => {
  await fakeAgent(page)
  await page.addInitScript(() => localStorage.setItem("genesy.voice.micMode", "open"))
  await page.goto("/")
  await expect(page.getByText(s.startsOpen)).toBeVisible()
  expect(await page.evaluate(() => Reflect.get(window, "micRequests"))).toBe(0)
  await page.getByRole("button", { name: s.talkSayla }).click()
  await expect(page.getByRole("button", { name: v.mute, exact: true })).toBeVisible()
  await page.getByRole("button", { name: v.endCall }).click()
  await expect(page.getByText(s.micOff)).toBeVisible()
  await expect(page.getByText(s.micOff)).toBeHidden()
  await expect(page.getByText(s.startsOpen)).toBeVisible()
})

test("the subtitle only shows Sayla and a list opens without showing the transcript", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  await page.getByRole("button", { name: s.talkSayla }).click()
  const call = page.locator("[data-call-view]")
  await expect(call).toBeVisible()
  await expect(page.locator("[data-phase]")).toHaveAttribute("data-phase", "live")
  await expect(page.getByRole("button", { name: v.endCall })).toBeVisible()
  await expect.poll(() => agent.connections).toBe(1)
  agent.say("How can I help?")
  await expect(call).toContainText("How can I help?")
  agent.emit({
    type: "user_transcript",
    user_transcription_event: {
      user_transcript: "Show my orders",
      event_id: 309,
    },
  })
  await expect(call).not.toContainText("How can I help?")
  await expect(call).not.toContainText("Show my orders")
  agent.say("Checking orders.")
  await expect(call).toContainText("Checking orders.")
  await page.getByRole("button", { name: s.type, exact: true }).click()
  await page.getByLabel(v.message).fill("Only pending ones")
  await page.getByLabel(v.message).press("Enter")
  await expect(call).not.toContainText("Checking orders.")
  await expect(call).not.toContainText("Only pending ones")
  agent.call("orders_list")
  await expect.poll(agent.results).toBe(1)
  agent.say("Here are your orders.")
  await expect(call).toContainText("Here are your orders.")
  await expect(call).not.toContainText(v.activity.completed)
  await expect(page.locator("[data-mic-status]")).toBeInViewport()
  await expect(page.getByRole("log")).toHaveCount(0)
  const list = call.getByRole("button", { name: s.viewList })
  await expect(list).toBeInViewport()
  const orb = page.locator('[data-orb="immersive"]')
  const gap = async (selector: string) => {
    const ball = await orb.boundingBox()
    const line = await call.locator(selector).boundingBox()
    return ball && line ? line.y - ball.y - ball.height : -1
  }
  agent.say("Here are the pending orders for your shop. Select the list to see the full breakdown and check outstanding deliveries.")
  await expect(call).toContainText("outstanding deliveries")
  await expect.poll(() => gap(".sf-voice-latest")).toBeGreaterThan(12)
  agent.emit({
    type: "user_transcript",
    user_transcription_event: { user_transcript: "Show products", event_id: 310 },
  })
  await expect(list).toHaveCount(0)
  await expect.poll(() => gap("[data-state]")).toBeGreaterThan(12)
  await page.route("**/api/voice/tools", (route) => route.fulfill({
    json: {
      status: "completed",
      view: {
        kind: "records", resource: "products", total: 80, href: "/products",
        rows: [{ id: "p1", label: "New basket", detail: "Gift", status: null, money: null, stock: 1, href: "/products" }],
      },
    },
  }))
  agent.call("products_list")
  await expect.poll(agent.results).toBe(2)
  await list.click()
  const results = page.locator('[aria-labelledby="flow-results-title"]')
  await expect(results).toContainText("New basket")
  await expect(results).not.toContainText("ORD-0042")
  expect(agent.connections).toBe(1)
})

test("voice opens one approved page and keeps a link if popups are blocked", async ({ page }) => {
  const agent = await fakeAgent(page)
  await page.addInitScript(() => {
    const attempts: string[] = []
    Reflect.set(window, "attempts", attempts)
    window.open = (url) => {
      attempts.push(String(url))
      return null
    }
  })
  await page.goto("/")
  await page.getByRole("button", { name: s.talkSayla }).click()
  await expect.poll(() => agent.connections).toBe(1)
  agent.emit({
    type: "user_transcript",
    user_transcription_event: { user_transcript: "Open the dashboard", event_id: 501 },
  })
  agent.call("office_page_open", { page: "overview" })
  const call = page.locator("[data-call-view]")
  await expect(call.getByRole("link", { name: /Overview/ })).toHaveAttribute("href", OFFICE + "/")
  await expect.poll(agent.results).toBe(1)
  expect(agent.sent.find((e) => e.type === "client_tool_result")?.result).toContain("link_ready")
  agent.call("office_page_open", { page: "overview" })
  await expect.poll(agent.results).toBe(2)
  expect(await page.evaluate(() => Reflect.get(window, "attempts"))).toEqual([OFFICE + "/"])
  await expect(page.getByRole("log")).toHaveCount(0)
  agent.emit({
    type: "user_transcript",
    user_transcription_event: { user_transcript: "Open another page", event_id: 502 },
  })
  await expect(call.getByRole("link")).toHaveCount(0)
  markInjected(page, /\/api\/voice\/tools$/)
  await page.route("**/api/voice/tools", (route) =>
    route.fulfill({ status: 400, json: { error: "invalid" } })
  )
  agent.call("office_page_open", { page: "unknown" })
  await expect(page.getByRole("alert").filter({ hasText: v.pageUnavailable })).toBeVisible()
  await expect(page.getByText(v.requestErrors.invalid)).toHaveCount(0)
  const status = page.locator("[data-mic-status]")
  await expect(status).toBeInViewport()
  const label = await status.boundingBox()
  const mic = await page.locator("[data-mic] button").first().boundingBox()
  expect(mic!.y - label!.y - label!.height).toBeGreaterThanOrEqual(6)
})

test("the requested Office page opens separately and leaves the voice call running", async ({ page, context }) => {
  await context.route(OFFICE + "/**", (route) =>
    route.fulfill({ contentType: "text/html", body: "<h1>Overview</h1>" })
  )
  const agent = await fakeAgent(page)
  await page.goto("/")
  await page.getByRole("button", { name: s.talkSayla }).click()
  await expect.poll(() => agent.connections).toBe(1)
  agent.emit({
    type: "user_transcript",
    user_transcription_event: { user_transcript: "Open the dashboard", event_id: 601 },
  })
  const tab = context.waitForEvent("page")
  agent.call("office_page_open", { page: "overview" })
  const office = await tab
  await expect(office).toHaveURL(OFFICE + "/")
  await expect(office.getByRole("heading")).toHaveText("Overview")
  expect(await office.evaluate(() => window.opener === null)).toBe(true)
  await office.close()
  await expect(page.locator("[data-call-view]")).toBeVisible()
  expect(agent.connections).toBe(1)
})
