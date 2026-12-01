import { expectNoRawValues } from "../../src/test"
import {
  c1,
  c3,
  c9,
  errors,
  integrationsApi,
  meta1,
  p1,
} from "../business-approvals/fixtures"
import { expect, expectFits, test } from "./fake-api"

// Sample data from contracts.md §5.7 (mocked API, C5). Secrets are write-only.

test("connections show a mask, never a secret, and the probe in words", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await expect(
    page.getByRole("heading", { name: "Integrations", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("Odoo main", { exact: true })).toBeVisible()
  await expect(page.getByText("All 1 checks passed")).toBeVisible()
  await expect(page.getByText("Login refused")).toBeVisible()
  await expect(page.getByText(c3.last_probe[0]!.detail)).toBeVisible()
  await expect(page.getByLabel("Stored. Leave as is to keep it.")).toHaveCount(
    2
  )
  await expect(page.getByText("Odoo's approval settings changed")).toBeVisible()
  await expectNoRawValues(page, { allow: ["********"] })
  await expectFits(page)
})

test("a Sayla Office connection is named, with no secret line and no edit", async ({
  page,
  api,
}) => {
  integrationsApi(api).on(
    "GET",
    "/workspace/:ws/integrations/connections",
    () => ({
      data: [c1, c3, c9],
      meta: { ...meta1, from: 1, to: 3, total: 3 },
    })
  )
  await page.goto("/settings/integrations")
  const office = page.getByRole("listitem").filter({ hasText: "Sayla Office" })
  await expect(office.getByText("Sayla Office", { exact: true })).toHaveCount(2)
  await expect(page.getByText("Other system")).toHaveCount(0)
  await expect(office.getByText(/Secret|API key/)).toHaveCount(0)
  await expect(
    office.getByRole("button", { name: "Edit: Sayla Office" })
  ).toHaveCount(0)
  await expect(
    office.getByRole("button", { name: "Test: Sayla Office" })
  ).toBeVisible()
  await expectNoRawValues(page, { allow: ["********"] })
  await expectFits(page)
})

test("adding a connection sends the secret once and shows only the mask after", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await page.getByRole("button", { name: "Add connection" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("Name").fill("Odoo test")
  await dialog.getByLabel("Odoo address").fill("https://test.odoo.com")
  await expect(dialog.getByLabel("API key")).toHaveAttribute("type", "password")
  await dialog.getByLabel("API key").fill("sk-very-secret")
  await dialog.getByRole("button", { name: "Save" }).click()

  await expect(page.getByText("Connection added.")).toBeVisible()
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/integrations/connections"
  )[0]!
  expect(call.body).toMatchObject({
    provider: "odoo",
    label: "Odoo test",
    config: { base_url: "https://test.odoo.com", database: null },
    secrets: { api_key: "sk-very-secret" },
  })
  expect(call.path).not.toContain("secret")
  await expect(page.getByText("Odoo test")).toBeVisible()
  await expect(page.getByText("sk-very-secret")).toHaveCount(0)
  expect(await page.content()).not.toContain("sk-very-secret")
  await expectFits(page)
})

test("editing without a new secret sends the mask back, so the stored one is kept", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await page.getByRole("button", { name: "Edit: Odoo main" }).click()
  const secret = page.getByRole("dialog").getByLabel("API key")
  await expect(secret).toHaveValue("")
  await page.getByRole("dialog").getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Connection saved.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/connections/:id")[0]!.body
  ).toMatchObject({ secrets: { api_key: "********" } })
})

test.describe("field errors", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/integrations/connections", status: 422 },
      ],
    },
  })
  test("a 422 shows each field's words next to the field", async ({
    page,
    api,
  }) => {
    integrationsApi(api).on(
      "POST",
      "/workspace/:ws/integrations/connections",
      () => ({
        status: 422,
        body: errors.connection422,
      })
    )
    await page.goto("/settings/integrations")
    await page.getByRole("button", { name: "Add connection" }).click()
    const dialog = page.getByRole("dialog")
    await dialog.getByLabel("Name").fill("x")
    await dialog.getByLabel("Odoo address").fill("https://x.test")
    await dialog.getByLabel("API key").fill("k")
    await dialog.getByRole("button", { name: "Save" }).click()
    await expect(
      dialog.getByText("The base url must be a valid URL.")
    ).toBeVisible()
    await expect(dialog.getByText("The label field is required.")).toBeVisible()
  })
})

