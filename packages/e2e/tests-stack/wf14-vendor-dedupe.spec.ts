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

// WF-14 group vendor dedupe against the real API and worker (INTEGRATIONS_PROVIDERS=fake). The
// fake provider's fixed vendors, bank records and bills
// (apps/api/src/workflows/wf14_vendor_dedupe/fake_rows.rs): Odoo vendor 41 "Mavuno Supplies Ltd"
// and ERPNext "SUP-0001" "Mavuno Supplies" share tax id P052111222Y; both book vendor invoice
// INV-778 for 1500.00 KES (the duplicate). Kilimo Tools shares only an IBAN (bank-hash arm).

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

async function status(request: APIRequestContext, token: string, path: string) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    headers: { Authorization: `Bearer ${token}` },
  })
  return r.status()
}

test("suggest the same supplier in two ERPs, confirm it, and catch the bill booked twice", async ({
  page,
  request,
}) => {
  test.setTimeout(180_000)
  const tag = unique()
  const api = await apiAs(request, owner())
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  await loginOffice(page, owner())
  await page.goto(`${urls.office}/integrations/vendors`)
  await expect(
    page.getByRole("heading", { name: "Group vendors", level: 1 })
  ).toBeVisible()
  const check = page.getByRole("button", { name: "Check suppliers and bills" })
  const result = page.getByRole("region", { name: "Check result" })
  await check.click()
  // the new entities appear only in the new run; wait for both to be read
  for (const name of [retail, dist])
    await expect(
      result
        .getByTestId("entity-age")
        .getByRole("listitem")
        .filter({ hasText: name })
    ).toContainText("data as of", { timeout: 60_000 })
  await expect(result.getByText(/^Done/)).toBeVisible({ timeout: 60_000 })

  // The worker suggested Mavuno by tax id in SQL; a person confirms both records.
  const links = page.getByRole("region", { name: "Suppliers to confirm" })
  for (const [mine, other] of [
    [retail, dist],
    [dist, retail],
  ] as const) {
    const row = links
      .getByRole("listitem")
      .filter({ hasText: mine, hasNotText: other })
      .filter({ hasText: "Same tax id" })
      .first()
    await expect(row).toBeVisible()
    const decided = page.waitForResponse(
      (r) => r.url().includes("/decide") && r.request().method() === "POST"
    )
    await row.getByRole("button", { name: "Same supplier" }).click()
    expect((await decided).status()).toBe(200)
  }
  await expect(
    links
      .getByRole("listitem")
      .filter({ hasText: retail, hasNotText: dist })
      .filter({ hasText: "Same bank account" })
      .first()
  ).toBeVisible()
  await expectNoRawValues(page)

  await check.click()
  const dup = result.getByRole("list", { name: "Possible duplicate bills" })
  const mavuno = dup.getByRole("listitem").filter({ hasText: "INV778" }).first()
  await expect(mavuno).toContainText("1500.00 KES", { timeout: 60_000 })
  await expect(mavuno).toContainText(`${retail} · BILL/2026/0061`)
  await expect(mavuno).toContainText(`${dist} · ACC-PINV-2026-00001`)
  await expect(mavuno.getByText("Review case open")).toBeVisible()
  // the cancelled, other-currency and same-entity bills are not duplicates
  await expect(dup).not.toContainText("INV779")
  await expect(dup).not.toContainText("INV780")
  await expect(dup).not.toContainText("INV781")
  // bank numbers never reach the screen
  await expect(page.locator("body")).not.toContainText("3456 7890")
  await expect(page.locator("body")).not.toContainText("NWBK")
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()
  await expectNoRawValues(page)

  // Another workspace never sees the run.
  const runs = await api.get<{ group_run_id: string }[]>(
    api.ws("/workflows/vendor-dedupe/runs?page_size=1")
  )
  const other = await apiAs(request, outsider())
  expect(
    await status(
      request,
      other.token,
      other.ws(`/workflows/vendor-dedupe/runs/${runs[0]!.group_run_id}`)
    )
  ).toBe(404)
})
