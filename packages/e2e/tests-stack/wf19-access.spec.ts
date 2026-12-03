import type { APIRequestContext } from "@playwright/test"

import {
  apiAs,
  cred,
  expect,
  loginOffice,
  test,
  unique,
  urls,
  type Api,
} from "../src/stack"
import { freshWorkspace } from "../src/accounting"
import { expectNoRawValues } from "../src/test"

// WF-19 access review against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's users (apps/api/src/workflows/wf19_access_review/fake_rows.rs): Odoo Jane Achieng
// (user 7, group 12), Peter Otieno (archived, group 12), Mary Wanjiru (Odoo only); ERPNext
// jane@group.co.ke and peter@group.co.ke ("Accounts Manager"), tom@group.co.ke (ERPNext only).
// Rule: Odoo group 12 ("Creates vendor") + ERPNext "Accounts Manager" ("Approves payment").

// Each test runs in its own fresh workspace; the seeded AFM owner is only the outsider.
const outsider = () => cred("office (AFM)", "owner")

/** Two fake ERP connections (Odoo, ERPNext) and one group entity on each. */
async function entities(api: Api, tag: string) {
  const odoo = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "odoo",
      label: `Odoo ${tag}`,
      config: { base_url: "https://odoo.e2e.test", database: null },
      secrets: { api_key: `key-${tag}` },
    }
  )
  const erp = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "erpnext",
      label: `ERPNext ${tag}`,
      config: {
        base_url: "https://erp.e2e.test",
        api_key: "1a2b3c4d5e6f7a8",
        company: `Dist ${tag}`,
      },
      secrets: { api_secret: `secret-${tag}` },
    }
  )
  for (const c of [odoo.connection_id, erp.connection_id])
    await api.post(api.ws(`/integrations/connections/${c}/test`), {})
  await api.post(api.ws("/group/entities"), {
    entities: [
      {
        connection_id: odoo.connection_id,
        scope_ref: "1",
        legal_name: `Retail ${tag}`,
        functional_currency_ref: "KES",
      },
      {
        connection_id: erp.connection_id,
        scope_ref: `Dist ${tag}`,
        legal_name: `Distribution ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
}

async function status(
  request: APIRequestContext,
  token: string,
  method: "GET" | "POST",
  path: string,
  data?: unknown
) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}` },
    data,
  })
  return r.status()
}

const isRunPost = (r: { url(): string; request(): { method(): string } }) =>
  r.url().endsWith("/workflows/access-review/runs") &&
  r.request().method() === "POST"

test("set rights, confirm a person across two ERPs and see the conflict", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf19")
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/access`)
  await expect(
    page.getByRole("heading", { name: "Access review", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("No review yet")).toBeVisible()

  // Rights and the rule, through the form.
  const form = page.getByRole("region", { name: "Rights and rules" })
  for (const [label, entity, group] of [
    ["Creates vendor", retail, "12"],
    ["Approves payment", dist, "Accounts Manager"],
  ] as const) {
    await form.getByRole("button", { name: "Add right" }).click()
    await form.getByLabel("Right", { exact: true }).last().fill(label)
    await form.getByRole("button", { name: "Add group" }).last().click()
    await form.getByLabel("Entity", { exact: true }).last().selectOption(entity)
    await form.getByLabel("Group or role id").last().fill(group)
  }
  await form.getByRole("button", { name: "Add rule" }).click()
  await form.getByLabel("First right").selectOption("Creates vendor")
  await form.getByLabel("Second right").selectOption("Approves payment")
  await form.getByLabel("Rule name").fill("Vendor and payment")
  await form.getByRole("button", { name: "Save rights" }).click()
  await expect(form.getByText("Rights saved.")).toBeVisible()

  // First review: Jane and Peter are suggested; nobody is reviewed before a person confirms.
  const posted = page.waitForResponse(isRunPost)
  await page.getByRole("button", { name: "Review access" }).click()
  expect((await posted).status()).toBe(202)
  const result = page.getByRole("region", { name: "Review result" })
  for (const name of [retail, dist])
    await expect(
      result
        .getByTestId("entity-age")
        .getByRole("listitem")
        .filter({ hasText: name })
    ).toContainText("data as of", { timeout: 30_000 })
  const people = page.getByRole("region", { name: "People to confirm" })
  const jane = people.getByRole("listitem").filter({ hasText: "Jane Achieng" })
  await expect(jane.first()).toBeVisible({ timeout: 15_000 })
  await expect(people.getByText("Peter Otieno")).toBeVisible()
  await expect(people.getByText("Mary Wanjiru")).toHaveCount(0)

  // Confirm both of Jane's records (one per ERP).
  for (const left of [2, 1]) {
    const same = jane.getByRole("button", { name: "Same person" })
    await expect(same).toHaveCount(left)
    const decided = page.waitForResponse(
      (r) => r.url().includes("/decide") && r.request().method() === "POST"
    )
    await same.first().click()
    expect((await decided).status()).toBe(200)
  }

  // Second review: Jane holds both rights across the two ERPs; Peter is archived in Odoo.
  await expect(async () => {
    await page.reload()
    const btn = page.getByRole("button", { name: "Review access" })
    await expect(btn).not.toHaveAttribute("aria-busy", "true")
    const again = page.waitForResponse(isRunPost)
    await btn.click()
    await again
    await page.reload()
    await expect(
      page.getByRole("list", { name: "People with conflicting rights" })
    ).toContainText("Jane Achieng · Vendor and payment", { timeout: 15_000 })
  }).toPass({ timeout: 90_000 })
  const lines = page.getByRole("list", {
    name: "People with conflicting rights",
  })
  await expect(lines).not.toContainText("Peter Otieno")
  await expect(lines).toContainText(`${retail} · group 12 · user 7`)
  await expect(lines.getByText("Review case open")).toBeVisible()
  await expectNoRawValues(page)

  // Another workspace never sees the run or the rights.
  const other = await apiAs(request, outsider())
  const runs = await api.get<{ group_run_id: string }[]>(
    api.ws("/workflows/access-review/runs")
  )
  const gr = runs[0]!.group_run_id
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/access-review/runs/${gr}`)
    )
  ).toBe(404)
  const theirs = await other.get<{ rights: unknown[] }>(
    other.ws("/group/access-rights")
  )
  expect(
    JSON.stringify(theirs).includes("Vendor and payment"),
    "no foreign rules"
  ).toBe(false)
})
