// The voice probe's own driving steps (packages/e2e/voice-probe/drive.ts) against Flow, SIMULATED voice:
// mock upstream behind Flow's real proxy + a fake ElevenLabs socket. The real probe needs provider
// credit and never runs in CI; this proves its selectors, write guard and tool recording still fit Flow.
import type { Request } from "@playwright/test"

import {
  alerts,
  finishTurn,
  guardWrites,
  messageBox,
  recordTools,
  startTyping,
  transcript,
  type ProbeState,
  type ToolCall,
} from "../../voice-probe/drive"
import { expect, test } from "./storefront-api"
import { fakeAgent, watch } from "./voice"

test.beforeEach(({ api }) => void api)

test("the voice probe drives Flow's assistant: reads are recorded, reviews cancelled, nothing approved", async ({ page }) => {
  test.setTimeout(90_000)
  const attempts: string[] = []
  const calls: ToolCall[] = []
  const inflight = new Set<Request>()
  const state: ProbeState = { reviews: 0, thinking: new Set(), hold: false, held: false, cancelFailures: 0 }
  await guardWrites(page, attempts)
  recordTools(page, calls, inflight)
  const confirms = watch(page, "confirm")
  await fakeAgent(page, (text, agent) => {
    if (text.startsWith("Which orders")) {
      agent.call("orders_list", {})
      void expect.poll(() => agent.results()).toBe(1).then(() => agent.say("You have 2 open orders."))
    } else agent.call("orders_create", { body: { reference: "Probe order" } })
  })

  await page.goto("/")
  expect(await startTyping(page)).toBe(true)
  const box = messageBox(page)
  const turns: string[] = []
  for (const line of ["Which orders are open?", "Create an order for Neema Shop"]) {
    const before = (await transcript(page)).length
    await box.fill(line)
    await box.press("Enter")
    turns.push(await finishTurn(page, before, inflight, state))
  }

  expect(turns).toEqual(["answered", "answered"])
  expect(calls.map((c) => [c.operationId, c.http, c.status])).toEqual([
    ["orders_list", 200, "completed"],
    ["orders_create", 200, "requires_confirmation"],
  ])
  expect(state.reviews).toBe(1)
  expect(state.cancelFailures).toBe(0)
  expect(attempts).toEqual([])
  expect(await alerts(page)).toEqual([])
  expect(confirms.map((c) => (c.body as { decision?: string }).decision)).toEqual(["cancel"])
  // The screen-reader role prefix is dropped, and each line is read once.
  const rows = await transcript(page)
  expect(rows.filter((r) => r.role === "user").map((r) => r.text)).toEqual([
    "Which orders are open?",
    "Create an order for Neema Shop",
  ])
  expect(rows.filter((r) => r.role === "agent").map((r) => r.text)).toContain("You have 2 open orders.")
})
