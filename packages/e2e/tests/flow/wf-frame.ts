import type { Page } from "@playwright/test"

import { expectNoHorizontalScroll, expectTapTargets } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect } from "./storefront-api"

/** A one-page list reply shaped like the API's `Paginated_*`. */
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
 * The Flow frame around a group workflow screen: its title, a way back to all workflows (one tap
 * instead of the menu) and the sentence to say for the screen's main action.
 */
export async function expectFrame(page: Page, title: string, say: string) {
  await expect(
    page.getByRole("heading", { name: title, level: 1 })
  ).toBeVisible()
  await expect(
    page.getByRole("link", { name: "All workflows" })
  ).toHaveAttribute("href", "/workflows")
  await expect(page.getByTestId("workflow-say")).toHaveText(`Say: “${say}”`)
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
