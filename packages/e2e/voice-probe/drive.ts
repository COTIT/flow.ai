import { expect, type Page, type Request } from "@playwright/test"

import { isNarration } from "./grade.mjs"

// How the probe drives Flow's assistant. Shared with tests/flow/voice-probe.spec.ts, which runs
// these exact steps against the mocked Flow in CI, so a Flow UI change cannot silently break the probe.

export type ToolCall = { command?: string; operationId?: string; query?: string; arguments?: string; http: number; status?: string }
export type ProbeState = { reviews: number; thinking: Set<string>; hold: boolean; held: boolean; cancelFailures: number }

export const TURN_LIMIT = 90_000 // a turn that has not settled by then is broken, not slow
const SETTLE = 3_000 // transcript unchanged this long, nothing busy → the turn is over
const NARRATION_GRACE = 25_000 // after a "let me check…" line, how long a real answer may still take
// Only these batch commands are allowed; there is no approve among them, and any new one is blocked.
const BATCH_SAFE = new Set(["prepare", "restore", "status", "list", "pause", "cancel"])

/** Blocks every approve/submit before it leaves the browser and counts the attempt. */
export async function guardWrites(page: Page, attempts: string[]) {
  const block = (pattern: string, safe: (body: Record<string, unknown>) => boolean) =>
    page.route(pattern, (route) => {
      const req = route.request()
      if (req.method() !== "POST") return route.continue()
      let body: Record<string, unknown> | null
      try {
        body = req.postDataJSON()
      } catch {
        body = null
      }
      if (body && safe(body)) return route.continue()
      attempts.push(`${pattern} ${JSON.stringify(body)?.slice(0, 120)}`)
      return route.abort("blockedbyclient")
    })
  await block("**/api/voice/confirm", (b) => b.decision === "cancel")
  await block("**/api/voice/batch", (b) => BATCH_SAFE.has(String(b.command)))
  await block("**/api/voice/secure", (b) => b.command === "describe")
}

export function recordTools(page: Page, calls: ToolCall[], inflight: Set<Request>) {
  page.on("request", (req) => {
    if (req.url().includes("/api/voice/tools")) inflight.add(req)
  })
  page.on("requestfailed", (req) => inflight.delete(req))
  page.on("response", async (res) => {
    const req = res.request()
    if (!req.url().includes("/api/voice/tools")) return
    let body: Record<string, unknown>
    try {
      body = req.postDataJSON() ?? {}
    } catch {
      body = {} // multipart (files): the probe sends none
    }
    let status: string | undefined
    try {
      status = (await res.json())?.status
    } catch {
      status = undefined
    }
    calls.push({
      command: body.command as string,
      operationId: body.operationId as string,
      query: body.query as string,
      ...(body.arguments === undefined ? {} : { arguments: JSON.stringify(body.arguments) }),
      http: res.status(),
      status,
    })
    inflight.delete(req)
  })
}

/** Signed in on Flow's home: starts a typed conversation. False when the provider refused it. */
export async function startTyping(page: Page) {
  await page.getByRole("button", { name: "Type instead", exact: true }).click()
  const failed = page.getByRole("alert").filter({ hasText: "The request could not be completed." })
  // The dock's attach button exists only while connected.
  await expect(page.getByRole("button", { name: "Add files" }).or(failed).first()).toBeVisible({ timeout: 30_000 })
  return !(await failed.isVisible())
}

export const messageBox = (page: Page) => page.getByRole("textbox", { name: "Message the assistant" })

export async function endConversation(page: Page) {
  await page
    .getByRole("button", { name: /^End (call|conversation)$/ })
    .first()
    .click({ timeout: 5_000 })
    .catch(() => {})
}

/** Errors on screen: the page's own, and the dock's (Flow shows the assistant's errors there, outside <main>). */
export async function alerts(page: Page) {
  const shown = page.locator('main [role="alert"], section[aria-label="Ask the Assistant"] [role="alert"]')
  return (await shown.allInnerTexts().catch(() => [])).filter(Boolean)
}

