import type { Page } from "@playwright/test"

import { seedSession } from "../../src/session"
import { expect, expectNoHorizontalScroll, test } from "../../src/test"
import { me, role } from "./api"
import {
  V, VILLAGE, W, crops, cycles, energy, farms, harvests, matches, persons, pipeline, plots, production, quality, villages,
} from "./tower.api"

/** Every list outside the Tower is empty, so optional stops must skip missing data. */
const emptyPage = {
  data: [],
  meta: { current_page: 1, from: null, to: null, last_page: 1, per_page: 100, total: 0 },
}

type Records = "no village" | "empty" | "populated"

async function playTour(page: Page, chapterId: "all" | "tower", records: Records) {
  test.setTimeout(300_000)
  await seedSession(page)
  await page.addInitScript(() => localStorage.setItem("ruaha360:tours-seen", JSON.stringify(["ops:u1"])))
  const writes: string[] = []
  const bodies: Record<string, unknown> = records === "no village" ? {} : {
    [W + "/villages"]: villages.body,
    [W + "/crops"]: crops.body,
    [V + "/energy"]: energy.body,
    [V + "/pue-pipeline"]: pipeline.body,
    [V + "/demand-matches"]: matches.body,
    [V + "/data-quality"]: quality.body,
  }
  if (records === "populated") {
    Object.assign(bodies, {
      [V + "/production"]: production.body,
      [W + "/crop-cycles"]: cycles.body,
      [W + "/harvest-reports"]: harvests.body,
      [W + "/plots"]: plots.body,
      [W + "/farms"]: farms.body,
      [W + "/persons"]: persons.body,
    })
  }
  await page.route("**/v1/**", async (route) => {
    const request = route.request()
    const path = new URL(request.url()).pathname.replace(/^\/v1/, "")
    if (request.method() !== "GET" && !path.startsWith("/auth")) writes.push(`${request.method()} ${path}`)
    if (path === "/farm/me")
      return route.fulfill({ json: me({ name: "Omari Ops", memberships: [role("admin", null)] }).body })
    return route.fulfill({ json: bodies[path] ?? emptyPage })
  })

  await page.goto("/ops")
  await expect(page.getByTestId("ops-home")).toBeVisible()
  if (page.viewportSize()!.width < 640) await page.getByTestId("user-menu-trigger").click()
  await page.locator('[data-testid="tour-restart"]:visible').click()
  const chapters = await page.locator('[data-testid^="tour-chapter-"]:not([data-testid="tour-chapter-all"])').allTextContents()
  expect(chapters.length).toBeGreaterThan(5)
  await page.getByTestId("tour-chapter-" + chapterId).click()

  const tooltip = page.getByTestId("tour-tooltip")
  const progress = page.getByTestId("tour-progress")
  const next = page.getByTestId("tour-next")
  const played: string[] = []
  const drill: string[] = []
  let previous = 0
  for (;;) {
    await tooltip.waitFor({ state: "visible", timeout: 30_000 })
    const [step = 0, total = 0] = ((await progress.innerText()).match(/\d+/g) ?? []).map(Number)
    expect(step, "the tour never goes backwards").toBeGreaterThan(previous)
    previous = step
    if (chapterId === "all") {
      const chapter = await tooltip.getByTestId("tour-chapter").textContent()
      if (chapter && played.at(-1) !== chapter) played.push(chapter)
      expect(total).toBeGreaterThan(40)
    }

    const heading = await tooltip.locator("h2").textContent()
    if (heading === "Pick a village first" && records === "no village") {
      await expect(page.getByTestId("tower-village")).toBeDisabled()
      // Without the demo-only closing chapter, the disabled village picker
      // skips to the end of the plan. There is no production page to visit.
      if (played.at(-1) === chapters.at(-1)) {
        await next.click()
        break
      }
    } else if (heading === "Pick a village first") {
      await expect(next).toBeDisabled()
      await page.getByTestId("tower-village").click()
      await page.getByRole("option", { name: "Ilundo" }).click()
      await expect(page.getByTestId("tile-production")).toBeVisible()
      await expect(next).toBeEnabled()
    }
    if (heading === "One row per crop cycle" || heading === "Village overview complete") {
      await expect(page).toHaveURL(`/ops/tower/production?village=${VILLAGE}`)
      await expect(page.getByTestId("production-overview")).toBeVisible()
      await expect(page.getByTestId("production-finish")).toBeVisible()
      if (records === "populated") await expect(page.getByTestId("production-row")).toContainText("Maize")
      else await expect(page.getByText("Nothing recorded yet", { exact: true })).toBeVisible()
      drill.push(heading)
    }
    // Disappearance or timeout is not completion. The last button must say Done.
    if (step === total) {
      await expect(next).toHaveAccessibleName("Done")
      await next.click()
      break
    }
    await next.click()
    await expect.poll(() => progress.allTextContents(), { timeout: 30_000 })
      .not.toEqual([`Step ${step} of ${total}`])
  }

  if (chapterId === "all") expect(played, "every chapter of the tour was played").toEqual(chapters)
  expect(drill).toEqual(records === "no village" ? [] : ["One row per crop cycle", "Village overview complete"])
  await expect(tooltip).toHaveCount(0)
  expect(writes, "the tour wrote to the server").toEqual([])
  await expectNoHorizontalScroll(page)
}

test("the whole ops tour plays every chapter on an empty workspace, and writes nothing", async ({ page }) => {
  await playTour(page, "all", "no village")
})

for (const chapter of ["all", "tower"] as const) {
  for (const records of ["empty", "populated"] as const) {
    test(`#32 ${chapter} tour reaches Done through the ${records} production drill`, async ({ page }) => {
      await playTour(page, chapter, records)
    })
  }
}
