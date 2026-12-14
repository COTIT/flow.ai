import type { Page } from "@playwright/test"

import { expect } from "./test"

const flowThemes = {
  light: { background: "rgb(255, 255, 255)", color: "rgb(23, 32, 25)" },
  dark: { background: "rgb(23, 26, 25)", color: "rgb(245, 247, 244)" },
} as const

const landingThemes = {
  light: { background: "rgb(246, 247, 245)", color: "rgb(19, 31, 30)" },
  dark: { background: "rgb(17, 26, 25)", color: "rgb(246, 247, 245)" },
} as const

export async function expectThemeGrounds(page: Page, path: string, theme: "flow" | "landing") {
  const themes = theme === "flow" ? flowThemes : landingThemes
  const selector = theme === "flow" ? "body" : ".landing"
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme })
    await page.goto(path)
    const html = page.locator("html")
    if (scheme === "dark") await expect(html).toHaveClass(/\bdark\b/)
    else await expect(html).not.toHaveClass(/\bdark\b/)
    const el = page.locator(selector).first()
    await expect(el).toHaveCSS("background-color", themes[scheme].background)
    await expect(el).toHaveCSS("color", themes[scheme].color)
  }
}
