import { readFile } from "node:fs/promises"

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

// WF-12 group close pack against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The fake
// provider's fixed ledgers (apps/api/src/workflows/wf12_close_pack/read.rs `fake_rows`), up to
// 2026-10-31: Odoo 101 cash 5000.00 Dr, 121 IC receivable 1650.00 Dr, 400 revenue 6650.00 Cr;
// ERPNext "Cash - MFG" 3000.00 Dr, "Creditors - MFG" 1250.00 Cr, "Capital Stock - MFG" 1750.00 Cr.

// Registry and chart saves are full replaces, so the two viewports (run in parallel) use two
// workspaces, and each save keeps what other specs left there.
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
type Account = {
  id: string
  code: string
  name: string
  class: string
  active: boolean
}

/** Two fake ERP connections (Odoo, ERPNext) with one group entity each; returns their ids. */
async function entities(api: Api, tag: string) {
  const conn = async (provider: string, config: object, secrets: object) => {
    const c = await api.post<{ connection_id: string }>(
      api.ws("/integrations/connections"),
      { provider, label: `${provider} ${tag}`, config, secrets }
    )
    // The fake provider passes every probe, so the connection becomes active.
    await api.post(
      api.ws(`/integrations/connections/${c.connection_id}/test`),
      {}
    )
    return c.connection_id
  }
  const odoo = await conn(
    "odoo",
    { base_url: "https://odoo.e2e.test", database: null },
    { api_key: `key-${tag}` }
  )
  const erp = await conn(
    "erpnext",
    {
      base_url: "https://erp.e2e.test",
      api_key: "1a2b3c4d5e6f7a8",
      company: `Mfg ${tag}`,
    },
    { api_secret: `secret-${tag}` }
  )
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
        connection_id: odoo,
        scope_ref: "1",
        legal_name: `HQ ${tag}`,
        functional_currency_ref: "USD",
      },
      {
        connection_id: erp,
        scope_ref: `Mfg ${tag}`,
        legal_name: `Mfg ${tag}`,
        functional_currency_ref: "KES",
      },
    ],
  })
  const all = await api.get<Entity[]>(api.ws("/group/entities"))
  const id = (n: string) => all.find((e) => e.legal_name === n)!.id
  return { hq: id(`HQ ${tag}`), mfg: id(`Mfg ${tag}`) }
}

/** Adds three group accounts for this run (keeping the chart) and maps every HQ account. */
async function chart(api: Api, tag: string, hq: string) {
  const keep = (await api.get<Account[]>(api.ws("/group/accounts"))).map(
    ({ code, name, class: c, active }) => ({ code, name, class: c, active })
  )
  const mine = [
    { code: `C${tag}`, name: `Cash ${tag}`, class: "asset" },
    { code: `I${tag}`, name: `IC receivable ${tag}`, class: "asset" },
    { code: `R${tag}`, name: `Revenue ${tag}`, class: "income" },
  ]
  await api.post(api.ws("/group/accounts"), { accounts: [...keep, ...mine] })
  const all = await api.get<Account[]>(api.ws("/group/accounts"))
  const id = (code: string) => all.find((a) => a.code === code)!.id
  await api.post(api.ws(`/group/entities/${hq}/account-map`), {
    maps: [
      { account_ext_id: "101", group_account_id: id(`C${tag}`) },
      { account_ext_id: "121", group_account_id: id(`I${tag}`) },
      { account_ext_id: "400", group_account_id: id(`R${tag}`) },
    ],
  })
}

async function status(request: APIRequestContext, token: string, path: string) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    headers: { Authorization: `Bearer ${token}` },
  })
  return r.status()
}

test("prepare the October group pack, see each entity's trial balance, map an account and download the CSV", async ({
  page,
  request,
}) => {
  const tag = unique()
  const api = await apiAs(request, owner())
  const { hq, mfg } = await entities(api, tag)
  await chart(api, tag, hq)

  await loginOffice(page, owner())
  await page.goto(`${urls.office}/finance/group-close`)
  await expect(
    page.getByRole("heading", { name: "Group close", level: 1 })
  ).toBeVisible()
  await page.getByLabel("Period end").fill("2026-10-31")
  await page.getByRole("button", { name: "Prepare pack" }).click()
  await expect(page).toHaveURL(/\/finance\/group-close\?pack=[0-9a-f-]{36}$/)
  const packId = new URL(page.url()).searchParams.get("pack")!

  const pack = page.getByRole("region", { name: "Group pack" })
  // The worker reads every active entity's fake ledger and sums it in SQL; the screen polls.
  const age = pack.getByTestId("entity-age")
  await expect(
    age.getByRole("listitem").filter({ hasText: `HQ ${tag}` })
  ).toContainText("data as of", { timeout: 30_000 })
  await expect(
    age.getByRole("listitem").filter({ hasText: `Mfg ${tag}` })
  ).toContainText("data as of")
  await expect(
    pack.getByText(/Management pack; not audited consolidation/)
  ).toBeVisible()
  const entitiesList = pack.getByRole("list", { name: "Entities" })
  const hqRow = entitiesList
    .getByRole("listitem")
    .filter({ hasText: `HQ ${tag}` })
  const mfgRow = entitiesList
    .getByRole("listitem")
    .filter({ hasText: `Mfg ${tag}` })
  await expect(hqRow.getByText("In", { exact: true })).toBeVisible()
  await expect(mfgRow.getByText("Accounts to map")).toBeVisible()
  await expect(mfgRow.getByLabel("Cash - MFG")).toBeVisible()
  // Totals per group account and currency, from SQL.
  const row = (name: string) => pack.getByRole("row").filter({ hasText: name })
  await expect(row(`Cash ${tag}`)).toContainText("5000.00")
  await expect(row(`IC receivable ${tag}`)).toContainText("1650.00")
  await expect(row(`Revenue ${tag}`)).toContainText("6650.00")
  await expect(row("Not mapped yet").filter({ hasText: "KES" })).toBeVisible()
  await expectNoRawValues(page)

  // The CSV holds the same rows as the screen.
  const download = page.waitForEvent("download")
  await pack.getByRole("button", { name: "Download CSV" }).click()
  const file = await (await download).path()
  const csv = await readFile(file!, "utf8")
  expect(csv.split("\r\n")[0]).toBe(
    "group_account_code,group_account_name,currency,debit,credit"
  )
  expect(csv).toContain(`"C${tag}","Cash ${tag}","USD","5000.00","0"`)

  // Map Mfg's cash account to the group cash account, by hand.
  await mfgRow
    .getByLabel("Cash - MFG")
    .selectOption({ label: `C${tag} Cash ${tag}` })
  await mfgRow.getByRole("button", { name: "Save mapping" }).click()
  await expect(
    mfgRow.getByText("Saved. Prepare the pack again to use it.")
  ).toBeVisible()
  const map = await api.get<{ account_ext_id: string }[]>(
    api.ws(`/group/entities/${mfg}/account-map`)
  )
  expect(map.map((m) => m.account_ext_id)).toEqual(["Cash - MFG"])
  await expectNoRawValues(page)

  // Another workspace never sees the pack, its CSV or the map.
  const other = await apiAs(request, outsider())
  expect(
    await status(
      request,
      other.token,
      other.ws(`/workflows/close-packs/${packId}`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      other.ws(`/workflows/close-packs/${packId}/csv`)
    )
  ).toBe(404)
  expect(
    await status(
      request,
      other.token,
      other.ws(`/group/entities/${hq}/account-map`)
    )
  ).toBe(404)
})