test("test shows the probe; mappings filter by kind", async ({ page, api }) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await page.getByRole("button", { name: "Test: NS prod" }).click()
  await expect(page.getByText("Test finished.")).toBeVisible()

  await page.getByRole("link", { name: "Mappings" }).click()
  await expect(
    page.getByRole("heading", { name: "Mappings", level: 1 })
  ).toBeVisible()
  await expect(
    page.getByText("Azure Interior → Azure Interior Ltd")
  ).toBeVisible()
  await page.goto("/settings/integrations/p1/mappings?entity=product")
  await expect(page.getByText("No mappings yet")).toBeVisible()
  await page.getByLabel("Odoo id").fill("9")
  await page.getByLabel("NetSuite id").fill("501")
  await page.getByRole("button", { name: "Add mapping" }).click()
  await expect(page.getByText("Mapping saved.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/pairs/:pair/mappings")[0]!
      .body
  ).toEqual({ entity: "product", source_id: "9", target_id: "501" })
  await expectNoRawValues(page)
  await expectFits(page)
})

test.describe("report workflow (WF-05)", () => {
  // the first save is refused on purpose: the template lacks {source_id}
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/integrations/pairs/p5/join-rules/so_external_id_template",
          status: 422,
        },
      ],
    },
  })

  test("adds a report workflow and saves its sales order id template (WF-05)", async ({
    page,
    api,
  }) => {
    const p5 = {
      ...p1,
      id: "p5",
      workflow_key: "wf05_report",
      status: "draft",
      paused_reason: null,
    }
    let template: string | null = null
    integrationsApi(api)
      .on("GET", "/workspace/:ws/integrations/pairs", () => ({
        data: [p1, p5],
        meta: { ...meta1, total: 2, to: 2 },
      }))
      .on("POST", "/workspace/:ws/integrations/pairs", () => ({
        status: 201,
        body: { data: { pair_id: "p5" } },
      }))
      .on(
        "GET",
        "/workspace/:ws/integrations/pairs/:pair/join-rules/:rule",
        () => ({
          data: { template },
        })
      )
      .on(
        "POST",
        "/workspace/:ws/integrations/pairs/:pair/join-rules/:rule",
        ({ body }) => {
          const t = (body as { template: string }).template
          if (!t.includes("{source_id}"))
            return {
              status: 422,
              body: {
                message: "The template must contain {source_id}.",
                errors: {
                  template: ["The template must contain {source_id}."],
                },
              },
            }
          template = t
          return { data: { template } }
        }
      )
    await page.goto("/settings/integrations")
    await expect(page.getByText("Odoo vs NetSuite reports")).toBeVisible()
    await expect(
      page.getByText(/Without it, delivery reports cannot run/)
    ).toBeVisible()
    // mappings belong to purchase approvals only
    await expect(page.getByRole("link", { name: "Mappings" })).toHaveCount(1)

    const field = page.getByLabel("NetSuite sales order external id")
    await field.fill("odoo-so")
    await page.getByRole("button", { name: "Save", exact: true }).click()
    await expect(
      page.getByText("The template must contain {source_id}.")
    ).toBeVisible()
    await field.fill("odoo-so-{source_id}")
    await page.getByRole("button", { name: "Save", exact: true }).click()
    await expect(page.getByText("Saved.")).toBeVisible()
    expect(
      api
        .callsTo(
          "POST",
          "/workspace/:ws/integrations/pairs/:pair/join-rules/:rule"
        )
        .at(-1)!.body
    ).toEqual({ template: "odoo-so-{source_id}" })
    await expectFits(page)
    await expectNoRawValues(page, {
      allow: ["{source_id}", "odoo-so-{source_id}"],
    })

    await page.getByRole("button", { name: "Connect Odoo to NetSuite" }).click()
    await page.getByLabel("Workflow").selectOption("wf05_report")
    await page.getByRole("dialog").getByRole("button", { name: "Save" }).click()
    await expect
      .poll(
        () => api.callsTo("POST", "/workspace/:ws/integrations/pairs").length
      )
      .toBe(1)
    expect(
      api.callsTo("POST", "/workspace/:ws/integrations/pairs")[0]!.body
    ).toMatchObject({
      workflow_key: "wf05_report",
    })
  })
})

