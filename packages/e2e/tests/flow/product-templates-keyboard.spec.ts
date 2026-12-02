// Keyboard focus on the import template downloads (/imports/products): Space or Enter starts a
// download, the button says it is busy, and focus stays on it the whole time, never <body>.
// Seed 436780464 (keyboard persona, 200% zoom) found the button disabling itself while focused.
// SIMULATED API (mockApi).
import type { Locator, Page } from "@playwright/test"

import messages from "../../../../apps/flow/messages/en/product-bulk.json" with { type: "json" }
import { seedSession } from "../../src/session"
import { expect, test } from "../../src/test"
import { flowApi, mockApi } from "./api"

const pb = messages.productBulk

type Snap = {
  focused: boolean
  disabled: boolean
  busy: string | null
  text: string
}

/** Records every change of the button (focus, disabled, aria-busy, label) and each focus loss. */
async function record(button: Locator) {
  await button.evaluate((el) => {
    const w = window as unknown as { snaps: Snap[]; blurs: number }
    w.snaps = []
    w.blurs = 0
    const snap = () =>
      w.snaps.push({
        focused: document.activeElement === el,
        disabled: (el as HTMLButtonElement).disabled,
        busy: el.getAttribute("aria-busy"),
        text: (el as HTMLElement).innerText.trim(),
      })
    el.addEventListener("focusout", () => w.blurs++)
    new MutationObserver(snap).observe(el, {
      attributes: true,
      childList: true,
      characterData: true,
      subtree: true,
    })
  })
}

/** By place, not name: the name reads "Downloading…" while busy. */
const templateButton = (page: Page, format: "CSV" | "XLSX") =>
  page
    .getByRole("heading", { name: pb.templates })
    .locator("xpath=..")
    .getByRole("button")
    .nth(format === "CSV" ? 0 : 1)

const recorded = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as { snaps: Snap[]; blurs: number }
    return { snaps: w.snaps, blurs: w.blurs }
  })

test.beforeEach(async ({ page }) => {
  await seedSession(page)
  await mockApi(page, flowApi())
})

test("Space on Download XLSX template keeps focus on it while busy and after; a second press starts nothing", async ({
  page,
}) => {
  await page.goto("/imports/products")
  const button = templateButton(page, "XLSX")
  await expect(button).toBeEnabled()
  await page.waitForLoadState("networkidle")
  // The spreadsheet writer loads on first use; holding its chunk back keeps the busy state long
  // enough to press again while it lasts.
  await page.route("**/_next/static/chunks/**", async (route) => {
    await new Promise((r) => setTimeout(r, 800))
    await route.continue()
  })
  let downloads = 0
  page.on("download", () => downloads++)
  await record(button)
  await button.focus()

  const download = page.waitForEvent("download")
  await page.keyboard.press(" ")
  await expect(button).toHaveAttribute("aria-busy", "true")
  await expect(button).toHaveText(pb.downloading)
  await expect(button).toBeFocused()
  await page.keyboard.press(" ") // ignored while busy
  expect((await download).suggestedFilename()).toBe("products-template.xlsx")

  await expect(button).toHaveText(pb.downloadTemplate.replace("{format}", "XLSX"))
  await expect(button).not.toHaveAttribute("aria-busy", "true")
  await expect(button).toBeFocused()
  await page.waitForTimeout(1000)
  expect(downloads, "a press while busy started a second download").toBe(1)

  const { snaps, blurs } = await recorded(page)
  expect(blurs, "focus left the button").toBe(0)
  expect(snaps.some((s) => s.busy === "true" && s.focused)).toBe(true)
  expect(snaps.every((s) => s.focused && !s.disabled)).toBe(true)
})

test("Enter on Download CSV template keeps focus on it while busy and after", async ({
  page,
}) => {
  await page.goto("/imports/products")
  const button = templateButton(page, "CSV")
  await expect(button).toBeEnabled()
  await record(button)
  await button.focus()

  const download = page.waitForEvent("download")
  await page.keyboard.press("Enter")
  expect((await download).suggestedFilename()).toBe("products-template.csv")

  await expect(button).toHaveText(pb.downloadTemplate.replace("{format}", "CSV"))
  await expect(button).toBeFocused()
  const { snaps, blurs } = await recorded(page)
  expect(blurs, "focus left the button").toBe(0)
  expect(snaps.some((s) => s.busy === "true")).toBe(true)
  expect(snaps.every((s) => s.focused && !s.disabled)).toBe(true)
})
