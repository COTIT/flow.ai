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

// WF-13 intercompany bills against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's rows (apps/api/src/workflows/wf13_ic_bill/fake_rows.rs): Odoo partner 9 has posted
// invoice INV/2026/0041 (product 3: 10 × 100.00, product 4: 2 × 80.25; 1160.50 KES) and credit
// note RINV/2026/0002. Bills go to an ERPNext entity; writes wait for live gate W2-L7, so the
// screen tells the person to key the draft by hand and the API refuses the submit readably.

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

/** Odoo HQ (company 1) invoices ERPNext Mfg; counterparties both ways; an active WF-13 pair. */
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
  const erp = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "erpnext",
      label: `ERPNext ${tag}`,
      config: {
        base_url: "https://erp.e2e.test",
        api_key: "1a2b3c4d5e6f7a8",
        company: `Mfg ${tag}`,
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
        legal_name: `HQ ${tag}`,
        functional_currency_ref: "KES",
      },
      {
        connection_id: erp.connection_id,
        scope_ref: `Mfg ${tag}`,
        legal_name: `Mfg ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
  const ents = await api.get<{ id: string; legal_name: string }[]>(
    api.ws("/group/entities")
  )
  const id = (n: string) => ents.find((e) => e.legal_name === n)!.id
  const hq = id(`HQ ${tag}`)
  const mfg = id(`Mfg ${tag}`)
  await api.post(api.ws(`/group/entities/${hq}/counterparties`), {
    counterparties: [{ counterparty_entity_id: mfg, partner_ext_id: "9" }],
  })
  await api.post(api.ws(`/group/entities/${mfg}/counterparties`), {
    counterparties: [{ counterparty_entity_id: hq, partner_ext_id: "HQ-SUPP" }],
  })
  const p = await api.post<{ pair_id: string }>(api.ws("/integrations/pairs"), {
    workflow_key: "wf13_ic_bill",
    source_connection_id: odoo.connection_id,
    target_connection_id: erp.connection_id,
  })
  await api.post(api.ws(`/integrations/pairs/${p.pair_id}/activate`), {})
  for (const [entity, source_id, target_id] of [
    ["product", "3", "MAIZE-50"],
    ["uom", "1", "Nos"],
    ["account", "700", "Purchases - MF"],
  ])
    await api.post(api.ws(`/integrations/pairs/${p.pair_id}/mappings`), {
      entity,
      source_id,
      target_id,
    })
  return { pair: p.pair_id, mfg }
}

test("a posted intercompany invoice proposes a draft bill; unmapped lines and credit notes wait", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf13")
  const { pair, mfg } = await group(api, tag)

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/ic-bills`)
  await expect(
    page.getByRole("heading", { name: "Intercompany bills", level: 1 })
  ).toBeVisible()
  await expect(page.getByText("No intercompany invoices yet")).toBeVisible()
  await page.getByRole("button", { name: "Read invoices now" }).click()
  await expect(page.getByText(/Sayla is reading the invoices/)).toBeVisible()

  const cards = page.getByTestId("ic-bill")
  await expect(async () => {
    await page.reload()
    await expect(cards).toHaveCount(2, { timeout: 2_000 })
  }).toPass({ timeout: 30_000 })
  const inv = cards.filter({ hasText: "Invoice INV/2026/0041" })
  await expect(inv).toContainText(`From HQ ${tag} to Mfg ${tag} (ERPNext)`)
  await expect(inv).toContainText("1160.50 KES before tax")
  await expect(inv).toContainText("Map the item 4 to the other entity first.")
  await expect(cards.filter({ hasText: "RINV/2026/0002" })).toContainText(
    "This is a credit note. Sayla lists it but does not copy it"
  )
  await expectNoRawValues(page)

  // Map the second item and read again: the same proposal clears, and the write waits for W2-L7.
  await api.post(api.ws(`/integrations/pairs/${pair}/mappings`), {
    entity: "product",
    source_id: "4",
    target_id: "BEANS-25",
  })
  // A scan still running from before the mapping absorbs a click (one live scan per pair), so ask again each try.
  await expect(async () => {
    await Promise.all([
      page.waitForResponse(
        (r) => r.url().includes("/workflows/ic-bills/scan") && r.ok()
      ),
      page.getByRole("button", { name: "Read invoices now" }).click(),
    ])
    await page.reload()
    await expect(inv).toContainText("Writing to ERPNext is not verified yet", {
      timeout: 2_000,
    })
  }).toPass({ timeout: 30_000 })
  await expect(cards).toHaveCount(2)
  await expect(
    inv.getByRole("button", { name: "Send for approval" })
  ).toHaveCount(0)
  await expectNoRawValues(page)

  const rows = await api.get<
    { id: string; status: string; source_label: string }[]
  >(api.ws("/workflows/ic-bills?status=draft"))
  const draft = rows.find((r) => r.source_label === "INV/2026/0041")!
  const own = await status(
    request,
    api.token,
    "POST",
    api.ws(`/workflows/ic-bills/${draft.id}/submit`),
    {
      target_entity_id: mfg,
      amount: "1160.50",
    }
  )
  expect(own.code).toBe(422)
  expect(own.body.message).toBe(
    "Writing to ERPNext for this workflow is not verified yet."
  )

  // Another workspace never sees or touches the proposal or the pair.
  const other = await apiAs(request, outsider())
  for (const [method, path, body] of [
    ["GET", other.ws(`/workflows/ic-bills/${draft.id}`), undefined],
    [
      "POST",
      other.ws(`/workflows/ic-bills/${draft.id}/submit`),
      { target_entity_id: mfg, amount: "1160.50" },
    ],
    ["POST", other.ws("/workflows/ic-bills/scan"), { pair_id: pair }],
  ] as const)
    expect((await status(request, other.token, method, path, body)).code).toBe(
      404
    )
})