test.describe("ERPNext connection (EW1/EW2)", () => {
  test("adds an ERPNext connection: key in config, secret sent once, help shown", async ({
    page,
    api,
  }) => {
    integrationsApi(api)
    await page.goto("/settings/integrations")
    await page.getByRole("button", { name: "Add connection" }).click()
    const dialog = page.getByRole("dialog")
    await dialog.getByLabel("System").selectOption("erpnext")
    await expect(
      dialog.getByText("Create an ERPNext user for Sayla", { exact: false })
    ).toBeVisible()
    await dialog.getByLabel("Name").fill("ERPNext main")
    await dialog.getByLabel("ERPNext site address").fill("https://erp.test.com")
    await dialog.getByLabel("API key").fill("1a2b3c4d5e6f7a8")
    await dialog.getByLabel("Company").fill("Acme Ltd")
    await expect(dialog.getByLabel("Rows per page")).toHaveValue("100")
    await expect(dialog.getByLabel("API secret")).toHaveAttribute(
      "type",
      "password"
    )
    await dialog.getByLabel("API secret").fill("erp-very-secret")
    await dialog.getByRole("button", { name: "Save" }).click()

    await expect(page.getByText("Connection added.")).toBeVisible()
    const call = api.callsTo(
      "POST",
      "/workspace/:ws/integrations/connections"
    )[0]!
    expect(call.body).toMatchObject({
      provider: "erpnext",
      label: "ERPNext main",
      config: {
        base_url: "https://erp.test.com",
        api_key: "1a2b3c4d5e6f7a8",
        company: "Acme Ltd",
        page_size: 100,
      },
      secrets: { api_secret: "erp-very-secret" },
    })
    await page.getByRole("button", { name: "Connect Odoo to NetSuite" }).click()
    await expect(
      page
        .getByRole("dialog")
        .getByLabel("Source connection (Odoo, ERPNext, Zoho or Sayla Office)")
        .locator("option", { hasText: "ERPNext main" })
    ).toHaveCount(1)
    await expect(
      page
        .getByRole("dialog")
        .getByLabel("Target connection (NetSuite, Zoho or ERPNext)")
        .locator("option", { hasText: "ERPNext main" })
    ).toHaveCount(1)
    await page.keyboard.press("Escape")
    const row = page.getByRole("listitem").filter({ hasText: "ERPNext main" })
    await expect(row.getByText("ERPNext", { exact: true })).toBeVisible()
    await expect(row.getByText("API secret:")).toBeVisible()
    expect(await page.content()).not.toContain("erp-very-secret")
    await expectNoRawValues(page, { allow: ["********"] })
    await expectFits(page)
  })

  test.describe("field errors", () => {
    test.use({
      allow: {
        responses: [
          { url: "/v1/workspace/w1/integrations/connections", status: 422 },
        ],
      },
    })
    test("ERPNext field errors show next to their fields", async ({
      page,
      api,
    }) => {
      integrationsApi(api).on(
        "POST",
        "/workspace/:ws/integrations/connections",
        () => ({
          status: 422,
          body: {
            message: "The given data was invalid.",
            errors: {
              "config.base_url": [
                "The base url must be a public https address without a path.",
              ],
              "config.company": [
                "The company must not be greater than 140 characters.",
              ],
              "config.page_size": [
                "The page size must be a whole number from 1 to 500.",
              ],
              "secrets.api_secret": ["The api secret field is required."],
            },
          },
        })
      )
      await page.goto("/settings/integrations")
      await page.getByRole("button", { name: "Add connection" }).click()
      const dialog = page.getByRole("dialog")
      await dialog.getByLabel("System").selectOption("erpnext")
      await dialog.getByLabel("Name").fill("x")
      await dialog.getByLabel("ERPNext site address").fill("https://x.test")
      await dialog.getByLabel("API key").fill("k")
      await dialog.getByLabel("Company").fill("c")
      await dialog.getByLabel("API secret").fill("s")
      await dialog.getByRole("button", { name: "Save" }).click()
      for (const text of [
        "The base url must be a public https address without a path.",
        "The company must not be greater than 140 characters.",
        "The page size must be a whole number from 1 to 500.",
        "The api secret field is required.",
      ])
        await expect(dialog.getByText(text)).toBeVisible()
      await expectFits(page)
    })
  })
})

