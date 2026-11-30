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

// WF-04 stock check against the real API (INTEGRATIONS_PROVIDERS=fake). Connections, the pair,
// the product mapping and the location pair go through the real API; the finished check, its
// line and case are inserted with SQL (the fake provider holds no stock).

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
    workflow_key: "wf04_stock",
    source_connection_id: odoo.connection_id,
    target_connection_id: netsuite.connection_id,
  })
  return { pairId: p.pair_id, odoo: odoo.connection_id }
}

/** One product (12 in Odoo, 9 in NetSuite) in one location pair, with its open case. */
async function seed(request: APIRequestContext) {
  const api = await apiAs(request, owner())
  const { pairId, odoo } = await pair(api)
  const n = unique()
  const ws = api.workspace
  await api.post(api.ws(`/integrations/pairs/${pairId}/mappings`), {
    entity: "product",
    source_id: `9${n}`.slice(0, 12),
    target_id: "20",
    source_label: `Maize ${n}`,
  })
  await api.post(api.ws(`/integrations/pairs/${pairId}/stock-scopes`), {
    scopes: [
      {
        odoo_location_ids: ["8"],
        netsuite_location_id: "3",
        expected_equal: true,
        label: "Main WH",
      },
    ],
  })
  const map = sql(
    `SELECT id FROM integration_mappings WHERE pair_id = '${pairId}' AND entity = 'product'`
  )
  const scope = sql(
    `SELECT id FROM stock_location_scopes WHERE pair_id = '${pairId}'`
  )
  const rr =
    sql(`INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
    VALUES ('${ws}', '${odoo}', 'wf04_stock', 'succeeded', now()) RETURNING id`)
  const check =
    sql(`INSERT INTO stock_checks (workspace_id, pair_id, odoo_read_run_id, freshness_minutes, status)
    VALUES ('${ws}', '${pairId}', '${rr}', 60, 'done') RETURNING id`)
  sql(`INSERT INTO stock_check_lines (workspace_id, check_id, item_map_id, scope_id, odoo_qty,
      netsuite_qty, diff, odoo_fetched_at, netsuite_fetched_at, result)
    VALUES ('${ws}', '${check}', '${map}', '${scope}', 12, 9, 3, now(), now(), 'discrepancy')`)
  const kase =
    sql(`INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref,
      reason, read_run_id, evidence)
    VALUES ('${ws}', 'wf04_stock', '${pairId}', 'stock:${scope}:${map}', 'stock_discrepancy', '${rr}',
      '{"record_ids":[],"summary":"On hand: Odoo 12, NetSuite 9."}') RETURNING id`)
  return { pairId, kase, item: `Maize ${n}` }
}

test("a stock difference shows both sides and is explained; Check now queues a check", async ({
  page,
  request,
}) => {
  const s = await seed(request)
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/integrations/stock?pair=${s.pairId}`)
  await expect(page.getByTestId("stock-scope-row")).toHaveCount(1)
  const line = page.getByTestId("stock-line")
  await expect(line.getByText(`${s.item} · Main WH`)).toBeVisible()
  await expect(line.getByText("Differs", { exact: true })).toBeVisible()
  const card = page.getByTestId("review-case")
  await expect(card.getByText("On hand: Odoo 12, NetSuite 9.")).toBeVisible()
  await card.getByLabel("Reason").fill("Bags counted twice in Odoo")
  await card.getByRole("button", { name: "Explained" }).click()
  await expect(page.getByText("Decision saved")).toBeVisible()
  await expectNoRawValues(page)
  expect(sql(`SELECT status FROM review_cases WHERE id = '${s.kase}'`)).toBe(
    "accepted"
  )
  await page.getByRole("button", { name: "Check now" }).click()
  await expect(page.getByText(/Check queued/)).toBeVisible()
  expect(
    sql(`SELECT count(*) FROM stock_checks WHERE pair_id = '${s.pairId}'`)
  ).toBe("2")
})
