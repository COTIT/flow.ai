import type { APIRequestContext, Page } from "@playwright/test"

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

// WF-09 intercompany reconciliation against the real API and worker (INTEGRATIONS_PROVIDERS=fake).
// The fake provider's fixed ledger (apps/api/src/workflows/wf09_ic_recon/fake_ledger.rs) gives,
// for a period ending 2026-10-31: one matched pair, one timing pair and one unmatched 400.00 line.

// The registry save is a full replace, so the two viewports (run in parallel) use two workspaces.
const AFM = () => cred("office (AFM)", "owner")
const RUAHA = () => cred("office (RUAHA)", "admin")
const mobile = () => test.info().project.name.endsWith("mobile")
const owner = () => (mobile() ? RUAHA() : AFM())
const outsider = () => (mobile() ? AFM() : RUAHA())

async function connections(api: Api, tag: string) {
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
  // The fake provider passes every probe, so both connections become active.
  for (const c of [odoo.connection_id, erp.connection_id])
    await api.post(api.ws(`/integrations/connections/${c}/test`), {})
}

async function addEntity(
  page: Page,
  connection: string,
  scope: string,
  name: string
) {
  await page.getByRole("button", { name: "Add entity" }).click()
  await page
    .getByLabel("ERP connection")
    .last()
    .selectOption({ label: connection })
  await page.getByLabel("Company or subsidiary id").last().fill(scope)
  await page.getByLabel("Legal name").last().fill(name)
  await page.getByLabel("Currency").last().fill("USD")
}

/** Opens the counterparties of `name` and declares `other` as partner `partner` on `account`. */
async function declare(
  page: Page,
  name: string,
  other: string,
  partner: string,
  account: "Receivable account" | "Payable account"
) {
  const names = await page
    .getByLabel("Legal name")
    .evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value))
  await page
    .getByRole("button", { name: "Counterparties" })
    .nth(names.indexOf(name))
    .click()
  const cp = page.getByRole("region", { name: "Counterparties" })
  await expect(
    cp.getByRole("heading", { name: `In the books of ${name}` })
  ).toBeVisible()
  await cp.getByRole("button", { name: "Add counterparty" }).click()
  await cp.getByLabel("Other entity").selectOption({ label: other })
  await cp.getByLabel("Partner id in this ERP").fill(partner)
  await cp
    .getByLabel(account)
    .fill(account === "Receivable account" ? "121" : "2110")
  await cp.getByRole("button", { name: "Save" }).click()
  await expect(cp.getByText("Saved.")).toBeVisible()
}

async function refused(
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

test("register two entities, check their intercompany balance, and see the one difference", async ({
  page,
  request,
}) => {
  const tag = unique()
  const api = await apiAs(request, owner())
  await connections(api, tag)
  const hq = `HQ ${tag}`
  const mfg = `Mfg ${tag}`

  await loginOffice(page, owner())
  await page.goto(`${urls.office}/settings/integrations/entities`)
  await expect(
    page.getByRole("heading", { name: "Group entities", level: 1 })
  ).toBeVisible()
  await addEntity(page, `Odoo ${tag} (odoo)`, "1", hq)
  await addEntity(page, `ERPNext ${tag} (erpnext)`, mfg, mfg)
  await page.getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Saved.")).toBeVisible()
  await declare(page, hq, mfg, "20", "Receivable account")
  await declare(page, mfg, hq, "HQ", "Payable account")
  await expectNoRawValues(page)

  await page.goto(`${urls.office}/integrations/intercompany`)
  await expect(
    page.getByRole("heading", { name: "Intercompany balances", level: 1 })
  ).toBeVisible()
  await page.getByLabel("Entity", { exact: true }).selectOption({ label: hq })
  await page.getByLabel("Counterparty").selectOption({ label: mfg })
  await page.getByLabel("Period end").fill("2026-10-31")
  await page.getByRole("button", { name: "Check balances" }).click()

  const result = page.getByRole("region", { name: "Check result" })
  // The worker reads both fake ledgers and matches them in SQL; the screen polls until done.
  await expect(result.getByText("Done", { exact: true })).toBeVisible({
    timeout: 30_000,
  })
  const age = result.getByTestId("entity-age")
  await expect(age.getByRole("listitem").filter({ hasText: hq })).toContainText(
    "data as of"
  )
  await expect(
    age.getByRole("listitem").filter({ hasText: mfg })
  ).toContainText("data as of")
  await expect(result.getByRole("cell", { name: "1650.00" })).toBeVisible()
  await expect(result.getByRole("cell", { name: "-1000.00" })).toBeVisible()
  await expect(
    result.getByRole("cell", { name: "650.00", exact: true })
  ).toBeVisible()
  await expect(result.getByText("Matched: 2")).toBeVisible()
  await expect(result.getByText("Timing: 2")).toBeVisible()
  await expect(result.getByText("Unmatched: 1")).toBeVisible()
  await expect(
    result.getByText("1 lines need a look. Each one has a review case.")
  ).toBeVisible()
  const line = result.getByRole("listitem").filter({ hasText: "INV/2026/0003" })
  await expect(line).toContainText("Review case open")
  await expectNoRawValues(page)

  // The case sits on HQ's books, citing HQ's read of this run.
  const entities = await api.get<{ id: string; legal_name: string }[]>(
    api.ws("/group/entities")
  )
  const hqId = entities.find((e) => e.legal_name === hq)!.id
  const cases = await api.get<
    {
      subject_ref: string
      reason: string
      status: string
      entity_id: string | null
      group_run_id: string | null
    }[]
  >(
    api.ws("/review-cases?workflow_key=wf09_ic_recon&status=open&page_size=100")
  )
  const mine = cases.filter((c) => c.entity_id === hqId)
  expect(mine).toHaveLength(1)
  expect(mine[0]!.reason).toBe("ic_unmatched")
  expect(mine[0]!.subject_ref.endsWith(":903")).toBe(true)
  const run = mine[0]!.group_run_id!

  // Another workspace never sees or starts it.
  const other = await apiAs(request, outsider())
  const mfgId = entities.find((e) => e.legal_name === mfg)!.id
  expect(
    await refused(
      request,
      other.token,
      "GET",
      other.ws(`/workflows/ic-recon/runs/${run}`)
    )
  ).toBe(404)
  expect(
    await refused(
      request,
      other.token,
      "POST",
      other.ws("/workflows/ic-recon/runs"),
      {
        entity_id: hqId,
        counterparty_entity_id: mfgId,
        period_end: "2026-10-31",
      }
    )
  ).toBe(404)
  expect(
    await refused(
      request,
      other.token,
      "GET",
      other.ws(`/group/entities/${hqId}/counterparties`)
    )
  ).toBe(404)
})