// Zoho Inventory (contracts §12.1): one sealed secret holding both values; hosts come from the
// data centre, never from input.
const ZOHO_SECRET = "zoho-client-SECRET-123"
const ZOHO_REFRESH = "1000.refresh-TOKEN-456"

async function addZoho(page: import("@playwright/test").Page) {
  await page.getByRole("button", { name: "Add connection" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByLabel("System").selectOption("zoho_inventory")
  await dialog.getByLabel("Name").fill("Zoho test")
  await dialog.getByLabel("Zoho data centre").selectOption("eu")
  await dialog.getByLabel("Zoho organization ID").fill("10229182")
  await dialog.getByLabel("Self Client ID").fill("1000.SELF")
  await expect(dialog.getByLabel("Daily API call budget")).toHaveValue("500")
  for (const l of ["Client secret", "Refresh token"])
    await expect(dialog.getByLabel(l)).toHaveAttribute("type", "password")
  await dialog.getByLabel("Client secret").fill(ZOHO_SECRET)
  await dialog.getByLabel("Refresh token").fill(ZOHO_REFRESH)
  await dialog.getByRole("button", { name: "Save" }).click()
}

test("adding a Zoho connection sends one oauth_refresh secret and shows only the mask", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await addZoho(page)
  await expect(page.getByText("Connection added.")).toBeVisible()
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/integrations/connections"
  )[0]!
  expect(call.body).toMatchObject({
    provider: "zoho_inventory",
    label: "Zoho test",
    config: {
      data_centre: "eu",
      organization_id: "10229182",
      client_id: "1000.SELF",
      daily_call_budget: 500,
    },
  })
  const secrets = (call.body as { secrets: Record<string, string> }).secrets
  expect(Object.keys(secrets)).toEqual(["oauth_refresh"])
  expect(JSON.parse(secrets.oauth_refresh!)).toEqual({
    client_secret: ZOHO_SECRET,
    refresh_token: ZOHO_REFRESH,
  })
  await expect(page.getByText("Zoho test")).toBeVisible()
  await expect(
    page.getByRole("main").getByText("Zoho Inventory", { exact: true })
  ).toBeVisible()
  await expect(
    page.getByText("Client secret and refresh token:", { exact: false })
  ).toBeVisible()
  const html = await page.content()
  expect(html).not.toContain(ZOHO_SECRET)
  expect(html).not.toContain(ZOHO_REFRESH)
  await expectNoRawValues(page, { allow: ["********"] })
  await expectFits(page)
})

test("editing a Zoho connection without new secrets sends the mask back", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  await addZoho(page)
  await expect(page.getByText("Connection added.")).toBeVisible()
  await page.getByRole("button", { name: "Edit: Zoho test" }).click()
  const dialog = page.getByRole("dialog")
  await expect(dialog.getByLabel("Zoho data centre")).toHaveValue("eu")
  await expect(dialog.getByLabel("Refresh token")).toHaveValue("")
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Connection saved.")).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/connections/:id")[0]!.body
  ).toMatchObject({ secrets: { oauth_refresh: "********" } })
  await expectFits(page)
})

