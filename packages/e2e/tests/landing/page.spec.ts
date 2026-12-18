import { expect, expectNoHorizontalScroll, test } from "../../src/test"

for (const [path, section, label] of [
  ["/", "Resources", "Investor room (invitation required)"],
  ["/nl", "Informatie", "Portaal voor investeerders (uitnodiging vereist)"],
  ["/sw", "Nyenzo", "Chumba cha wawekezaji (mwaliko unahitajika)"],
] as const) {
  test(
    path +
      " links to the invitation-only investor room on request without a referrer",
    async ({ page }) => {
      const destination = "https://investors.justsayla.com/"
      const requests: { url: string; referer?: string }[] = []
      await page.route(destination + "**", async (route) => {
        const request = route.request()
        requests.push({
          url: request.url(),
          referer: request.headers().referer,
        })
        await route.fulfill({
          status: 200,
          contentType: "text/plain",
          body: "Test navigation",
        })
      })
      await page.goto(path)
      const link = page
        .getByRole("contentinfo")
        .getByRole("navigation", { name: section })
        .getByRole("link", { name: label, exact: true })
      await expect(link).toHaveAttribute("href", destination)
      await link.focus()
      await expect(link).toBeFocused()
      await expectNoHorizontalScroll(page)
      expect(requests).toEqual([])
      await link.press("Enter")
      await expect(page).toHaveURL(destination)
      expect(requests).toEqual([{ url: destination, referer: undefined }])
    }
  )
}

test("industry tabs support keyboard navigation and matching guide links", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
  await page.goto("/")
  const tabs = page.getByRole("tab")
  await expect(tabs).toHaveCount(4)
  await tabs.first().focus()
  for (const [i, key] of ["till", "flow", "shop", "api"].entries()) {
    if (i) await page.keyboard.press("ArrowRight")
    await page.keyboard.press("Enter")
    await expect(tabs.nth(i)).toHaveAttribute("aria-selected", "true")
    await expect(page.getByRole("tabpanel")).toHaveCount(1)
    await expect(page.getByRole("tabpanel").getByRole("link")).toHaveAttribute(
      "href",
      "/" + key
    )
  }
  await page.locator("#questions summary").first().click()
  await expect(
    page.locator("#questions details").first().locator("p")
  ).toBeVisible()
  await expectNoHorizontalScroll(page)
})

test("the main menu closes on Escape and restores focus", async ({ page }) => {
  await page.goto("/")
  const menu = page.getByRole("button", { name: "Main menu" })
  await menu.click()
  await page.keyboard.press("Tab")
  await page.keyboard.press("Escape")
  await expect(menu).toBeFocused()
  await expect(menu).toHaveAttribute("aria-expanded", "false")
})

test("the one call to action opens an email to the configured address", async ({
  page,
}) => {
  await page.goto("/")
  await expect(
    page.locator("#contact").getByRole("link", { name: "Request a demo" })
  ).toHaveAttribute(
    "href",
    "mailto:team@genesy.test?subject=Sayla%20software%20demo"
  )
  await expect(
    page.getByRole("link", { name: "team@genesy.test" })
  ).toBeVisible()
})

test("the footer leads to the shop and the sign-in pages", async ({ page }) => {
  await page.goto("/")
  const footer = page.getByRole("contentinfo")
  for (const [name, href] of [
    ["Flow", "https://flow.genesy.app"],
    ["Visit Shop", "https://shop.genesy.app"],
    ["Office", "https://office.genesy.app"],
    ["Field", "https://app.ruahaenergy.com"],
    ["Till", "https://till.genesy.app"],
  ] as const)
    await expect(
      footer.getByRole("link", { name, exact: true })
    ).toHaveAttribute("href", href)
})

test("light and dark: the switch flips the theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" })
  await page.goto("/")
  const html = page.locator("html")
  await expect(html).not.toHaveClass(/\bdark\b/)
  await page.getByRole("button", { name: "Switch theme" }).first().click()
  await expect(html).toHaveClass(/\bdark\b/)
  await expectNoHorizontalScroll(page)
})

for (const [path, lang, title] of [
  ["/nl", "nl", "Zeg het. Zie het. Klaar."],
  ["/sw", "sw", "Sema. Ona. Imekamilika."],
] as const)
  test(`${path} speaks ${lang}`, async ({ page }) => {
    await page.goto(path)
    await expect(page.locator("html")).toHaveAttribute("lang", lang)
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title)
    await expectNoHorizontalScroll(page)
  })

test("language links move between /, /nl and /sw", async ({ page }) => {
  await page.goto("/")
  await page.getByRole("button", { name: "English" }).click()
  await page.getByRole("link", { name: "Nederlands" }).first().click()
  await expect(page).toHaveURL(/\/nl$/)
  await page.getByRole("button", { name: "Nederlands" }).click()
  await page.getByRole("link", { name: "English" }).first().click()
  await expect(page.locator("html")).toHaveAttribute("lang", "en")
})

test.describe("an unknown language", () => {
  test.use({ allow: { responses: [{ url: "/xx", status: 404 }] } })
  test("is a 404", async ({ page }) => {
    const response = await page.goto("/xx")
    expect(response?.status()).toBe(404)
    await expect(
      page.getByRole("heading", { level: 1, name: "This page does not exist" })
    ).toBeVisible()
    await page.getByRole("link", { name: "Kiswahili" }).click()
    await expect(page.locator("html")).toHaveAttribute("lang", "sw")
  })
})

test("download uses the reviewed contract on localized API guides", async ({
  page,
}) => {
  await page.goto("/nl/api")
  await page.getByRole("button", { name: "Nederlands" }).click()
  await page.getByRole("link", { name: "Kiswahili" }).click()
  await expect(page).toHaveURL(/\/sw\/api$/)
  const download = page.waitForEvent("download")
  await page.getByRole("link", { name: /OpenAPI 3.1/ }).click()
  expect((await download).suggestedFilename()).toBe("sayla-storefront.json")
})

for (const [path, ask, drafts, example] of [
  [
    "/api",
    "What to ask",
    "Drafts need your approval",
    "@Sayla list negative stock",
  ],
  [
    "/nl/api",
    "Wat je kunt vragen",
    "Concepten vragen jouw akkoord",
    "@Sayla toon negatieve voorraad",
  ],
  [
    "/sw/api",
    "Unachoweza kuuliza",
    "Rasimu zinahitaji idhini yako",
    "@Sayla orodhesha akiba iliyo chini ya sifuri",
  ],
] as const)
  test(
    path + " explains MCP setup, actions and limits for ChatGPT and Claude",
    async ({ page }) => {
      await page.goto(path + "#mcp")
      const mcp = page.locator("section#mcp")
      for (const name of ["ChatGPT", "Claude", ask, drafts])
        await expect(
          mcp.getByRole("heading", { name, exact: true })
        ).toBeVisible()
      await expect(mcp.getByText("sayla-chatgpt")).toBeVisible()
      await expect(
        mcp.getByText("https://claude.ai/api/mcp/auth_callback")
      ).toBeVisible()
      await expect(mcp.getByText(example)).toBeVisible()
      // Every tool the guide names exists on the server, and the old name is gone.
      const tools = (await mcp.locator("dd code").allTextContents()).flatMap(
        (row) => row.split(" · ")
      )
      expect(tools).toHaveLength(22)
      expect(tools).toContain("list_products")
      await expect(mcp.getByText("search_products")).toHaveCount(0)
      await expectNoHorizontalScroll(page)
    }
  )
