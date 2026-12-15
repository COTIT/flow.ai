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

test("voice keeps the orb and call controls until the listener opens the transcript", async ({
  page,
}) => {
  const agent = await fakeAgent(page)
  await page.goto("/")
  await tapOrb(page)
  const end = page.getByRole("button", { name: v.endCall })
  await expect(end).toBeVisible()
  const toggle = page.getByRole("button", { name: v.transcript })
  await expect(toggle).toHaveAttribute("aria-expanded", "false")
  await expect(
    page.getByRole("button", { name: v.holdToTalk, exact: true })
  ).toBeVisible()
  await page.getByRole("button", { name: v.openMic }).click()
  await expect(
    page.getByRole("button", { name: v.mute, exact: true })
  ).toBeVisible()
  await page.getByRole("button", { name: v.mute, exact: true }).click()
  await page.getByRole("button", { name: v.unmute, exact: true }).click()
  await expect(
    page.getByRole("status").filter({ hasText: v.activity.listening }).first()
  ).toBeVisible()
  agent.say("A spoken answer")
  await expect(page.locator("[data-call-view]")).toBeVisible()
  await expect(page.getByRole("log")).toHaveCount(0)
  await expect(
    page.getByRole("button", { name: v.send, exact: true })
  ).toBeHidden()
  await toggle.press("Enter")
  await expect(page.getByRole("log")).toContainText("A spoken answer")
  await toggle.press("Space")
  await expect(page.getByRole("log")).toHaveCount(0)
  await expect(end).toBeVisible()
  expect(agent.connections).toBe(1)
  await end.click()
  await expect(toggle).toBeHidden()
})
