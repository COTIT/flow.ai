import { expect, test } from "./storefront-api"
import { watch } from "./voice"

test("advisor shows live exposure, evidence and versioned task completion without starting voice", async ({
  api,
  page,
}) => {
  const sessions = watch(page, "session")
  const path = "/workspace/w1/attention/advisor"
  let status = "open"
  const updates: unknown[] = []
  api
    .on("GET", path, () => ({
      data: {
        can_assign: false,
        generated_at: "2026-12-13T08:00:00Z",
        from: "2026-11-13",
        to_exclusive: "2026-12-13",
        previous_from: "2026-10-14",
        drivers: [],
        outlook: [
          {
            currency: "EUR",
            incoming: "250.00",
            outgoing: "395.00",
            expected_net: "-145.00",
            late_payments: "35.00",
            return_percent: "5.00",
            previous_return_percent: null,
          },
        ],
        items: [
          {
            key: "overdue:EUR",
            kind: "overdue",
            amount: "1290.30",
            currency: "EUR",
            reference: "INV-41",
            records: 3,
            status,
            version: 2,
            can_update: true,
          },
        ],
      },
    }))
    .on("PUT", path, ({ body }) => {
      updates.push(body)
      status = "resolved"
      return { data: "overdue:EUR" }
    })
  await page.goto("/")
  const card = page.getByRole("region", { name: "Financial priorities" })
  await expect(card).toContainText("EUR 1290.30")
  await card.getByText("Cash and returns · EUR").click()
  await expect(card).toContainText("net -145.00")
  await expect(card).toContainText("No recovery attributed to tasks")
  await expect(card).toContainText("5.00 (prior —)")
  await card.getByText("View evidence").click()
  await expect(card).toContainText("INV-41")
  await card.getByRole("button", { name: "Mark task done" }).click()
  await card.getByRole("button", { name: /Show all/ }).click()
  await expect(card).toContainText("condition still present")
  expect(updates).toEqual([
    { key: "overdue:EUR", version: 2, status: "resolved" },
  ])
  expect(sessions.filter((s) => s.method === "POST")).toHaveLength(0)
})
