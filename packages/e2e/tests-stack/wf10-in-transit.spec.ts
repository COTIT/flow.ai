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

// WF-10 intercompany in-transit against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The
// fake provider's shipments and receipts (apps/api/src/workflows/wf10_in_transit/fake_rows.rs),
// dated back from the cut-off: Odoo ships to partner "9", ERPNext receives from "SUP-RETAIL" with
// the Odoo picking as supplier delivery note. With products 17 ↔ ITEM-001 and 18 ↔ ITEM-002 linked:
// WH/OUT/00021 partly received and late (case), 00022 not received, 00023 over-received (case),
// 00024 named by two receipts, 00025 not a group item, 00026 received.

// The test runs in its own fresh workspace; the seeded AFM owner is only the outsider.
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
  return api.get<Entity[]>(api.ws("/group/entities"))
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

test("set who ships to whom and see what is on the way between two ERPs", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf10")
  const list = await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`
  const id = (name: string) => list.find((e) => e.legal_name === name)!.id

  // Setup through the API: each entity names the other, and two group items.
  await api.post(api.ws(`/group/entities/${id(retail)}/counterparties`), {
    counterparties: [{ counterparty_entity_id: id(dist), partner_ext_id: "9" }],
  })
  await api.post(api.ws(`/group/entities/${id(dist)}/counterparties`), {
    counterparties: [
      { counterparty_entity_id: id(retail), partner_ext_id: "SUP-RETAIL" },
    ],
  })
  for (const [label, a, b] of [
    ["Maize flour 2kg", "17", "ITEM-001"],
    ["Cooking oil 1L", "18", "ITEM-002"],
  ])
    await api.post(api.ws("/group/parties"), {
      kind: "item",
      label: `${label} ${tag}`,
      links: [
        { entity_id: id(retail), ext_id: a },
        { entity_id: id(dist), ext_id: b },
      ],
    })

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/in-transit`)
  await expect(
    page.getByRole("heading", { name: "In transit", level: 1 })
  ).toBeVisible()

  // The rule: Retail ships to Distribution; the receipt reference is the shipment number.
  const rules = page.getByRole("form", { name: "Who ships to whom" })
  await expect(rules.getByText("No rule yet.")).toBeVisible()
  await rules.getByRole("button", { name: "Add a direction" }).click()
  await rules.getByLabel("Shipped by").selectOption({ label: retail })
  await rules.getByLabel("Received by").selectOption({ label: dist })
  await expect(rules.getByLabel("Receipt reference")).toHaveValue("{shipment}")
  await rules.getByRole("button", { name: "Save rules" }).click()
  await expect(page.getByText("Rules saved.")).toBeVisible()

  await page
    .getByRole("form", { name: "Check what is on the way" })
    .getByRole("button", { name: "Check now" })
    .click()
  const result = page.getByRole("region", { name: "In transit" })
  const age = result.getByTestId("entity-age")
  for (const name of [retail, dist])
    await expect(
      age.getByRole("listitem").filter({ hasText: name })
    ).toContainText("data as of", { timeout: 30_000 })
  await expect(
    result.getByText(
      "1 lines are late. Each late shipment has a review case on the receiving entity."
    )
  ).toBeVisible()
  const lines = result.getByRole("list", { name: "Shipped lines" })
  const row = (shipment: string) =>
    lines.getByRole("listitem").filter({ hasText: shipment })
  await expect(row("WH/OUT/00021")).toContainText(
    "Shipped 10 · received 6 · open 4"
  )
  await expect(row("WH/OUT/00021")).toContainText("12 days in transit")
  await expect(
    row("WH/OUT/00021").getByText("Late", { exact: true })
  ).toBeVisible()
  await expect(row("WH/OUT/00021").getByText("Review case open")).toBeVisible()
  await expect(row("WH/OUT/00022").getByText("Not received")).toBeVisible()
  await expect(
    row("WH/OUT/00023").getByText("More received than shipped")
  ).toBeVisible()
  await expect(row("WH/OUT/00023").getByText("Review case open")).toBeVisible()
  await expect(row("WH/OUT/00024").getByText("Several receipts")).toBeVisible()
  await expect(row("WH/OUT/00025")).toContainText("Not linked to a group item")
  await expect(
    row("WH/OUT/00026").getByText("Received", { exact: true })
  ).toBeVisible()
  await expectNoRawValues(page)

  // The counts filter asks the API for one state.
  await result.getByRole("button", { name: "Several receipts · 1" }).click()
  await expect(lines.getByRole("listitem")).toHaveCount(1)

  // Another workspace never sees the run or the rules, and cannot use these entities.
  const runs = await api.get<{ group_run_id: string }[]>(
    api.ws("/workflows/in-transit/runs")
  )
  const other = await apiAs(request, outsider())
  expect(
    await status(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/in-transit/runs/${runs[0]!.group_run_id}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/group/in-transit-rules"),
      {
        rules: [
          {
            entity_id: id(retail),
            counterparty_entity_id: id(dist),
            link_rule: "sayla_link",
          },
        ],
      }
    )
  ).toBe(422)
  expect(
    await status(
      request,
      other.token,
      "POST",
      other.ws("/workflows/in-transit/runs"),
      { entity_id: id(retail) }
    )
  ).toBe(422)
})
