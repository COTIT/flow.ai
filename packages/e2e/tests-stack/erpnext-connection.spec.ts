import { randomBytes } from "node:crypto"

import { apiAs, cred, expect, loginOffice, test, unique, urls } from "../src/stack"
import { expectNoRawValues } from "../src/test"

// ERPNext connection setup against the real API (INTEGRATIONS_PROVIDERS=fake answers the probe).

const owner = () => cred("office (AFM)", "owner")

test("an ERPNext connection keeps its secret masked and tests with its own keys", async ({
  page,
  request,
}) => {
  const secret = `erp-${unique()}-${randomBytes(6).toString("hex")}`
  const label = `ERPNext ${unique()}`
  const responses: string[] = []
  page.on("response", async (res) => {
    if (res.url().includes("/integrations/"))
      responses.push(await res.text().catch(() => ""))
  })
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/settings/integrations`)
  await page.getByRole("button", { name: "Add connection" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("System").selectOption("erpnext")
  await dialog.getByLabel("Name").fill(label)
  await dialog.getByLabel("ERPNext site address").fill("https://erp.e2e.test")
  await dialog.getByLabel("API key").fill("1a2b3c4d5e6f7a8")
  await dialog.getByLabel("Company").fill("Acme Ltd")
  await dialog.getByLabel("API secret").fill(secret)
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Connection added.")).toBeVisible()

  const row = page.getByRole("listitem").filter({ hasText: label })
  await expect(row.getByLabel("Stored. Leave as is to keep it.")).toHaveText(
    "********"
  )
  await row.getByRole("button", { name: "Test" }).click()
  await expect(row.getByText("All 5 checks passed")).toBeVisible()
  expect(await page.content()).not.toContain(secret)
  expect(responses.join("\n")).not.toContain(secret)

  const api = await apiAs(request, owner())
  const list = await api.get<
    {
      label: string
      config: Record<string, unknown>
      secrets: Record<string, string | null>
    }[]
  >(api.ws("/integrations/connections?page_size=100"))
  const mine = list.find((c) => c.label === label)
  expect(mine?.secrets).toEqual({ api_secret: "********" })
  expect(mine?.config).toEqual({
    base_url: "https://erp.e2e.test",
    api_key: "1a2b3c4d5e6f7a8",
    company: "Acme Ltd",
    page_size: 100,
  })
  await expectNoRawValues(page, { allow: ["********"] })
})
