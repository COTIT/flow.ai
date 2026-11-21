import { execFileSync } from "node:child_process"
import type { APIRequestContext } from "@playwright/test"

import {
  apiAs,
  container,
  cred,
  expect,
  loginOffice,
  test,
  unique,
  urls,
  type Api,
} from "../src/stack"
import { expectNoRawValues } from "../src/test"

// WF-05 Odoo vs NetSuite reports against the real API and worker (INTEGRATIONS_PROVIDERS=fake).
// Connections, the report pair and its join rule go through the API; a finished run's snapshot
// is this test's own rows, inserted with SQL (only the worker writes snapshots).

const owner = () => cred("office (AFM)", "owner")

function sql(statement: string) {
  return execFileSync(
    "docker",
    [
      "exec",
      container,
      "psql",
      "-U",
      "postgres",
      "-d",
      "genesy",
      "-qAtc",
      statement,
    ],
    { encoding: "utf8" }
  )
    .trim()
    .split("\n")[0]!
}

async function reportPair(api: Api) {
  const tag = unique()
  const odoo = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "odoo",
      label: `Odoo ${tag}`,
      config: { base_url: "https://odoo.e2e.test", database: null },
      secrets: { api_key: `key-${tag}` },
    }
  )
  const netsuite = await api.post<{ connection_id: string }>(
    api.ws("/integrations/connections"),
    {
      provider: "netsuite",
      label: `NetSuite ${tag}`,
      config: {
        rest_domain: "1234567.suitetalk.api.netsuite.com",
        environment: "sandbox",
        client_id: "e2e",
        certificate_id: "kid-e2e",
        alg: "ES256",
      },
      secrets: {
        private_key:
          "-----BEGIN PRIVATE KEY-----\ne2e\n-----END PRIVATE KEY-----",
      },
    }
  )
  // The fake provider passes every probe, so both connections become active.
  for (const c of [odoo.connection_id, netsuite.connection_id])
    await api.post(api.ws(`/integrations/connections/${c}/test`), {})
  const { pair_id: pair } = await api.post<{ pair_id: string }>(
    api.ws("/integrations/pairs"),
    {
      workflow_key: "wf05_report",
      source_connection_id: odoo.connection_id,
      target_connection_id: netsuite.connection_id,
    }
  )
  await api.post(api.ws(`/integrations/pairs/${pair}/activate`), {})
  await api.post(
    api.ws(`/integrations/pairs/${pair}/join-rules/so_external_id_template`),
    { template: "odoo-so-{source_id}" }
  )
  return { pair, odoo: odoo.connection_id }
}

async function owned(request: APIRequestContext) {
  const api = await apiAs(request, owner())
  return { api, ...(await reportPair(api)) }
}

test("a run on the fake provider fails in words, never a code", async ({
  page,
  request,
}) => {
  await owned(request)
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/reports/cross`)
  await expect(
    page.getByRole("heading", { name: "Odoo and NetSuite reports", level: 1 })
  ).toBeVisible()
  if ((await page.getByLabel("Connection pair").count()) > 0) {
    const options = page.getByLabel("Connection pair").locator("option")
    await page
      .getByLabel("Connection pair")
      .selectOption({ index: (await options.count()) - 1 })
  }
  await page.getByLabel("From").fill("2026-11-16")
  await page.getByLabel("To").fill("2026-11-22")
  await page.getByRole("button", { name: "Run report" }).click()
  await expect(page).toHaveURL(/\/reports\/cross\/runs\/[0-9a-f-]{36}$/)
  // The worker reads with the fake provider, which is not a live Odoo: the run fails readably.
  await expect(page.getByText("The report could not finish")).toBeVisible({
    timeout: 30_000,
  })
  await expect(page.getByText(/report setup is incomplete/)).toBeVisible()
  await expectNoRawValues(page)
  const id = page.url().split("/").pop()!
  expect(sql(`SELECT status FROM report_runs WHERE id = '${id}'`)).toBe(
    "failed"
  )
  expect(
    sql(`SELECT count(*) FROM ext_read_runs x JOIN report_runs r ON x.id = r.odoo_read_run_id
    WHERE r.id = '${id}' AND x.error_class = 'validation'`)
  ).toBe("1")
})

test("a finished run shows SQL totals per currency and the ambiguous candidates", async ({
  page,
  request,
}) => {
  const { api, pair, odoo } = await owned(request)
  const ws = api.workspace
  const rr =
    sql(`INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
    VALUES ('${ws}', '${odoo}', 'wf05_report', 'succeeded', now()) RETURNING id`)
  const run =
    sql(`INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from,
      date_to, status, odoo_read_run_id, as_of)
    VALUES ('${ws}', '${pair}', 'fulfilled_without_invoice', '{}', 'Europe/Bucharest', '2026-11-16',
      '2026-11-22', 'succeeded', '${rr}', now()) RETURNING id`)
  const rec = (ext: string, kind: string, label: string) =>
    sql(`INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
      VALUES ('${ws}', '${odoo}', '${rr}', '${kind}', '${ext}', now(),
        jsonb_build_object('name', '${label}')) RETURNING id`)
  const so1 = rec("703", "sales_order", "SO-703")
  const so2 = rec("704", "sales_order", "SO-704")
  for (const [ext, state, cur, amount, right] of [
    ["11", "unmatched", "'EUR'", "10.10", "'{}'"],
    ["12", "unmatched", "'EUR'", "0.20", "'{}'"],
    ["13", "ambiguous", "NULL", "NULL", `ARRAY['${so1}','${so2}']::uuid[]`],
  ] as const) {
    const left = rec(ext, "delivery", `WH/OUT/000${ext}`)
    sql(`INSERT INTO report_rows (workspace_id, run_id, left_record_id, right_record_ids, match_state,
        currency_ref, amount)
      VALUES ('${ws}', '${run}', '${left}', ${right}, '${state}', ${cur}, ${amount})`)
  }
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/reports/cross/runs/${run}`)
  const view = page.getByTestId("cross-run")
  await expect(view.getByText("10.30 EUR")).toBeVisible()
  await expect(
    view.getByText("More than one possible match, none picked: SO-703, SO-704")
  ).toBeVisible()
  await expect(view.getByText(/days in Europe\/Bucharest/)).toBeVisible()
  await expectNoRawValues(page)
})
