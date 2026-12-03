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

// WF-20 group receivables against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's rows (apps/api/src/workflows/wf20_group_ar/fake_rows.rs, dates relative to today):
// Odoo customer 7 "Duka Bora Ltd" has open INV/2026/0005 (1160.50 KES, 15 days past due) and
// unapplied payment PBNK1/2026/00011 (500.00 KES); ERPNext "CUST-0001" has open
// ACC-SINV-2026-00001 (500.00 KES, 70 days past due) and ACC-SINV-2026-00002 (120.00 USD). So the
// Odoo payment probably pays the ERPNext invoice; the group statement is 1660.50 KES + 120.00 USD.

// Each test runs in its own fresh workspace (the registry save is a full replace); the seeded AFM
// owner is only the outsider for the cross-workspace checks.
const outsider = () => cred("office (AFM)", "owner")

type Entity = { id: string; legal_name: string }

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

test("a payment one entity received for another entity's invoice, and one group statement", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf20")
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  // One group customer confirmed by hand on this run's two entities (no party scan).
  const ids = await api.get<Entity[]>(api.ws("/group/entities"))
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

  await loginOffice(page, login)
  await page.goto(`${urls.office}/finance/group-receivables`)
  await expect(
    page.getByRole("heading", { name: "Group receivables", level: 1 })
  ).toBeVisible()
  await page.getByRole("button", { name: "Check payments now" }).click()
  const result = page.getByRole("region", { name: "Payment check" })
  const age = result.getByTestId("entity-age")
  for (const name of [retail, dist])
    await expect(
      age.getByRole("listitem").filter({ hasText: name })
    ).toContainText("data as of", { timeout: 30_000 })
  const matches = result.getByRole("list", { name: "Payments to look at" })
  await expect(matches).toContainText(
    `Payment PBNK1/2026/00011: 500.00 KES not applied, received by ${retail}`
  )
  await expect(matches).toContainText(
    `Probably for ${dist}'s invoice ACC-SINV-2026-00001`
  )
  await expect(matches.getByText("Review case open")).toBeVisible()
  await expectNoRawValues(page)

  // The statement reads the finished run: open items of both entities, aged per currency.
  await page.getByLabel("Find a customer").fill(label)
  await page.getByRole("link", { name: label }).click()
  const st = page.getByRole("region", { name: "Statement" })
  const cur = st.getByRole("list", { name: "Open invoices per currency" })
  await expect(cur).toContainText("Open 1660.50 KES")
  await expect(cur).toContainText("Open 120.00 USD")
  const kes = cur.getByRole("listitem").filter({ hasText: "Open 1660.50 KES" })
  await expect(kes.getByRole("list", { name: "Open invoices" })).toContainText(
    `${dist} · ACC-SINV-2026-00001`
  )
  await expect(kes.getByText("70 days past due")).toBeVisible()
  await expectNoRawValues(page)

  // The case is one open review case on the entity that received the money.
  const cases = await api.get<{ title: string; status: string }[]>(
    api.ws("/review-cases?workflow_key=wf20_group_ar")
  )
  expect(cases.map((c) => c.status)).toEqual(["open"])

  // Another workspace never sees the run, the statement or the party.
  const other = await apiAs(request, outsider())
  const runs = await api.post<{ group_run_id: string }>(
    api.ws("/workflows/group-ar/runs"),
    { party_id: party }
  )
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/group-ar/runs/${runs.group_run_id}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/group-ar/statements/${party}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/workflows/group-ar/runs"),
      { party_id: party }
    )
  ).toBe(404)
})
