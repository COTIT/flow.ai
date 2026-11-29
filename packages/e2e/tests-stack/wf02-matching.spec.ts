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

// WF-02 PO matching against the real API (INTEGRATIONS_PROVIDERS=fake). Connections and the pair
// go through the real API; each test inserts its own read run, match run and case with SQL.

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

async function pair(api: Api) {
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
  const p = await api.post<{ pair_id: string }>(api.ws("/integrations/pairs"), {
    workflow_key: "wf02_match",
    source_connection_id: odoo.connection_id,
    target_connection_id: netsuite.connection_id,
  })
  return { pairId: p.pair_id, odoo: odoo.connection_id }
}

/** One over-billed PO line (10 ordered, 4 received, 6 billed) with its open case. */
async function seed(request: APIRequestContext) {
  const api = await apiAs(request, owner())
  const { pairId, odoo } = await pair(api)
  const n = unique()
  const ws = api.workspace
  const rr =
    sql(`INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
    VALUES ('${ws}', '${odoo}', 'wf02_match', 'succeeded', now()) RETURNING id`)
  const po =
    sql(`INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
      currency_ref, state, source_modified_at, fetched_at, raw)
    VALUES ('${ws}', '${odoo}', '${rr}', 'purchase_order', '${n}', 'EUR', 'purchase',
      now() - interval '1 hour', now(), '{"name":"PO-E2E-${n}"}') RETURNING id`)
  const line =
    sql(`INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
      parent_ext_id, currency_ref, qty, amount, fetched_at, raw)
    VALUES ('${ws}', '${odoo}', '${rr}', 'purchase_order_line', '${n}1', '${n}', 'EUR', 10, 100,
      now(), '{"product_id":[9,"Maize seed"],"product_uom_id":[1,"Bags"]}') RETURNING id`)
  const lineRef = `odoo:${odoo}:purchase.order.line:${n}1`
  const run =
    sql(`INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status)
    VALUES ('${ws}', '${pairId}', 'odoo:${odoo}:purchase.order:${n}', '${rr}', repeat('b', 64), 'done')
    RETURNING id`)
  sql(`INSERT INTO match_lines (workspace_id, run_id, po_line_ref, ordered_qty, received_qty,
      billed_qty, currency_ref, control, result, reasons, record_ids)
    VALUES ('${ws}', '${run}', '${lineRef}', 10, 4, 6, 'EUR', 'received', 'mismatch',
      '{over_billed}', ARRAY['${po}'::uuid, '${line}'::uuid])`)
  const kase =
    sql(`INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref,
      reason, read_run_id, evidence)
    VALUES ('${ws}', 'wf02_match', '${pairId}', '${lineRef}', 'over_billed', '${rr}',
      '{"record_ids":[],"summary":"Ordered 10, received 4, billed 6."}') RETURNING id`)
  return { name: `PO-E2E-${n}`, kase }
}

test("an over-billed line shows its three quantities and a variance is accepted", async ({
  page,
  request,
}) => {
  const s = await seed(request)
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/integrations/matching`)
  await page.getByRole("button", { name: "Mismatch", exact: true }).click()
  await page
    .getByTestId("match-table")
    .getByRole("button", { name: new RegExp(s.name) })
    .click()
  const line = page.getByTestId("match-line")
  await expect(line.getByText("Maize seed", { exact: true })).toBeVisible()
  await expect(line.getByText("6 Bags")).toBeVisible()
  const card = page.getByTestId("review-case")
  await expect(
    card.getByText("Ordered 10, received 4, billed 6.")
  ).toBeVisible()
  await card
    .getByLabel("Reason")
    .fill("Vendor sent extra bags, agreed by phone")
  await card.getByRole("button", { name: "Accept variance" }).click()
  await expect(page.getByText("Decision saved")).toBeVisible()
  await expectNoRawValues(page)
  expect(sql(`SELECT status FROM review_cases WHERE id = '${s.kase}'`)).toBe(
    "accepted"
  )
  expect(
    sql(
      `SELECT decision || ':' || actor_kind FROM review_case_decisions WHERE case_id = '${s.kase}'`
    )
  ).toBe("accept:user")
})
