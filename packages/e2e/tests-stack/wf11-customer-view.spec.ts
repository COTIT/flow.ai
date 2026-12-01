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
import { expectNoRawValues } from "../src/test"

// WF-11 customer view against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's fixed customers and documents (apps/api/src/workflows/wf11_customer_view/fake_rows.rs):
// Odoo customer 7 "Duka Bora Ltd" and ERPNext "CUST-0001" "Duka Bora" share tax id P051234567X;
// in November 2026 Odoo has order S00003 (1000.00 KES), delivery WH/OUT/00004 and invoice
// INV/2026/0005 (1160.50 KES), ERPNext has invoice ACC-SINV-2026-00001 (500.00 KES).

// The registry save is a full replace, so the two viewports (run in parallel) use two workspaces.
const AFM = () => cred("office (AFM)", "owner")
const RUAHA = () => cred("office (RUAHA)", "admin")
const mobile = () => test.info().project.name.endsWith("mobile")
const owner = () => (mobile() ? RUAHA() : AFM())
const outsider = () => (mobile() ? AFM() : RUAHA())

type Entity = {
  id: string
  connection_id: string
  scope_ref: string
  legal_name: string
  functional_currency_ref: string
  status: string
}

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
  // The fake provider passes every probe, so both connections become active.
  for (const c of [odoo.connection_id, erp.connection_id])
    await api.post(api.ws(`/integrations/connections/${c}/test`), {})
  const keep = (await api.get<Entity[]>(api.ws("/group/entities"))).map(
    ({
      connection_id,
      scope_ref,
      legal_name,
      functional_currency_ref,
      status,
    }) => ({
      connection_id,
      scope_ref,
      legal_name,
      functional_currency_ref,
      status,
    })
  )
  await api.post(api.ws("/group/entities"), {
    entities: [
      ...keep,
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

test("find the same customer in two ERPs, confirm it, and see what we shipped and billed", async ({
  page,
  request,
}) => {
  const tag = unique()
  const api = await apiAs(request, owner())
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  await loginOffice(page, owner())
  await page.goto(`${urls.office}/customers/group`)
  await expect(
    page.getByRole("heading", { name: "Group customers", level: 1 })
  ).toBeVisible()
  await page.getByRole("button", { name: "Find matches now" }).click()
  await expect(page.getByText(/Sayla is reading customer lists/)).toBeVisible()
  // The worker reads both fake customer lists and suggests the shared tax id in SQL.
  const duka = page.getByRole("link", { name: /Duka Bora/ })
  await expect(async () => {
    await page.reload()
    await expect(duka).toContainText("to confirm", { timeout: 2_000 })
  }).toPass({ timeout: 60_000 })
  await expectNoRawValues(page)

  await duka.click()
  await expect(page.getByRole("heading", { name: "Duka Bora" })).toBeVisible()
  const links = page.getByRole("region", { name: "Records in each ERP" })
  for (const name of [retail, dist]) {
    const row = links.getByRole("listitem").filter({ hasText: name })
    await expect(row).toContainText("Same tax id")
    await row.getByRole("button", { name: "Same customer" }).click()
    await expect(row).toContainText("Confirmed")
  }

  await page.getByLabel("From", { exact: true }).fill("2026-11-01")
  await page.getByLabel("To", { exact: true }).fill("2026-11-30")
  await page.getByRole("button", { name: "Show documents" }).click()
  const result = page.getByRole("region", { name: "Customer view" })
  await expect(result.getByText("Done", { exact: true })).toBeVisible({
    timeout: 30_000,
  })
  const age = result.getByTestId("entity-age")
  for (const name of [retail, dist])
    await expect(
      age.getByRole("listitem").filter({ hasText: name })
    ).toContainText("data as of")
  await expect(result.getByRole("cell", { name: "1160.50 KES" })).toBeVisible()
  await expect(result.getByRole("cell", { name: "1000.00 KES" })).toBeVisible()
  await expect(result.getByRole("cell", { name: "500.00 KES" })).toBeVisible()
  const timeline = result.getByRole("list", { name: "Documents" })
  await expect(timeline).toContainText("INV/2026/0005")
  await expect(timeline).toContainText("ACC-SINV-2026-00001")
  await expect(timeline).toContainText("WH/OUT/00004")
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectNoRawValues(page)

  // Another workspace never sees the run or the party.
  const runs = await api.get<{ group_run_id: string; party_id: string }[]>(
    api.ws("/workflows/customer-view/runs?page_size=5")
  )
  const run = runs[0]!
  const other = await apiAs(request, outsider())
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/customer-view/runs/${run.group_run_id}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/workflows/customer-view/runs"),
      { party_id: run.party_id, date_from: "2026-11-01", date_to: "2026-11-30" }
    )
  ).toBe(404)
})
