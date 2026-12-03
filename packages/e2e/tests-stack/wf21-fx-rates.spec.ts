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

// WF-21 exchange-rate check against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The
// fake provider's rates (apps/api/src/workflows/wf21_fx_rates/fake_rows.rs), dated the asked day:
// Odoo (KES company) 1 KES = 0.008 USD / 0.007 EUR / 1.2 JPY; ERPNext 1 USD = 125 KES,
// 1 EUR = 140 KES, 1 KES = 1.212 JPY, 1 GBP = 160 KES. So USD agrees, EUR differs by 2.0408 %,
// JPY by about 1 %, GBP is missing in Odoo.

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

async function status(request: APIRequestContext, token: string, path: string) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    method: "GET",
    headers: { Authorization: `Bearer ${token}` },
  })
  return r.status()
}

const isRunPost = (r: { url(): string; request(): { method(): string } }) =>
  r.url().endsWith("/workflows/fx-rates/runs") &&
  r.request().method() === "POST"

test("check rates across two ERPs, see a difference with its case, then widen the tolerance", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf21")
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/fx-rates`)
  await expect(
    page.getByRole("heading", { name: "Exchange rates", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("No rate check yet")).toBeVisible()
  await page.getByLabel("Rate date").fill("2026-11-30")

  const posted = page.waitForResponse(isRunPost)
  await page.getByRole("button", { name: "Check rates" }).click()
  expect((await posted).status()).toBe(202)
  const result = page.getByRole("region", { name: "Rate check result" })
  for (const name of [retail, dist])
    await expect(
      result
        .getByTestId("entity-age")
        .getByRole("listitem")
        .filter({ hasText: name })
    ).toContainText("data as of", { timeout: 30_000 })
  const pairs = result.getByRole("list", { name: "Rates per currency pair" })
  const eur = pairs.getByRole("listitem").filter({ hasText: "1 EUR in KES" })
  await expect(eur.first()).toContainText("Spread 2.0408 %", {
    timeout: 15_000,
  })
  await expect(eur.first()).toContainText("142.8571428571428571")
  await expect(eur.first().getByText("Review case open")).toBeVisible()
  const gbp = pairs.getByRole("listitem").filter({ hasText: "1 GBP in KES" })
  await expect(gbp.first()).toContainText("No rate for this date")
  const usd = pairs.getByRole("listitem").filter({ hasText: "1 USD in KES" })
  await expect(usd.first().getByText("Same")).toBeVisible()
  await expectNoRawValues(page)

  // A 3 % tolerance on EUR/KES, then check again: EUR is within it, its case resolved.
  const form = page.getByRole("region", { name: "Tolerances" })
  await form.getByRole("button", { name: "Add pair" }).click()
  await form.getByLabel("Base currency").last().fill("EUR")
  await form.getByLabel("Quote currency").last().fill("KES")
  await form.getByLabel("Tolerance %").last().fill("3")
  await form.getByRole("button", { name: "Save tolerances" }).click()
  await expect(form.getByText("Tolerances saved.")).toBeVisible()

  await expect(async () => {
    await page.reload()
    await page.getByLabel("Rate date").fill("2026-11-30")
    const btn = page.getByRole("button", { name: "Check rates" })
    await expect(btn).not.toHaveAttribute("aria-busy", "true")
    const again = page.waitForResponse(isRunPost)
    await btn.click()
    await again
    await page.reload()
    await expect(
      page
        .getByRole("list", { name: "Rates per currency pair" })
        .getByRole("listitem")
        .filter({ hasText: "1 EUR in KES" })
        .first()
    ).toContainText("Within tolerance", { timeout: 15_000 })
  }).toPass({ timeout: 90_000 })
  const cases = await api.get<{ status: string }[]>(
    api.ws("/review-cases?workflow_key=wf21_fx_rates")
  )
  expect(cases.some((c) => c.status === "resolved_verified")).toBe(true)
  await expectNoRawValues(page)

  // Another workspace never sees the run or the tolerances.
  const other = await apiAs(request, outsider())
  const runs = await api.get<{ group_run_id: string }[]>(
    api.ws("/workflows/fx-rates/runs")
  )
  const gr = runs[0]!.group_run_id
  expect(
    await status(
      request,
      other.token,
      other.ws(`/workflows/fx-rates/runs/${gr}`)
    )
  ).toBe(404)
  const theirs = await other.get<unknown[]>(other.ws("/group/fx-tolerances"))
  expect(JSON.stringify(theirs).includes("EUR"), "no foreign tolerances").toBe(
    false
  )
})
