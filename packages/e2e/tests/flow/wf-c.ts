import type { Page } from "@playwright/test"

import { expectNoHorizontalScroll, expectTapTargets } from "../../src/test"
import { meta1 } from "../business-approvals/fixtures"
import { expect } from "./storefront-api"

// Shared bits of the group C workflow screens in Flow (vendors, items, access, incidents,
// workflows). Sample data shaped after contracts.md §11 / §16 (mocked API).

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
 * The screen fits (no sideways scroll) and, on a phone, every control of the screen is a 44 px
 * target. Scoped to the scene: the shell's header has its own checks (findings.spec.ts).
 */
export async function expectFits(page: Page) {
  await expectNoHorizontalScroll(page)
  if ((page.viewportSize()?.width ?? 0) < 768)
    await expectTapTargets(page, { within: "main" })
}

/** The way back to the Flow workflows hub, one tap. */
export async function expectHubLink(page: Page) {
  await expect(
    page.getByRole("link", { name: "All workflows" })
  ).toHaveAttribute("href", "/workflows")
}

/** The one line at the top that says what waits on the person now. */
export const needsYou = (page: Page) => page.getByTestId("needs-you")

export const link = (
  id: string,
  entity: string,
  label: string,
  ext: string,
  basis: string,
  status = "suggested"
) => ({
  id,
  entity_id: entity,
  entity_label: label,
  ext_id: ext,
  match_basis: basis,
  status,
  decided_by: status === "suggested" ? null : { user_id: "u1", name: "Rita" },
  decided_at: status === "suggested" ? null : "2026-11-30T08:00:00Z",
})

export const sources = [
  {
    entity_id: "e1",
    entity_label: "Retail Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T03:00:00Z",
  },
  {
    entity_id: "e2",
    entity_label: "Distribution Ltd",
    status: "succeeded",
    reason: null,
    as_of: "2026-12-02T03:01:00Z",
  },
]
