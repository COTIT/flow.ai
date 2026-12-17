import { expect, expectNoHorizontalScroll, test } from "../../src/test"

for (const [prefix, lang] of [
  ["", "en"],
  ["/nl", "nl"],
  ["/sw", "sw"],
] as const) {
  for (const pageName of ["home", "flow", "till", "shop", "api"]) {
    const suffix = pageName === "home" ? "" : "/" + pageName
    const path = prefix + suffix
    test(
      (path || "/") +
        " serves localized metadata, share image and alternatives",
      async ({ page, request }) => {
        const response = await page.goto(path || "/")
        expect(response?.status()).toBe(200)
        await expect(page.locator("html")).toHaveAttribute("lang", lang)
        await expect(page.locator("h1")).toHaveCount(1)
        const canonical = "https://genesy.app" + path
        await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
          "href",
          canonical
        )
        for (const [language, prefix] of [
          ["en", ""],
          ["nl", "/nl"],
          ["sw", "/sw"],
          ["x-default", ""],
        ] as const) {
          await expect(
            page.locator(`link[rel="alternate"][hreflang="${language}"]`)
          ).toHaveAttribute("href", "https://genesy.app" + prefix + suffix)
        }
        await expect(page.locator('meta[name="description"]')).toHaveAttribute(
          "content",
          /.{40,}/
        )
        await expect(page.locator('meta[name="robots"]')).toHaveCount(0)
        const image = await page
          .locator('meta[property="og:image"]')
          .getAttribute("content")
        expect(image).toContain(
          "/assets/share-" + lang + "-" + pageName + ".png"
        )
        await expect(
          page.locator('meta[property="og:image:alt"]')
        ).toHaveAttribute("content", await page.title())
        const card = await request.get(image!)
        expect(card.status()).toBe(200)
        expect(card.headers()["content-type"]).toBe("image/png")
        const graph = JSON.parse(
          (await page
            .locator('script[type="application/ld+json"]')
            .textContent())!
        )
        expect(graph["@graph"][0].url).toBe(canonical)
        await expectNoHorizontalScroll(page)
      }
    )
  }
}

test("sitemap and robots point search engines at the three languages", async ({
  request,
}) => {
  const sitemap = await request.get("/sitemap.xml")
  expect(sitemap.status()).toBe(200)
  const xml = await sitemap.text()
  expect(xml.match(/<url>/g)).toHaveLength(15)
  for (const url of [
    "https://genesy.app",
    "https://genesy.app/nl",
    "https://genesy.app/sw",
  ])
    expect(xml).toContain(`<loc>${url}</loc>`)
  const robots = await request.get("/robots.txt")
  expect(robots.status()).toBe(200)
  const txt = await robots.text()
  expect(txt).toContain("Allow: /")
  expect(txt).toContain("Sitemap: https://genesy.app/sitemap.xml")
})
