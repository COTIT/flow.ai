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
import { psql } from "../src/erp"
import { expectNoRawValues } from "../src/test"

// WF-18 vendor bank-detail change control against the real API and worker
// (INTEGRATIONS_PROVIDERS=fake). WF-14's fake reads Odoo vendor 43 "Kilimo Tools" with an IBAN
// ending 6819; WF-18's fake (apps/api/src/workflows/wf18_bank_change/fake_rows.rs) reads the same
// record ending 4471, and ERPNext "SUP-0002" still ending 6819. So a WF-14 check followed by the
// nightly WF-18 job opens one change on the Odoo entity.

// Each test gets a workspace of its own; the seeded AFM owner is only the outsider.
const outsider = () => cred("office (AFM)", "owner")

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

async function call(
  request: APIRequestContext,
  token: string,
  method: "GET" | "POST",
  path: string,
  data?: unknown
) {
  const r = await request.fetch(`${urls.api}/v1${path}`, {
    method,
    headers: {
      Authorization: `Bearer ${token}`,
      "Idempotency-Key": crypto.randomUUID(),
    },
    data,
  })
  return {
    status: r.status(),
    body: (await r.json().catch(() => null)) as unknown,
  }
}

// The deliberate refusal hits a URL with ids made at run time: allowed, exactly, just before it.
const late = allowLater()
test.use({
  // eslint-disable-next-line no-empty-pattern -- Playwright reads fixture deps from the pattern
  allow: async ({}, use) => use(late.allow),
})

test("a vendor's bank details change in one ERP; a call-back by another person closes it", async ({
  page,
  request,
}) => {
  test.setTimeout(180_000)
  const tag = unique()
  const { login, api } = await freshWorkspace(request, "wf18")
  await entities(api, tag)
  const retail = `Retail ${tag}`
  const dist = `Distribution ${tag}`

  // WF-14 reads the vendors first (old IBAN, suggests Kilimo across both entities)...
  const { group_run_id } = await api.post<{ group_run_id: string }>(
    api.ws("/workflows/vendor-dedupe/runs"),
    {}
  )
  await expect
    .poll(
      async () =>
        (
          await api.get<{ status: string }>(
            api.ws(`/workflows/vendor-dedupe/runs/${group_run_id}`)
          )
        ).status,
      { timeout: 60_000 }
    )
    .not.toBe("running")
  // ...then the nightly WF-18 job. shortcut: queued by SQL (there is no run route, §16.11).
  expect(api.workspace).toMatch(/^[0-9a-f-]{36}$/)
  psql(`INSERT INTO jobs (workspace_id, kind, payload, dedupe_key, concurrency_key)
        VALUES ('${api.workspace}', 'wf18_run', '{}', 'wf18_run:daily', 'group:${api.workspace}')`)
  await expect
    .poll(
      async () =>
        (
          await api.get<unknown[]>(
            api.ws("/review-cases?workflow_key=wf18_bank_change")
          )
        ).length,
      { timeout: 60_000 }
    )
    .toBe(1)

  await loginOffice(page, login)
  await page.goto(`${urls.office}/integrations/bank-changes`)
  await expect(
    page.getByRole("heading", { name: "Bank detail changes", level: 1 })
  ).toBeVisible()
  const card = page
    .getByRole("list", { name: "Bank detail changes" })
    .getByRole("listitem")
    .filter({ hasText: "Kilimo Tools" })
    .first()
  await expect(
    card.getByRole("heading", { name: `Kilimo Tools · ${retail}` })
  ).toBeVisible()
  await expect(card).toContainText(
    `In ${retail}, the last 4 characters changed from 6819 to 4471.`
  )
  await expect(card).toContainText(
    `${dist} still holds an account ending 6819.`
  )
  // bank numbers never reach the screen
  for (const part of ["NWBK", "BUKB", "GB29", "GB33"])
    await expect(page.locator("body")).not.toContainText(part)
  await expectNoRawValues(page)

  // The owner calls the vendor and records it, but cannot close their own call-back's change.
  const form = card.getByRole("form", { name: "Record a call-back" })
  await form.getByLabel("Who answered").fill("Juma at Kilimo")
  await form.getByLabel("Outcome").selectOption("confirmed")
  const recorded = page.waitForResponse(
    (r) => r.url().includes("/callbacks") && r.request().method() === "POST"
  )
  await form.getByRole("button", { name: "Record call-back" }).click()
  expect((await recorded).status()).toBe(201)
  await expect(card.getByText(/called Juma at Kilimo on/)).toBeVisible()
  const [mine] = await api.get<{ id: string }[]>(
    api.ws("/review-cases?workflow_key=wf18_bank_change")
  )
  late.add(
    `${urls.office}/v1${api.ws(`/review-cases/${mine!.id}/decide`)}`,
    403
  )
  await card.getByRole("button", { name: "Close this change" }).click()
  const refused = page.waitForResponse((r) => r.url().includes("/decide"))
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Close change" })
    .click()
  expect((await refused).status()).toBe(403)
  await expect(
    card.getByText("Another person must close this case.")
  ).toBeVisible()
  await expectNoRawValues(page)

  // A second person with reconcile closes it. shortcut: membership by SQL (no invite flow here).
  const second = await freshWorkspace(request, "wf18b")
  psql(`WITH t AS (INSERT INTO teams (workspace_id, name, description)
                   VALUES ('${api.workspace}', 'AP review ${tag}', 'd') RETURNING id),
             p AS (INSERT INTO team_permissions (team_id, permission)
                   SELECT id, unnest(ARRAY['integration.view', 'integration.reconcile']) FROM t),
             m AS (INSERT INTO workspace_members (workspace_id, user_id)
                   SELECT '${api.workspace}', id FROM users WHERE email = '${second.login.login}')
        INSERT INTO team_members (team_id, user_id)
        SELECT t.id, u.id FROM t, users u WHERE u.email = '${second.login.login}'`)
  const [open] = await api.get<{ id: string; read_run_id: string }[]>(
    api.ws("/review-cases?workflow_key=wf18_bank_change")
  )
  const closed = await call(
    request,
    second.api.token,
    "POST",
    api.ws(`/review-cases/${open!.id}/decide`),
    {
      decision: "accept",
      reason: "Called back on the old number",
      snapshot_seen: open!.read_run_id,
    }
  )
  expect(closed.status, JSON.stringify(closed.body)).toBe(200)
  await page.reload()
  await expect(
    page.getByText("Every bank detail change is closed.")
  ).toBeVisible()
  await expect(
    page.getByText("Checked against the documented ERP APIs.")
  ).toBeVisible()

  // Another workspace never sees the case or records on it.
  const other = await apiAs(request, outsider())
  const foreign = await call(
    request,
    other.token,
    "POST",
    other.ws(`/review-cases/${open!.id}/callbacks`),
    {
      called_at: new Date().toISOString(),
      contact_name: "Eve",
      outcome: "confirmed",
    }
  )
  expect(foreign.status).toBe(404)
})
