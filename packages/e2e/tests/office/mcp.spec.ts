import { expect, expectFits, test } from "./fake-api"

// The human side of an MCP draft: what the assistant proposed, shown for approve or decline.

type Body = {
  mode: string
  command: string
  ticket: string
  workspaceId: string
}
const ticket = "t".repeat(43)

async function office(
  page: import("@playwright/test").Page,
  answer: (body: Body) => { status?: number; json?: unknown }
) {
  const seen: Body[] = []
  await page.route("**/api/mcp/office", (route) => {
    const body = route.request().postDataJSON() as Body
    seen.push(body)
    const { status = 200, json = {} } = answer(body)
    return route.fulfill({ status, json })
  })
  return seen
}

test("a proposed customer is shown field by field and saved once on approval", async ({
  page,
  api: _api,
}) => {
  void _api
  const seen = await office(page, ({ command }) =>
    command === "view"
      ? {
          json: {
            client: "ChatGPT",
            kind: "customer",
            preview: {
              type: "business",
              company_name: "Acme BV",
              email: "info@acme.test",
            },
          },
        }
      : { json: { status: "saved", kind: "customer" } }
  )
  await page.goto("/mcp?review=" + ticket)
  await expect(
    page.getByRole("heading", { name: "Review new customer" })
  ).toBeVisible()
  await expect(page.getByText("ChatGPT")).toBeVisible()
  const fields = page.getByRole("definition")
  await expect(fields).toHaveText(["Business", "Acme BV", "info@acme.test"])
  await expect(page.getByRole("term")).toHaveText(["Type", "Company", "Email"])
  await expectFits(page)
  const approve = page.getByRole("button", {
    name: "Approve and save customer",
  })
  await approve.click()
  await expect(
    page.getByText(
      "Customer saved. Add addresses and other details in Customers."
    )
  ).toBeVisible()
  await expect(approve).toHaveCount(0)
  expect(seen.map((b) => b.command)).toEqual(["view", "approve"])
  expect(
    seen.every(
      (b) =>
        b.mode === "review" && b.ticket === ticket && b.workspaceId === "w1"
    )
  ).toBe(true)
})

test("an order draft names its customer and a decline saves nothing", async ({
  page,
  api: _api,
}) => {
  void _api
  const seen = await office(page, ({ command }) =>
    command === "view"
      ? {
          json: {
            client: "Claude",
            kind: "order",
            customer: { customer_id: "c1", name: "Acme BV" },
            preview: [
              {
                product_id: "p1",
                name: "Olive jacket",
                quantity: "2",
                price: "49.00",
                currency: "EUR",
              },
            ],
          },
        }
      : { json: { status: "declined", kind: "order" } }
  )
  await page.goto("/mcp?review=" + ticket)
  await expect(
    page.getByRole("heading", { name: "Review order draft" })
  ).toBeVisible()
  await expect(page.getByText("Customer: Acme BV")).toBeVisible()
  await expect(page.getByText("2 × 49.00 EUR")).toBeVisible()
  await expectFits(page)
  await page.getByRole("button", { name: "Decline" }).click()
  await expect(page.getByText("Proposal declined.")).toBeVisible()
  expect(seen.map((b) => b.command)).toEqual(["view", "decline"])
})

test.describe(() => {
  // The refusal is the point of this test.
  test.use({ allow: { responses: [{ url: "/api/mcp/office", status: 409 }] } })

  test("a customer proposal that changed tells the reviewer where to look", async ({
    page,
    api: _api,
  }) => {
    void _api
    await office(page, ({ command }) =>
      command === "view"
        ? {
            json: {
              client: "ChatGPT",
              kind: "customer",
              preview: { type: "personal", last_name: "Mushi" },
            },
          }
        : { status: 409, json: { error: "changed" } }
    )
    await page.goto("/mcp?review=" + ticket)
    await page
      .getByRole("button", { name: "Approve and save customer" })
      .click()
    await expect(
      page.getByText(
        "This request has changed or was already used. Check Customers before starting again."
      )
    ).toBeVisible()
  })
})

test("the connections page shows what to ask the assistant", async ({
  page,
  api: _api,
}) => {
  void _api
  await office(page, () => ({ json: { clients: ["ChatGPT"] } }))
  await page.goto("/mcp")
  await expect(
    page.getByRole("heading", { name: "Your connections" })
  ).toBeVisible()
  await expect(page.getByRole("heading", { name: "What to ask" })).toBeVisible()
  const examples = page
    .getByRole("list", { name: "What to ask" })
    .getByRole("listitem")
  await expect(examples.first()).toHaveText("@Sayla what can you do")
  expect(await examples.count()).toBeGreaterThanOrEqual(5)
  await expect(
    page.getByRole("button", { name: "Disconnect all in this workspace" })
  ).toBeVisible()
  await expectFits(page)
})
