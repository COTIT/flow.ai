import { expect, expectNoHorizontalScroll, test } from "../../src/test"

test("Glass and software demos retain a labeled fallback without WebGL", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const original = HTMLCanvasElement.prototype.getContext
    Object.defineProperty(HTMLCanvasElement.prototype, "getContext", {
      value: function (type: string, ...args: unknown[]) {
        return type === "webgl2"
          ? null
          : Reflect.apply(original, this, [type, ...args])
      },
    })
  })
  await page.emulateMedia({ reducedMotion: "reduce" })
  await page.goto("/")
  await page.locator(".timeline button").last().click()
  await expect(page.locator(".theater")).toHaveAttribute("data-ready", "false")
  await expect(page.getByRole("img", { name: "Display" })).toBeVisible()
  await expect
    .poll(() =>
      page.locator(".still").evaluate((el: HTMLImageElement) => el.naturalWidth)
    )
    .toBeGreaterThan(0)
  await page.getByRole("button", { name: "Pack order #1042" }).click()
  await expect(page.locator("#shop .module-scene img")).toHaveAttribute(
    "src",
    "/assets/chapter-3-active.svg"
  )
  await expect(page.locator("#shop [role=status]")).toContainText(
    "Ready to ship"
  )
})

test("sample retail actions update the four product chapters", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
  await page.goto("/")
  const button = (name: string) => page.getByRole("button", { name })
  await button("Track order").click()
  await expect(page.locator("#demo [role=status]")).toContainText(
    "Ready to ship"
  )
  await button("Prepare a draft").click()
  await expect(button("Approve sample draft")).toBeFocused()
  await button("Approve sample draft").click()
  await expect(page.locator("#demo [role=status]")).toContainText(
    "Sample draft approved"
  )
  await button("Simulate payment").click()
  await expect(page.locator("#till [role=status]")).toContainText(
    "Paid · €107.00"
  )
  await button("Split by channel").click()
  await expect(page.locator("#office [role=status]")).toContainText("8 + 4")
  await button("Pack order #1042").click()
  await expect(page.locator("#shop [role=status]")).toContainText(
    "#1042 · Ready to ship"
  )
  await expectNoHorizontalScroll(page)
})
