import {
  apiAs,
  cred,
  expect,
  loginOffice,
  stackAllow,
  test,
  unique,
  urls,
  workspaces,
} from "../src/stack"
import { expectNoRawValues } from "../src/test"

// CONTROL 360 connection against the real API (INTEGRATIONS_PROVIDERS=fake, contracts §15.1):
// "Sign in once" makes no HTTP call in fake mode; password `wrong-password` is refused, any
// other seals `1|fake-control-token`. The password must never come back from the API.

const owner = () => cred("office (AFM)", "owner")
const CONTROL_WS = "6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b"

async function openAdd(page: import("@playwright/test").Page, label: string) {
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/settings/integrations`)
  await page.getByRole("button", { name: "Add connection" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("System").selectOption("control_360")
  await dialog.getByLabel("Name").fill(label)
  await dialog
    .getByLabel("CONTROL address")
    .fill("https://api.control.e2e.example.com")
  await dialog.getByLabel("CONTROL workspace ID").fill(CONTROL_WS)
  await dialog.getByLabel("Sign in once").check()
  await dialog.getByLabel("CONTROL user email").fill("bot@example.com")
  return dialog
}

test("CONTROL sign-in once: token stored, password never returned, probe passes", async ({
  page,
  request,
}) => {
  const label = `CONTROL ${unique()}`
  const password = `pw-${unique()}-secret`
  const dialog = await openAdd(page, label)
  await expect(dialog.getByText(/Sayla/).first()).toBeVisible()
  await dialog.getByLabel("CONTROL password").fill(password)
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Connection added.")).toBeVisible()
  await expect(page.getByText(label, { exact: true })).toBeVisible()

  await page.getByRole("button", { name: `Test: ${label}` }).click()
  await expect(page.getByText("Test finished.")).toBeVisible()
  await expect(page.getByText("All 3 checks passed").first()).toBeVisible()
  expect(await page.content()).not.toContain(password)
  await expectNoRawValues(page, { allow: ["********"] })

  const api = await apiAs(request, owner())
  const list = await api.get<{ label: string; secrets: object }[]>(
    api.ws("/integrations/connections")
  )
  const mine = list.find((c) => c.label === label)!
  expect(mine.secrets).toEqual({ api_key: "********" })
  expect(JSON.stringify(list)).not.toContain(password)
})

test.describe("refused sign-in", () => {
  test.use({
    allow: {
      ...stackAllow,
      responses: [
        ...stackAllow.responses,
        {
          url: `${urls.office}/v1/workspace/${workspaces.AFM}/integrations/connections`,
          status: 422,
        },
      ],
    },
  })
  test("CONTROL sign-in refused: the reason shows next to the email, nothing is saved", async ({
    page,
  }) => {
    const label = `CONTROL ${unique()}`
    const dialog = await openAdd(page, label)
    await dialog.getByLabel("CONTROL password").fill("wrong-password")
    await dialog.getByRole("button", { name: "Save" }).click()
    await expect(
      dialog.getByText("CONTROL refused the email or password.")
    ).toBeVisible()
    await page.keyboard.press("Escape")
    await expect(page.getByText(label, { exact: true })).toHaveCount(0)
    await expectNoRawValues(page)
  })
})
