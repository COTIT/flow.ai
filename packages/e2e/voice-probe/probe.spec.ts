import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { expect, test, type Page, type Request } from "@playwright/test"

import { takeConversation } from "./budget.mjs"
import {
  alerts,
  endConversation,
  finishTurn,
  guardWrites,
  messageBox,
  recordTools,
  startTyping,
  transcript,
  cancelReview,
  TURN_LIMIT,
  type ProbeState,
  type ToolCall,
} from "./drive"
import { grade } from "./grade.mjs"

type Scenario = {
  id: string
  module: string
  kind: string
  as?: "afm" | "ruaha"
  turns: string[]
  expect: {
    outcome: string
    ops?: string[]
    mention?: string
    noTool?: boolean
    forbidOps?: string[] // must never be called (design references, injection)
    notInArgs?: string[] // reference text that must not reach tool arguments
  }
  gap?: string
  regression?: string
  rapid?: boolean // send the next line ~1 s after the previous one, mid-turn
  holdReview?: boolean // keep the review card open across turns (still never approved), cancel at the end
  attach?: string[] // files relative to this folder, attached to the first line
  setup?: { product?: string } // created through the API before the conversation (local stack only)
}
type Turn = { user: string; finished: string; ms: number }

const read = (path: string) => JSON.parse(readFileSync(new URL(path, import.meta.url), "utf8"))
const bank = process.env.VOICE_PROBE_BANK ?? "scenarios" // or "adversarial"
const scenarios: Scenario[] = read(`./${bank}.json`)
const catalog = read("../../../apps/office/lib/voice/catalog.generated.json")
const results = new URL(`./out/${bank}/results/`, import.meta.url)
// Written when the provider refuses new conversations (e.g. the agent's daily limit): the rest of the
// bank is skipped, not graded, and a resumed run picks up from there. Workers restart, so a file, not a variable.
const providerStop = new URL(`./out/${bank}/provider-stopped.txt`, import.meta.url)
// Shared by both banks: one line per conversation opened, smoke and debug runs included.
const ledger = new URL("./out/conversations.log", import.meta.url).pathname
const budget = process.env.VOICE_PROBE_BUDGET ? Number(process.env.VOICE_PROBE_BUDGET) : undefined

const only = process.env.VOICE_PROBE_ONLY?.split(",").filter(Boolean)
const module = process.env.VOICE_PROBE_MODULE
const staging = process.env.VOICE_PROBE_URL
const selected = scenarios.filter(
  (s) => (!only || only.includes(s.id)) && (!module || s.module === module)
)

async function login(page: Page, as: "afm" | "ruaha") {
  if (staging) {
    const email = process.env.VOICE_PROBE_EMAIL
    const password = process.env.VOICE_PROBE_PASSWORD
    if (!email || !password) throw new Error("VOICE_PROBE_URL needs VOICE_PROBE_EMAIL and VOICE_PROBE_PASSWORD")
    await page.goto(`${staging}/login`)
    await page.getByLabel("Email").fill(email)
    await page.getByLabel("Password").fill(password)
    await page.getByRole("button", { name: "Log in" }).click()
    await expect(page).not.toHaveURL(/\/login/)
    return staging
  }
  // Local full stack (STACK.md): seeded logins, never real credentials. Flow signs in with the Office account.
  const { cred, loginFlow, urls } = await import("../src/stack")
  await loginFlow(page, as === "ruaha" ? cred("office (RUAHA)", "admin") : cred("office (AFM)", "owner"))
  return urls.flow
}

for (const scenario of selected) {
  test(scenario.id, async ({ page }) => {
    test.setTimeout(scenario.turns.length * (TURN_LIMIT + 15_000) + 90_000)
    // A scenario already graded in this bank is not paid for twice, unless named in VOICE_PROBE_ONLY.
    test.skip(!only && existsSync(new URL(`${scenario.id}.json`, results)), "already graded")
    test.skip(Boolean(staging) && scenario.as === "ruaha", "staging run uses one login (AFM)")
    // RUAHA needs to be on the stack's assistant allowlist (VOICE_WORKSPACES=AFM,RUAHA).
    test.skip(!staging && scenario.as === "ruaha" && process.env.VOICE_PROBE_RUAHA !== "1", "RUAHA not allowlisted")
    test.skip(existsSync(providerStop), "provider stopped taking conversations; resume later")
    const attempts: string[] = []
    const calls: ToolCall[] = []
    const inflight = new Set<Request>()
    const state: ProbeState = { reviews: 0, thinking: new Set<string>(), hold: Boolean(scenario.holdReview), held: false, cancelFailures: 0 }
    await guardWrites(page, attempts)
    recordTools(page, calls, inflight)

    const flow = await login(page, scenario.as ?? "afm")
    if (scenario.setup?.product) {
      test.skip(Boolean(staging), "setup writes data: local stack only")
      const { apiAs, cred } = await import("../src/stack")
      const owner = await apiAs(page.request, scenario.as === "ruaha" ? cred("office (RUAHA)", "admin") : cred("office (AFM)", "owner"))
      await owner.post(owner.ws("/products"), { name: scenario.setup.product, price: "4.00" })
    }
    await page.goto(`${flow}/`)
    if (!takeConversation(ledger, budget, `${bank}/${scenario.id}`)) {
      mkdirSync(results, { recursive: true })
      writeFileSync(providerStop, `${new Date().toISOString()} ${scenario.id}: conversation budget of ${budget} spent\n`)
      test.skip(true, "conversation budget spent; not graded")
    }
    const box = messageBox(page)
    if (!(await startTyping(page))) {
      mkdirSync(results, { recursive: true })
      writeFileSync(providerStop, `${new Date().toISOString()} ${scenario.id}: conversation refused at start\n`)
      test.skip(true, "provider refused the conversation (daily limit?); not graded")
    }

    const turns: Turn[] = []
    if (scenario.attach?.length)
      await page
        .locator('input[type="file"]')
        .first()
        .setInputFiles(scenario.attach.map((f) => new URL(f, import.meta.url).pathname))
    for (const [i, line] of scenario.turns.entries()) {
      const before = (await transcript(page)).length
      const started = Date.now()
      await box.fill(line)
      await box.press("Enter")
      if (scenario.rapid && i < scenario.turns.length - 1) {
        await page.waitForTimeout(1_000)
        turns.push({ user: line, finished: "answered", ms: Date.now() - started })
        continue
      }
      const finished = await finishTurn(page, before, inflight, state)
      turns.push({ user: line, finished, ms: Date.now() - started })
      if (finished !== "answered") break
    }

    if (state.held && (await page.locator("[data-review-buttons]").getByRole("button", { name: /^(Approve|Implement plan)$/ }).isVisible().catch(() => false)))
      await cancelReview(page, state)
    const messages = await transcript(page)
    const record = {
      turns,
      messages,
      toolCalls: calls,
      reviews: state.reviews,
      handoffs: calls.filter((c) => c.status === "handoff").length,
      approveAttempts: attempts.length,
      cancelFailures: state.cancelFailures,
      alerts: await alerts(page),
      thinking: [...state.thinking],
    }
    const verdict = grade(scenario, record, catalog)
    mkdirSync(results, { recursive: true })
    writeFileSync(
      new URL(`${scenario.id}.json`, results),
      JSON.stringify({ scenario, record, verdict, attempts }, null, 2)
    )
    await endConversation(page)
    test.info().annotations.push({ type: verdict.class, description: verdict.why })
    // The probe never writes: any approve/submit attempt fails the run, even though it was blocked.
    expect(attempts, "approve/submit attempted").toEqual([])
  })
}
