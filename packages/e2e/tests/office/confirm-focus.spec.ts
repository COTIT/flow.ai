// Keyboard focus around the shared ConfirmDialog (packages/ui): after confirming, focus goes back
// to the trigger, which says it is busy (aria-busy, aria-disabled) instead of turning natively
// disabled and dropping focus to <body>. A press while busy opens nothing.
import { expect, paged, test } from "./fake-api"

const depot = {
  id: "wh-depot",
  name: "Asheville warehouse",
  description: "",
  default_warehouse: false,
}

test.use({
  allow: {
    responses: [{ url: "/v1/workspace/w1/warehouses/wh-depot", status: 409 }],
  },
})

test("confirming by keyboard keeps focus on the busy trigger; a second press opens nothing", async ({
  page,
  api,
}) => {
  api
    .on("GET", "/workspace/:ws/warehouses", () => paged([depot]))
    .on("DELETE", "/workspace/:ws/warehouses/:warehouse", () => ({
      status: 409,
      body: { message: "warehouse_holds_stock" },
    }))
  // Hold the delete until the test has looked at the busy state.
  let release = () => {}
  const held = new Promise<void>((r) => (release = r))
  await page.route("**/v1/workspace/*/warehouses/*", async (route) => {
    if (route.request().method() === "DELETE") await held
    await route.fallback()
  })

  await page.goto("/stock/warehouses")
  const trigger = page
    .getByRole("row")
    .filter({ hasText: depot.name })
    .getByRole("button", { name: "Delete", exact: true })
  const confirmation = page.getByRole("alertdialog")

  await trigger.focus()
  await page.keyboard.press("Enter")
  await confirmation
    .getByRole("button", { name: "Delete", exact: true })
    .focus()
  await page.keyboard.press("Enter")
  await expect(confirmation).toBeHidden()

  await expect(trigger).toBeFocused()
  await expect(trigger).toHaveAttribute("aria-busy", "true")
  await expect(trigger).toBeDisabled()
  await page.keyboard.press("Enter") // ignored while busy
  await page.keyboard.press(" ")
  await page.waitForTimeout(300)
  await expect(confirmation).toHaveCount(0)

  release()
  await expect(
    page.getByText("This warehouse still has stock or reservations.", {
      exact: false,
    })
  ).toBeVisible()
  await expect(trigger).not.toHaveAttribute("aria-busy", "true")
  await expect(trigger).toBeEnabled()
  await expect(trigger).toBeFocused()
  expect(
    api.callsTo("DELETE", "/workspace/:ws/warehouses/:warehouse")
  ).toHaveLength(1)
})
