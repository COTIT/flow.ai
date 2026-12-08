import type { Page } from "@playwright/test"

import { expectNoHorizontalScroll, expectTapTargets } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect } from "./storefront-api"

/** One page of rows, as the API pages lists. */
export const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})

/**
 * Flow's frame around a group workflow screen: its title, one tap back to all workflows, and the
 * voice hint only where the assistant can do the screen's main job.
 */
export async function expectFrame(
  page: Page,
  title: string,
  say: string | null
) {
  await expect(
    page.getByRole("heading", { name: title, level: 1 })
  ).toBeVisible()
  await expect(
    page.getByRole("link", { name: "All workflows", exact: true })
  ).toHaveAttribute("href", "/workflows")
  if (say)
    await expect(page.getByTestId("workflow-say")).toHaveText(`Say: “${say}”`)
  else await expect(page.getByTestId("workflow-say")).toHaveCount(0)
}

/**
 * The screen fits (no sideways scroll) and, on a phone, every control in the page body is a 44 px
 * target. Measured inside `main`: the shell's skip link is a visually hidden jump, not a control.
 */
export async function expectFits(page: Page) {
  await expectNoHorizontalScroll(page)
  if ((page.viewportSize()?.width ?? 0) < 768)
    await expectTapTargets(page, { within: "main" })
}
