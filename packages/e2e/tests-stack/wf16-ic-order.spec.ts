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

// WF-16 intercompany orders against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's rows (apps/api/src/workflows/wf16_ic_order/fake_rows.rs): Odoo vendor partner 9 has
// confirmed purchase order P00041 (product 3: 10 × 100.00, product 4: 2 × 80.25; 1160.50 KES).
// The sales order goes to an ERPNext entity; writes wait for live gate W2-L11, so the screen tells
// the person to key the draft by hand and the API refuses the submit readably.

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

/** Odoo Mfg (company 1, buyer) orders from ERPNext HQ (seller); counterparties both ways; an active WF-16 pair. */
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
        company: `HQ ${tag}`,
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
        legal_name: `Mfg ${tag}`,
        functional_currency_ref: "KES",
      },
      {
        connection_id: erp.connection_id,
        scope_ref: `HQ ${tag}`,
        legal_name: `HQ ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
  const ents = await api.get<{ id: string; legal_name: string }[]>(
    api.ws("/group/entities")
  )
  const id = (n: string) => ents.find((e) => e.legal_name === n)!.id
  const mfg = id(`Mfg ${tag}`)
  const hq = id(`HQ ${tag}`)
  await api.post(api.ws(`/group/entities/${mfg}/counterparties`), {
    counterparties: [{ counterparty_entity_id: hq, partner_ext_id: "9" }],
  })
  await api.post(api.ws(`/group/entities/${hq}/counterparties`), {
    counterparties: [{ counterparty_entity_id: mfg, partner_ext_id: "MFG-CUST" }],
  })
  const p = await api.post<{ pair_id: string }>(api.ws("/integrations/pairs"), {
    workflow_key: "wf16_ic_order",
    source_connection_id: odoo.connection_id,
    target_connection_id: erp.connection_id,
  })
  await api.post(api.ws(`/integrations/pairs/${p.pair_id}/activate`), {})
  for (const [entity, source_id, target_id] of [
    ["product", "3", "MAIZE-50"],
    ["uom", "1", "Nos"],
  ])
    await api.post(api.ws(`/integrations/pairs/${p.pair_id}/mappings`), {
      entity,
      source_id,
      target_id,
    })
  return { pair: p.pair_id, hq }
}

test("a confirmed intercompany purchase order proposes a draft sales order; unmapped lines wait", async ({
  page,
  request,
}) => {
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf16")
  const { pair, hq } = await group(api, tag)

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/ic-orders`)
  await expect(
    page.getByRole("heading", { name: "Intercompany orders", level: 1 })
  ).toBeVisible()
  await expect(
    page.getByText("No intercompany purchase orders yet")
  ).toBeVisible()
  const read = page.getByRole("button", { name: "Read purchase orders now" })
  await read.click()
  await expect(
    page.getByText(/Sayla is reading the purchase orders/)
  ).toBeVisible()

  const cards = page.getByTestId("ic-order")
  const po = cards.filter({ hasText: "Purchase order P00041" })
  // The read is a deduped job: ask again each try and wait for the answer before reloading.
  await expect(async () => {
    await Promise.all([
      page.waitForResponse(
        (r) => r.url().includes("/workflows/ic-orders/scan") && r.ok()
      ),
      read.click(),
    ])
    await page.reload()
    await expect(po).toHaveCount(1, { timeout: 2_000 })
  }).toPass({ timeout: 30_000 })
  await expect(po).toContainText(`From Mfg ${tag} to HQ ${tag} (ERPNext)`)
  await expect(po).toContainText("1160.50 KES before tax")
  await expect(po).toContainText("2 × 80.25 = 160.50")
  await expect(po).toContainText("Map the item 4 to the other entity first.")
  await expectNoRawValues(page)

  // Map the second item and read again: the same proposal clears, and the write waits for W2-L11.
  await api.post(api.ws(`/integrations/pairs/${pair}/mappings`), {
    entity: "product",
    source_id: "4",
    target_id: "BEANS-25",
  })
  // A scan still running from before the mapping absorbs a click (one live scan per pair), so ask again each try.
  await expect(async () => {
    await Promise.all([
      page.waitForResponse(
        (r) => r.url().includes("/workflows/ic-orders/scan") && r.ok()
      ),
      read.click(),
    ])
    await page.reload()
    await expect(po).toContainText("Writing to ERPNext is not verified yet", {
      timeout: 2_000,
    })
  }).toPass({ timeout: 30_000 })
  await expect(cards).toHaveCount(1)
  await expect(
    po.getByRole("button", { name: "Send for approval" })
  ).toHaveCount(0)
  await expectNoRawValues(page)

  const rows = await api.get<
    { id: string; status: string; source_label: string }[]
  >(api.ws("/workflows/ic-orders?status=draft"))
  const draft = rows.find((r) => r.source_label === "P00041")!
  const own = await status(
    request,
    api.token,
    "POST",
    api.ws(`/workflows/ic-orders/${draft.id}/submit`),
    { target_entity_id: hq, amount: "1160.50" }
  )
  expect(own.code).toBe(422)
  expect(own.body.message).toBe(
    "Writing to ERPNext for this workflow is not verified yet."
  )

  // Another workspace never sees or touches the proposal or the pair.
  const other = await apiAs(request, outsider())
  for (const [method, path, body] of [
    ["GET", other.ws(`/workflows/ic-orders/${draft.id}`), undefined],
    [
      "POST",
      other.ws(`/workflows/ic-orders/${draft.id}/submit`),
      { target_entity_id: hq, amount: "1160.50" },
    ],
    ["POST", other.ws("/workflows/ic-orders/scan"), { pair_id: pair }],
  ] as const)
    expect((await status(request, other.token, method, path, body)).code).toBe(
      404
    )
})