test.describe("Zoho field errors", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/integrations/connections", status: 422 },
      ],
    },
  })
  test("the API's words show next to the Zoho fields", async ({
    page,
    api,
  }) => {
    integrationsApi(api).on(
      "POST",
      "/workspace/:ws/integrations/connections",
      () => ({
        status: 422,
        body: {
          message: "The organization id must be digits only (at most 30).",
          errors: {
            "config.organization_id": [
              "The organization id must be digits only (at most 30).",
            ],
            "secrets.oauth_refresh": [
              "The secret must be JSON with client_secret and refresh_token.",
            ],
          },
        },
      })
    )
    await page.goto("/settings/integrations")
    await addZoho(page)
    const dialog = page.getByRole("dialog")
    await expect(
      dialog.getByText("The organization id must be digits only (at most 30).")
    ).toBeVisible()
    await expect(
      dialog.getByText(
        "The secret must be JSON with client_secret and refresh_token."
      )
    ).toBeVisible()
    await expectFits(page)
  })
})

test("a Zoho matching workflow names one connection and sends no target", async ({
  page,
  api,
}) => {
  integrationsApi(api).on("POST", "/workspace/:ws/integrations/pairs", () => ({
    status: 201,
    body: { data: { pair_id: "p9" } },
  }))
  await page.goto("/settings/integrations")
  await addZoho(page)
  await expect(page.getByText("Connection added.")).toBeVisible()
  await page.getByRole("button", { name: "Connect Odoo to NetSuite" }).click()
  const dialog = page.getByRole("dialog")
  await dialog
    .getByLabel("Source connection (Odoo, ERPNext, Zoho or Sayla Office)")
    .selectOption({ label: "Zoho test" })
  await expect(
    dialog.getByLabel("Target connection (NetSuite, Zoho or ERPNext)")
  ).toHaveCount(0)
  await expect(
    dialog.getByText(/this workflow needs no second system/)
  ).toBeVisible()
  await expect(dialog.getByLabel("Workflow").locator("option")).toHaveText([
    "PO matching",
    "Zoho shipped-not-invoiced report",
    "Replenishment",
    "Order dispatch",
  ])
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect
    .poll(() => api.callsTo("POST", "/workspace/:ws/integrations/pairs").length)
    .toBe(1)
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/pairs")[0]!.body
  ).toEqual({ workflow_key: "wf02_match", source_connection_id: "c2" })
  await expectFits(page)
})

test("a Sayla Office-only workflow names one connection and sends no target", async ({
  page,
  api,
}) => {
  integrationsApi(api)
    .on("GET", "/workspace/:ws/integrations/connections", () => ({
      data: [c1, c3, c9],
      meta: { ...meta1, from: 1, to: 3, total: 3 },
    }))
    .on("POST", "/workspace/:ws/integrations/pairs", () => ({
      status: 201,
      body: { data: { pair_id: "p9" } },
    }))
  await page.goto("/settings/integrations")
  await page.getByRole("button", { name: "Connect Odoo to NetSuite" }).click()
  const dialog = page.getByRole("dialog")
  await dialog
    .getByLabel(/Source connection/)
    .selectOption({ label: "Sayla Office" })
  await expect(dialog.getByLabel("NetSuite connection")).toHaveCount(0)
  await expect(
    dialog.getByText(/Sayla Office reads its own records/)
  ).toBeVisible()
  await expect(dialog.getByLabel("Workflow").locator("option")).toHaveText([
    "Sayla Office shipped-not-invoiced report",
    "Replenishment",
  ])
  await dialog.getByLabel("Workflow").selectOption({ label: "Replenishment" })
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect
    .poll(() => api.callsTo("POST", "/workspace/:ws/integrations/pairs").length)
    .toBe(1)
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/pairs")[0]!.body
  ).toEqual({ workflow_key: "wf06_replenish", source_connection_id: "c9" })
  await expectNoRawValues(page, { allow: ["********"] })
  await expectFits(page)
})

