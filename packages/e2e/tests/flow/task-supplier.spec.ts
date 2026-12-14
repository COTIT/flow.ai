import { expect, test, designs } from "./storefront-api"
import { backToCard, k, scene, taskLine } from "./task"
import { fakeAgent, startText, v } from "./voice"
import { openNavigation } from "./shell"

// SIMULATED voice and batch answers (Office's batch shapes). The price sheet itself is not
// uploaded here (attachments have their own spec): the batch is the review Office would build.

const steps = (done: number, total = 21) =>
  Array.from({ length: total }, (_, i) => ({
    status: i < done ? "completed" : "not_started",
    data: {
      actionId: `a-${i}`,
      operation: "products_update",
      summary: `Price ${i}`,
    },
  }))
const paused = {
  status: "partial",
  data: {
    kind: "batch",
    batchId: "b-1",
    state: "paused",
    nextIndex: 8,
    recoverable: false,
    steps: steps(8),
  },
}

test("C: supplier prices: 21 matched, 3 exceptions kept out; leave and return; pause; the rest needs a new review", async ({
  page,
  api,
}) => {
  designs(api)
  const agent = await fakeAgent(page)
  const batch: Record<string, unknown>[] = []
  const confirms: Record<string, unknown>[] = []
  let release: () => void = () => {}
  const paid = new Promise<void>((resolve) => (release = resolve))
  await page.route("**/api/voice/batch", async (route) => {
    const body = route.request().postDataJSON() as Record<string, unknown>
    batch.push(body)
    if (body.command === "prepare")
      return route.fulfill({
        json: {
          status: "requires_confirmation",
          data: { batchId: "b-1" },
          review: {
            ticket: "batch-21",
            kind: "batch",
            batchId: "b-1",
            summary: "Update 21 supplier purchase prices",
            confirmationCode: "246810",
            confirmationPhrase: "Confirm batch 246810",
            details: {
              notIncluded: [
                { line: 4, text: "Raw Honey 2kg", reason: "not_found" },
                { line: 9, text: "Beeswax", reason: "ambiguous" },
                { line: 17, text: "Tea Organic", reason: "unclear_precision" },
              ],
            },
            steps: steps(0).map((s) => ({
              actionId: s.data.actionId,
              operationId: "products_update",
              summary: s.data.summary,
              details: s.data.actionId === "a-0" ? {
                record: { type: "products", label: "Honey 500g" },
                current: { changes: [{ field: "price", before: "2.00", after: "3.50" }] },
                impact: { orders: 2 },
              } : {},
            })),
            expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
          },
        },
      })
    // The provider polls status every second while a run is busy; a slow device can poll once.
    if (body.command === "status")
      return route.fulfill({
        json: {
          status: "partial",
          data: {
            kind: "batch",
            batchId: "b-1",
            state: "running",
            nextIndex: 4,
            recoverable: false,
            steps: steps(4),
          },
        },
      })
    if (body.command === "pause") {
      release()
      return route.fulfill({ json: paused })
    }
    return route.fallback()
  })
  await page.route("**/api/voice/confirm", async (route) => {
    confirms.push(route.request().postDataJSON() as Record<string, unknown>)
    await paid // the run is still going when Pause is pressed
    return route.fulfill({ json: paused })
  })

  await page.goto("/")
  await startText(page)
  agent.call("assistant_batch_prepare", { calls: [{}, {}] })
  const summary = page.locator("[data-batch]")
  await expect(summary).toContainText("21 changes matched")
  await expect(summary).toContainText("3 exceptions not included")
  await expect(page.locator("#flow-review-title")).toContainText(v.reviewPlan)
  const headings = scene(page).locator("h4")
  await expect(headings).toHaveCount(21)
  await expect(headings.last()).toContainText("21.")
  await expect(scene(page).locator("del")).toHaveText("was 2.00")
  await expect(scene(page).locator("ins")).toHaveText("now 3.50")
  await expect(scene(page)).toContainText(v.results.impactTitle)
  await expect(scene(page)).toContainText("Raw Honey 2kg")
  await expect(scene(page).getByRole("button", { name: v.requestChanges })).toBeEnabled()

  // Leave for another scene: the task stays reachable and waits; nothing runs.
  const menu = await openNavigation(page)
  await menu.getByRole("link", { name: "Storefront", exact: true }).click()
  await expect(page).toHaveURL(/\/storefront$/)
  await expect(await taskLine(page)).toHaveAttribute(
    "data-task-state",
    "needs_approval"
  )
  await backToCard(page)
  await expect(page).toHaveURL(/\/storefront$/)
  await expect(summary).toContainText("21 changes matched")
  expect(confirms).toHaveLength(0)

  // Approve, then pause while it runs: done steps stay done, the rest does not run.
  await scene(page).getByRole("button", { name: v.implementPlan }).click()
  await scene(page).getByRole("button", { name: k.pause }).click()
  await expect(summary).toHaveAttribute("data-batch", "paused")
  await expect(summary).toContainText(
    "8 updated · 0 failed · 13 not run · 0 need checking"
  )
  await expect(page.getByText(/24 (updated|changes)/)).toHaveCount(0)
  expect(batch.map((b) => b.command).filter((c) => c !== "status")).toEqual([
    "prepare",
    "pause",
  ])

  // Continue asks Sayla for a NEW review of what did not run; nothing resumes by itself.
  await summary.getByRole("button", { name: k.batch.continue }).click()
  await expect
    .poll(() =>
      agent.sent.some(
        (e) =>
          e.type === "user_message" &&
          e.text === "Prepare a new review for the 13 changes that did not run."
      )
    )
    .toBe(true)
  expect(confirms).toHaveLength(1)
  expect(agent.connections).toBe(1)
})
