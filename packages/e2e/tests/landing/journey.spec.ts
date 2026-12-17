import { expect, expectNoHorizontalScroll, test } from "../../src/test"

test("native scroll advances through the pilot and retains a complete transcript", async ({
  page,
}) => {
  await page.goto("/")
  await expect(page.locator("#glass .sr-only p")).toHaveCount(6)
  await page.locator("#glass").evaluate((el) => {
    const height =
      el.getBoundingClientRect().height -
      el.querySelector(".theater")!.getBoundingClientRect().height
    window.scrollTo({
      top: el.getBoundingClientRect().top + scrollY + height,
      behavior: "instant",
    })
  })
  await expect(page.locator(".timeline [aria-current]")).toHaveAttribute(
    "aria-label",
    "Display"
  )
  await expect(page.getByRole("link", { name: "Try Flow" })).toHaveAttribute(
    "href",
    "#demo"
  )
  await expectNoHorizontalScroll(page)
})

test("keyboard controls visit all pilot scenes with reduced motion", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce", colorScheme: "dark" })
  await page.goto("/")
  const next = page.getByRole("button", { name: "Next scene", exact: true })
  for (const name of [
    "Camera",
    "Voice button",
    "Microphone",
    "Speaker",
    "Display",
  ]) {
    await next.press("Enter")
    await expect(page.locator(".timeline [aria-current]")).toHaveAttribute(
      "aria-label",
      name
    )
    await expect(page.locator(".caption h2")).toBeInViewport()
  }
  await page.getByRole("button", { name: "Previous scene" }).click()
  await expect(page.locator(".timeline [aria-current]")).toHaveAttribute(
    "aria-label",
    "Speaker"
  )
  await page.getByRole("link", { name: "Skip tour" }).click()
  await expect(page.locator("#demo")).toBeInViewport()
  await expectNoHorizontalScroll(page)
})