test("the Sayla Office card connects this workspace in one click", async ({
  page,
  api,
}) => {
  integrationsApi(api)
  await page.goto("/settings/integrations")
  const card = page.getByRole("region", {
    name: "Sayla Office (this workspace)",
  })
  await card
    .getByRole("button", { name: "Use Sayla Office in workflows" })
    .click()
  await expect
    .poll(
      () =>
        api.callsTo("POST", "/workspace/:ws/integrations/connections/:id/test")
          .length
    )
    .toBe(1)
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/connections")[0]!.body
  ).toEqual({ provider: "office", label: "Sayla Office", config: {} })
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/connections/:id/test")[0]!
      .path
  ).toMatch(/\/connections\/c2\/test$/)
  await expect(
    card.getByText(/Sayla Office is ready for workflows/)
  ).toBeVisible()
  await expect(
    card.getByRole("button", { name: "Use Sayla Office in workflows" })
  ).toHaveCount(0)
  await expectNoRawValues(page, { allow: ["********"] })
  await expectFits(page)
})

test("with its connection made, the Sayla Office card offers no button", async ({
  page,
  api,
}) => {
  integrationsApi(api).on(
    "GET",
    "/workspace/:ws/integrations/connections",
    () => ({
      data: [c1, c9],
      meta: { ...meta1, from: 1, to: 2, total: 2 },
    })
  )
  await page.goto("/settings/integrations")
  const card = page.getByRole("region", {
    name: "Sayla Office (this workspace)",
  })
  await expect(
    card.getByText(/Sayla Office is ready for workflows/)
  ).toBeVisible()
  await expect(card.getByRole("button")).toHaveCount(0)
  await expectFits(page)
})

// ZW7 (contracts §12.11) and ZW5 (§12.10): purchases and stock checks may target Zoho Inventory;
// reports keep NetSuite.
test("WF-01 and stock checks may target a Zoho connection; reports may not", async ({
  page,
  api,
}) => {
  integrationsApi(api).on("POST", "/workspace/:ws/integrations/pairs", () => ({
    status: 201,
    body: { data: { pair_id: "p9" } },
  }))
  await page.goto("/settings/integrations")
  await addZoho(page)
  await expect(page.getByText("Connection added.")).toBeVisible()
  await page.getByRole("button", { name: "Connect Odoo to NetSuite" }).click()
  const dialog = page.getByRole("dialog")
  const zoho = (label: string) =>
    dialog.getByLabel(label).locator("option", { hasText: "Zoho test" })
  await expect(
    zoho("Target connection (NetSuite, Zoho or ERPNext)")
  ).toHaveCount(1)
  await dialog
    .getByLabel("Workflow")
    .selectOption({ label: "Odoo vs NetSuite reports" })
  await expect(zoho("NetSuite connection")).toHaveCount(0)
  await dialog.getByLabel("Workflow").selectOption("wf04_stock")
  await expect(zoho("Compared connection (NetSuite or Zoho)")).toHaveCount(1)
  await dialog
    .getByLabel("Workflow")
    .selectOption({ label: "Purchase approvals" })
  const target = dialog.getByLabel(
    "Target connection (NetSuite, Zoho or ERPNext)"
  )
  await target.selectOption({ label: "Zoho test" })
  await dialog.getByRole("button", { name: "Save" }).click()
  await expect
    .poll(() => api.callsTo("POST", "/workspace/:ws/integrations/pairs").length)
    .toBe(1)
  expect(
    api.callsTo("POST", "/workspace/:ws/integrations/pairs")[0]!.body
  ).toMatchObject({
    workflow_key: "wf01_purchase",
    target_connection_id: "c2",
  })
  await expectFits(page)
})

test("a disconnected Sayla Office connection is shown as such on its card", async ({
  page,
  api,
}) => {
  integrationsApi(api).on(
    "GET",
    "/workspace/:ws/integrations/connections",
    () => ({
      data: [c1, { ...c9, status: "disconnected" }],
      meta: { ...meta1, from: 1, to: 2, total: 2 },
    })
  )
  await page.goto("/settings/integrations")
  const card = page.getByRole("region", {
    name: "Sayla Office (this workspace)",
  })
  await expect(
    card.getByText(/Sayla Office is disconnected, so workflows cannot use it/)
  ).toBeVisible()
  await expect(card.getByText(/ready for workflows/)).toHaveCount(0)
  await expect(card.getByRole("button")).toHaveCount(0)
  await expectFits(page)
})
