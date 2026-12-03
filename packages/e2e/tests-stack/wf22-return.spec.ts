import type { APIRequestContext } from "@playwright/test"

import {
  allowLater,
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

// WF-22 customer returns against the real API (INTEGRATIONS_PROVIDERS=fake). The fake provider's
// invoice (apps/api/src/workflows/wf22_return/read.rs): 1042 "INV/2026/1042" to customer 77, KES,
// line 10421 Maize 50kg 30 × 33.335 and line 10422 Beans 25kg 4 × 80.25. Shop (Odoo company 1)
// sold it, Depot (company 2 of the same Odoo) holds the stock. Both ERP writes wait for live gate
// W2-L13, so the draft is built and checked here and the API refuses the submit readably; the
// receipt → credit dependency is covered by the API engine tests against the documented ERPNext
// contract.

const outsider = () => cred("office (AFM)", "owner")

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
  return { code: r.status(), body: await r.json().catch(() => ({})) }
}

/** Shop sells, Depot holds the stock: two companies of one Odoo; Depot knows Shop as partner 88. */
async function group(api: Api, tag: string) {
  const odoo = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "odoo",
      label: `Odoo ${tag}`,
      config: { base_url: "https://odoo.e2e.test", database: null },
      secrets: { api_key: `key-${tag}` },
    }
  )
  await api.post(
    api.ws(`/integrations/connections/${odoo.connection_id}/test`),
    {}
  )
  await api.post(api.ws("/group/entities"), {
    entities: [
      {
        connection_id: odoo.connection_id,
        scope_ref: "1",
        legal_name: `Shop ${tag}`,
        functional_currency_ref: "KES",
      },
      {
        connection_id: odoo.connection_id,
        scope_ref: "2",
        legal_name: `Depot ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
  const ents = await api.get<{ id: string; legal_name: string }[]>(
    api.ws("/group/entities")
  )
  const id = (n: string) => ents.find((e) => e.legal_name === n)!.id
  const shop = id(`Shop ${tag}`)
  const depot = id(`Depot ${tag}`)
  await api.post(api.ws(`/group/entities/${depot}/counterparties`), {
    counterparties: [{ counterparty_entity_id: shop, partner_ext_id: "88" }],
  })
  return { shop, depot }
}

// The deliberate refusal hits a URL with ids made at run time: allowed, exactly, just before it.
const late = allowLater()
test.use({
  // eslint-disable-next-line no-empty-pattern -- Playwright reads fixture deps from the pattern
  allow: async ({}, use) => use(late.allow),
})

test("a return from an invoice becomes a checked draft; the credit waits for the goods and the gate", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf22")
  const { shop, depot } = await group(api, tag)

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/returns`)
  await expect(
    page.getByRole("heading", { name: "Customer returns", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("No return yet")).toBeVisible()
  const form = page.getByRole("form", { name: "New return" })
  await form.getByLabel("Sold by").selectOption({ label: `Shop ${tag} · Odoo` })
  await form
    .getByLabel("Goods go back to")
    .selectOption({ label: `Depot ${tag} · Odoo` })
  await form.getByLabel("Invoice number").fill("1042")
  await form.getByLabel("Item or invoice line 1").fill("Maize 50kg")
  await form.getByLabel("Quantity 1").fill("10")
  await form.getByRole("button", { name: "Add another item" }).click()
  await form.getByLabel("Item or invoice line 2").fill("Beans 25kg")
  await form.getByLabel("Quantity 2").fill("1")
  await form
    .getByRole("button", { name: "Check invoice and save draft" })
    .click()
  await expect(page.getByText(/Draft saved/)).toBeVisible()

  // Quantities and the credit come from the API (SQL): 10 × 33.335 + 1 × 80.25.
  const card = page.getByTestId("return-proposal").first()
  await expect(
    card.getByRole("heading", { name: "Return from invoice INV/2026/1042" })
  ).toBeVisible()
  await expect(card.getByText("Maize 50kg: 10 of 30")).toBeVisible()
  await expect(card.getByText("Beans 25kg: 1 of 4")).toBeVisible()
  await expect(card.getByText("Credit note total KES 413.60")).toBeVisible()
  const steps = card.getByTestId("return-step")
  await expect(steps.nth(0)).toContainText(
    `Return receipt · Depot ${tag} · Odoo`
  )
  await expect(steps.nth(1)).toContainText(`Credit note · Shop ${tag} · Odoo`)
  await expect(steps.nth(1)).toContainText("Waits for the goods")
  await expectNoRawValues(page)

  // Writing returns is not verified live yet: the refusal reads as a sentence, the draft stays.
  const [draft] = await api.get<{ id: string; amount: string }[]>(
    api.ws("/workflows/returns")
  )
  expect(draft!.amount).toBe("413.60")
  late.add(
    `${urls.office}/v1${api.ws(`/workflows/returns/${draft!.id}/submit`)}`,
    422
  )
  await card.getByRole("button", { name: "Send for approval" }).click()
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Send for approval" })
    .click()
  await expect(
    page.getByText("Writing to Odoo for this workflow is not verified yet.")
  ).toBeVisible()
  await expect(card.getByText("Draft")).toBeVisible()
  await expectNoRawValues(page)

  // More than invoiced is refused by the API; nothing new is stored.
  const lines = [{ invoice_line_ext_id: "10421", qty: "31" }]
  const body = {
    sale_entity_id: shop,
    stock_entity_id: depot,
    invoice_ext_id: "1042",
    lines,
  }
  const over = await status(
    request,
    api.token,
    "POST",
    api.ws("/workflows/returns"),
    body
  )
  expect(over.code).toBe(422)
  expect(over.body.errors["lines.0.qty"][0]).toBe(
    "This is more than was invoiced and not yet returned."
  )

  // Another workspace never sees the proposal and cannot use these entities.
  const other = await apiAs(request, outsider())
  expect(
    (
      await status(
        request,
        other.token,
        "GET",
        other.ws(`/workflows/returns/${draft!.id}`)
      )
    ).code
  ).toBe(404)
  expect(
    (
      await status(
        request,
        other.token,
        "POST",
        other.ws(`/workflows/returns/${draft!.id}/submit`),
        { target_entity_ids: [shop, depot] }
      )
    ).code
  ).toBe(404)
  expect(
    (
      await status(
        request,
        other.token,
        "POST",
        other.ws("/workflows/returns"),
        body
      )
    ).code
  ).toBe(404)
})
