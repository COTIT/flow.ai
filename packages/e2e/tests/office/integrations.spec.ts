import { expectNoRawValues } from "../../src/test"
import {
  c3,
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

test.describe("CONTROL 360 connection (contracts §15)", () => {
  const add = async (page: import("@playwright/test").Page) => {
    await page.goto("/settings/integrations")
    await page.getByRole("button", { name: "Add connection" }).click()
    const dialog = page.getByRole("dialog")
    await dialog.getByLabel("System").selectOption("control_360")
    await dialog.getByLabel("Name").fill("CONTROL main")
    await dialog
      .getByLabel("CONTROL address")
      .fill("https://api.control.example.com")
    await dialog
      .getByLabel("CONTROL workspace ID")
      .fill("6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b")
    return dialog
  }

  test("sign in once sends email and password once, then only the mask shows", async ({
    page,
    api,
  }) => {
    integrationsApi(api)
    const dialog = await add(page)
    await expect(dialog.getByText(/user just for Sayla/)).toBeVisible()
    await expect(dialog.getByText(/Verzo/)).toHaveCount(0)
    await dialog.getByLabel("Sign in once").check()
    await expect(dialog.getByLabel("CONTROL token")).toHaveCount(0)
    await expect(dialog.getByLabel("CONTROL password")).toHaveAttribute(
      "type",
      "password"
    )
    await expect(dialog.getByText(/password is never stored/)).toBeVisible()
    await dialog.getByLabel("CONTROL user email").fill("bot@example.com")
    await dialog.getByLabel("CONTROL password").fill("pw-very-secret")
    await expectFits(page)
    await dialog.getByRole("button", { name: "Save" }).click()

    await expect(page.getByText("Connection added.")).toBeVisible()
    const call = api.callsTo(
      "POST",
      "/workspace/:ws/integrations/connections"
    )[0]!
    expect(call.body).toEqual({
      provider: "control_360",
      label: "CONTROL main",
      config: {
        base_url: "https://api.control.example.com",
        workspace_id: "6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b",
      },
      secrets: {
        api_key: JSON.stringify({
          email: "bot@example.com",
          password: "pw-very-secret",
        }),
      },
      credential_expires_at: null,
    })
    expect(call.path).not.toContain("pw-very-secret")
    await expect(page.getByText("CONTROL main")).toBeVisible()
    await expect(page.getByText("CONTROL 360")).toBeVisible()
    await expect(page.getByText("CONTROL token:")).toBeVisible()
    expect(await page.content()).not.toContain("pw-very-secret")
    await expectNoRawValues(page, { allow: ["********"] })
    await expectFits(page)
  })

  test("paste a token sends it as the api_key secret", async ({
    page,
    api,
  }) => {
    integrationsApi(api)
    const dialog = await add(page)
    await expect(dialog.getByLabel("Paste a token")).toBeChecked()
    await expect(dialog.getByLabel("CONTROL token")).toHaveAttribute(
      "type",
      "password"
    )
    await dialog.getByLabel("CONTROL token").fill("42|ctrlTokenABC")
    await dialog.getByRole("button", { name: "Save" }).click()
    await expect(page.getByText("Connection added.")).toBeVisible()
    expect(
      api.callsTo("POST", "/workspace/:ws/integrations/connections")[0]!.body
    ).toMatchObject({
      provider: "control_360",
      secrets: { api_key: "42|ctrlTokenABC" },
    })
    expect(await page.content()).not.toContain("42|ctrlTokenABC")
  })

  test.describe("refused sign-in", () => {
    test.use({
      allow: {
        responses: [
          { url: "/v1/workspace/w1/integrations/connections", status: 422 },
        ],
      },
    })
    test("shows CONTROL's refusal next to the email, in words", async ({
      page,
      api,
    }) => {
      integrationsApi(api).on(
        "POST",
        "/workspace/:ws/integrations/connections",
        () => ({
          status: 422,
          body: {
            message: "CONTROL refused the email or password.",
            errors: {
              "secrets.api_key": ["CONTROL refused the email or password."],
              "config.workspace_id": [
                "The workspace id must be a CONTROL workspace UUID.",
              ],
            },
          },
        })
      )
      const dialog = await add(page)
      await dialog.getByLabel("Sign in once").check()
      await dialog.getByLabel("CONTROL user email").fill("bot@example.com")
      await dialog.getByLabel("CONTROL password").fill("wrong")
      await dialog.getByRole("button", { name: "Save" }).click()
      await expect(
        dialog.getByText("CONTROL refused the email or password.")
      ).toBeVisible()
      await expect(
        dialog.getByText("The workspace id must be a CONTROL workspace UUID.")
      ).toBeVisible()
      await expectNoRawValues(page)
      await expectFits(page)
    })
  })
})
