import { expect, test, urls } from "../src/stack"
import { expectNoHorizontalScroll } from "../src/test"

for (const scheme of ["light", "dark"] as const) {
  test(`Office and Till follow Flow's ${scheme} theme without changing Shop`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: scheme })
    const body = page.locator("body")
    const palette = () =>
      body.evaluate((element) => {
        const style = getComputedStyle(element)
        return [
          "background",
          "foreground",
          "muted",
          "muted-foreground",
          "border",
          "gold",
        ].map((name) =>
          style
            .getPropertyValue("--" + name)
            .trim()
            .replace(/^#fff$/, "#ffffff")
        )
      })
    await page.goto(urls.flow + "/login")
    await expect(body).not.toHaveClass(/theme-sayla/)
    const reference = await palette()
    for (const url of [urls.office + "/login", urls.till + "/setup"]) {
      const response = await page.goto(url)
      expect(response?.headers()["content-security-policy"]).toContain(
        "frame-ancestors 'none'"
      )
      await expect(
        page.getByRole("img", { name: "Sayla", exact: true })
      ).toBeVisible()
      await expect.poll(palette).toEqual(reference)
      await expect(body).toHaveCSS(
        "background-color",
        scheme === "dark" ? "rgb(23, 26, 25)" : "rgb(255, 255, 255)"
      )
      expect(
        await body.evaluate((el) => {
          const style = getComputedStyle(el)
          return (
            style.getPropertyValue("--glass").trim() ===
              style.getPropertyValue("--background").trim() &&
            style.getPropertyValue("--tone-success").trim() ===
              style.getPropertyValue("--gold").trim() &&
            style.getPropertyValue("--tint-success").trim() ===
              style.getPropertyValue("--selection").trim()
          )
        })
      ).toBe(true)
      const field = page.getByLabel(
        url === urls.office + "/login" ? "Email" : "Account",
        { exact: true }
      )
      const violet =
        scheme === "dark" ? "rgb(211, 195, 255)" : "rgb(112, 88, 175)"
      await field.click()
      await expect(field).toHaveCSS("outline", violet + " solid 2px")
      await expect(field).toHaveCSS("border-color", violet)
      await expect(field).toHaveCSS("box-shadow", "none")
      await page.keyboard.press("Tab")
      await expect(page.locator(":focus")).toHaveCSS(
        "outline",
        violet + " solid 2px"
      )
      await expectNoHorizontalScroll(page)
    }
    await page.goto(urls.shop)
    await expect(body).not.toHaveClass(/theme-sayla/)
  })
}