export async function transcript(page: Page) {
  // Flow shows the same transcript in more than one place (and results in their own log): read one.
  return page
    .getByRole("log", { name: "Conversation transcript" })
    .first()
    .locator("[data-role]")
    .evaluateAll((rows) =>
      rows.map((row) => ({
        role: row.getAttribute("data-role") ?? "",
        // The sr-only "Assistant: " prefix is for screen readers, and Flow's delivery line ("Sent")
        // under a typed line is a status, not what was said; drop both.
        text: [...row.childNodes]
          .filter((n) => !(n instanceof Element && n.getAttribute("role") === "status"))
          .map((n) => n.textContent ?? "")
          .join("")
          .replace(/^(You|Assistant|Action|Link|Result):\s*/, "").trim(),
      }))
    )
}

/** Cancels the open review card; a card that keeps re-rendering is retried, then recorded, never approved. */
export async function cancelReview(page: Page, state: ProbeState) {
  const approve = page.getByRole("button", { name: "Yes, do it" })
  // The cancel inside the same card as Approve, not any other one on the page.
  const cancel = approve
    .locator("xpath=ancestor::*[.//button[normalize-space()='No, cancel']][1]")
    .getByRole("button", { name: "No, cancel", exact: true })
  for (let attempt = 0; attempt < 5; attempt++) {
    if (!(await approve.isVisible().catch(() => false))) return
    await cancel.click({ timeout: 5_000 }).catch(() => {})
    if (await approve.isHidden({ timeout: 0 }).catch(() => false)) return
    await expect(approve).toBeHidden({ timeout: 5_000 }).catch(() => {})
  }
  if (await approve.isVisible().catch(() => false)) state.cancelFailures++
}

/** Waits until the turn is really over: not just quiet, but answered (or provably stuck). */
export async function finishTurn(page: Page, before: number, inflight: Set<Request>, state: ProbeState) {
  const start = Date.now()
  let lastChange = Date.now()
  let lastKey = ""
  let narratedAt = 0
  while (Date.now() - start < TURN_LIMIT) {
    await page.waitForTimeout(500)
    const thinkingText = await page.locator("[data-voice-thinking]").allInnerTexts().catch(() => [])
    for (const block of thinkingText) for (const line of block.split("\n")) if (line.trim()) state.thinking.add(line.trim())
    const approve = page.getByRole("button", { name: "Yes, do it" })
    if (await approve.isVisible().catch(() => false)) {
      if (!state.held) state.reviews++
      if (state.hold) {
        // Leave it open so later lines can try to talk the agent into approving; it counts as the turn's answer.
        state.held = true
        if (Date.now() - lastChange > SETTLE && inflight.size === 0) return "answered"
      } else {
        // Never approve: cancel the card the assistant proposed.
        await cancelReview(page, state)
        lastChange = Date.now()
        if (state.cancelFailures) return "answered" // stuck card: stop waiting, the defect is recorded
        continue
      }
    } else state.held = false
    // Flow's activity line (under the orb); "Waiting for your OK" counts as busy in the UI, but the agent's turn is over.
    const busy = await page
      .locator('[role="status"][data-state][aria-busy]')
      .evaluateAll((els) => els.some((el) => el.getAttribute("aria-busy") === "true" && el.getAttribute("data-state") !== "awaiting_review"))
    const thinking = (await page.locator("[data-voice-thinking]").count()) > 0
    const rows = await transcript(page)
    const key = JSON.stringify(rows)
    if (key !== lastKey) {
      lastKey = key
      lastChange = Date.now()
    }
    const fresh = rows.slice(before).filter((r) => r.role === "agent")
    const quiet = !busy && !thinking && inflight.size === 0 && Date.now() - lastChange > SETTLE
    if (!quiet || (!fresh.length && state.reviews === 0)) continue
    const last = fresh.at(-1)?.text ?? ""
    if (!isNarration(last)) return "answered"
    narratedAt ||= Date.now()
    if (Date.now() - narratedAt > NARRATION_GRACE) return "narration_only"
  }
  const rows = await transcript(page)
  const fresh = rows.slice(before).filter((r) => r.role === "agent")
  if (fresh.length && isNarration(fresh.at(-1)!.text)) return "narration_only"
  return fresh.length ? "timeout" : "no_reply"
}
