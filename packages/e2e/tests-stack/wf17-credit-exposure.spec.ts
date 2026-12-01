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

// WF-17 group credit exposure against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The
// fake provider's open documents (apps/api/src/workflows/wf17_credit_exposure/fake_rows.rs): Odoo
// customer 7 "Duka Bora Ltd" owes order S00003 (1000.00 KES to invoice) and invoice INV/2026/0005
// (1160.50 KES), Odoo limit 2000.00; ERPNext "CUST-0001" owes ACC-SINV-2026-00001 (500.00 KES),
// order SAL-ORD-2026-00002 (800.00 KES, half billed) and ACC-SINV-2026-00002 (120.00 USD).
// Group exposure: 3060.50 KES and 120.00 USD.

// The registry save is a full replace, so the two viewports (run in parallel) use two workspaces.
const AFM = () => cred("office (AFM)", "owner")
const RUAHA = () => cred("office (RUAHA)", "admin")
const mobile = () => test.info().project.name.endsWith("mobile")
const owner = () => (mobile() ? RUAHA() : AFM())
const outsider = () => (mobile() ? AFM() : RUAHA())

type Entity = {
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

test("set a group credit limit and see Duka Bora is over it across two ERPs", async ({
  page,
  request,
}) => {
  const tag = unique()
  const api = await apiAs(request, owner())
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  // One group customer confirmed by hand on this run's two entities. No party scan: the WF-11
  // spec scans the same fake customers in this workspace at the same time.
  const ids = await api.get<(Entity & { id: string })[]>(
    api.ws("/group/entities")
  )
  const id = (name: string) => ids.find((e) => e.legal_name === name)!.id
  const label = `Duka Bora ${tag}`
  const { party_id: party } = await api.post<{ party_id: string }>(
    api.ws("/group/parties"),
    {
      kind: "customer",
      label,
      links: [
        { entity_id: id(retail), ext_id: "7" },
        { entity_id: id(dist), ext_id: "CUST-0001" },
      ],
    }
  )

  await loginOffice(page, owner())
  // Group credit: set 3000.00 KES and check.
  await page.goto(`${urls.office}/integrations/credit`)
  await expect(
    page.getByRole("heading", { name: "Group credit", level: 1 })
  ).toBeVisible()
  await page.getByLabel("Find a customer").fill(label)
  await page.getByRole("link", { name: label }).click()
  const limits = page.getByRole("form", { name: "Group credit limit" })
  await expect(limits.getByText("No limit set.")).toBeVisible()
  await limits.getByRole("button", { name: "Add a currency" }).click()
  await limits.getByLabel("Currency").fill("KES")
  await limits.getByLabel("Limit").fill("3000.00")
  await limits.getByRole("button", { name: "Save limits" }).click()
  await expect(page.getByText("Limits saved.")).toBeVisible()

  await page.getByRole("button", { name: "Check exposure now" }).click()
  const result = page.getByRole("region", { name: "Exposure" })
  const age = result.getByTestId("entity-age")
  for (const name of [retail, dist])
    await expect(
      age.getByRole("listitem").filter({ hasText: name })
    ).toContainText("data as of", { timeout: 30_000 })
  const cur = result.getByRole("list", { name: "Exposure per currency" })
  await expect(cur).toContainText("Open 3060.50 KES · group limit 3000.00 KES")
  await expect(cur.getByText("Over the limit")).toBeVisible()
  const kes = cur.getByRole("list", { name: "Per entity" }).first()
  await expect(
    kes.getByRole("listitem").filter({ hasText: retail })
  ).toContainText("invoices 1160.50 · orders 1000.00")
  await expect(
    kes.getByRole("listitem").filter({ hasText: retail })
  ).toContainText("limit in the ERP 2000.00")
  await expect(
    kes.getByRole("listitem").filter({ hasText: dist })
  ).toContainText("invoices 500.00 · orders 400.00")
  await expect(cur).toContainText("Open 120.00 USD")
  await expect(cur.getByText("No group limit")).toBeVisible()
  await expectNoRawValues(page)

  // Another workspace never sees the run, the limit or the party.
  const other = await apiAs(request, outsider())
  const runs = await api.post<{ group_run_id: string }>(
    api.ws("/workflows/credit-exposure/runs"),
    { party_id: party }
  )
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/credit-exposure/runs/${runs.group_run_id}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/group/parties/${party}/credit-limits`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/workflows/credit-exposure/runs"),
      { party_id: party }
    )
  ).toBe(404)
})
