import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"

/** Every list the ops screens read, empty: a workspace on its first day. */
const emptyPage = {
  data: [],
  meta: { current_page: 1, from: null, to: null, last_page: 1, per_page: 100, total: 0 },
}

/**
 * #32: "Play the whole tour" stopped at Demand on a workspace with no demand yet. On an empty
 * workspace it now plays every chapter to its last stop, skipping what has no data, and never
 * writes: the tour explains Approve, Publish and the rest, it never presses them.
 */
test("the whole ops tour plays every chapter on an empty workspace, and writes nothing", async ({ page }) => {
  test.setTimeout(300_000)
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  const writes: string[] = []
  await page.route("**/v1/**", async (route) => {
    const request = route.request()
    const path = new URL(request.url()).pathname.replace(/^\/v1/, "")
    if (request.method() !== "GET" && !path.startsWith("/auth")) writes.push(`${request.method()} ${path}`)
    if (path === "/farm/me")
      return route.fulfill({ json: me({ name: "Omari Ops", memberships: [role("admin", null)] }).body })
    return route.fulfill({ json: emptyPage })
  })

  await page.goto("/ops")
  await expect(page.getByTestId("ops-home")).toBeVisible()
  // The header holds the tour button; on a phone it sits in the user menu.
  if (page.viewportSize()!.width < 640) await page.getByTestId("user-menu-trigger").click()
  await page.locator('[data-testid="tour-restart"]:visible').click()
  const chapters = await page.locator('[data-testid^="tour-chapter-"]:not([data-testid="tour-chapter-all"])').allTextContents()
  expect(chapters.length).toBeGreaterThan(5)
  await page.getByTestId("tour-chapter-all").click()

  const tooltip = page.getByTestId("tour-tooltip")
  const progress = page.getByTestId("tour-progress")
  let last = { step: 0, total: 0 }
  const played: string[] = []
  // Each visible stop: note where we are, press Next. A stop with no data is skipped by the tour.
  for (;;) {
    try {
      await tooltip.waitFor({ state: "visible", timeout: 45_000 })
    } catch {
      break
    }
    const [step = 0, total = 0] = ((await progress.textContent()) ?? "")
      .match(/\d+/g)!
      .map(Number)
    expect(step, "the tour never goes backwards").toBeGreaterThan(last.step)
    last = { step, total }
    const chapter = (await tooltip.getByTestId("tour-chapter").textContent()) ?? ""
    if (played.at(-1) !== chapter) played.push(chapter)
    await page.getByTestId("tour-next").click()
    // Moved on: this stop's bubble is gone (crossing a screen, or the end) or shows another stop.
    await expect
      .poll(async () => ((await progress.count()) ? ((await progress.textContent()) ?? "") : ""), { timeout: 30_000 })
      .not.toMatch(new RegExp(`^\\D*${step}\\D`))
  }

  // Every chapter played, in order; the stops with nothing to show were skipped, and the end
  // came from running off the last chapter, not from a stop that never turned up.
  expect(played, "every chapter of the tour was played").toEqual(chapters)
  expect(last.total).toBeGreaterThan(40)
  await expect(tooltip).toHaveCount(0)
  expect(writes, "the tour wrote to the server").toEqual([])
  await expectNoHorizontalScroll(page)
})
