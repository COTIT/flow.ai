import { mkdirSync } from "node:fs"
import { join } from "node:path"
import type { Page, TestInfo } from "@playwright/test"

import { expect, expectNoHorizontalScroll } from "./test"

/**
 * Sayla rebrand (2026-11-30): opens `path` in light then dark mode, checks the title, that no
 * obsolete branding is left on screen and nothing scrolls sideways. With BRAND_SHOTS=<dir> it also saves
 * `<app>-<project>-<scheme>.png` there for review.
 */
export async function expectBrand(
  page: Page,
  info: TestInfo,
  { app, path, title }: { app: string; path: string; title: RegExp }
) {
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme })
    await page.goto(path)
    await expect(page).toHaveTitle(title)
    await expect(page.locator("body")).not.toContainText(/\bVerzo\b/)
    await expectNoHorizontalScroll(page)
    const dir = process.env.BRAND_SHOTS
    if (dir) {
      mkdirSync(dir, { recursive: true })
      await page.screenshot({ path: join(dir, `${app}-${info.project.name}-${scheme}.png`) })
    }
  }
}
