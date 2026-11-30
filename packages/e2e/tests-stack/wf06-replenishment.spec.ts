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

// WF-06 replenishment against the real API (INTEGRATIONS_PROVIDERS=fake). Connections and the pair
// go through the real API; the proposal is inserted with SQL (the fake provider holds no Odoo
// rules). Submit and approve run through the UI; the worker stops the execution in words because
// the fake provider is not a live Odoo.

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
    workflow_key: "wf06_replenish",
    source_connection_id: odoo.connection_id,
    target_connection_id: netsuite.connection_id,
  })
  return { pairId: p.pair_id, odoo: odoo.connection_id }
}

/** One draft proposal: 3 × 1.335 EUR, estimate 4.01. */
async function seed(request: APIRequestContext) {
  const api = await apiAs(request, owner())
  const { pairId, odoo } = await pair(api)
  const n = unique()
  const ws = api.workspace
  const rr =
    sql(`INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
    VALUES ('${ws}', '${odoo}', 'wf06_replenish', 'succeeded', now()) RETURNING id`)
  const product = `Maize E2E ${n}`
  const rationale = {
    min: "10.0",
    max: "20.0",
    forecast: "0.0",
    in_progress: "0",
    qty_to_order: "3",
    netsuite_on_order: "0",
    read_run_ids: [rr],
    labels: {
      product,
      location: "WH/Stock",
      supplier: "Verzo Vendor One",
      uom: "Units",
    },
  }
  const quoted = JSON.stringify(rationale).replaceAll("'", "''")
  const id =
    sql(`INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref,
      product_ref, location_ref, supplier_ref, qty, uom_ref, unit_price, currency_ref, est_cost,
      rationale, status)
    VALUES ('${ws}', '${pairId}', 'odoo:${odoo}:stock.warehouse.orderpoint:${n}',
      'odoo:${odoo}:product.product:3', 'odoo:${odoo}:stock.location:5',
      'odoo:${odoo}:res.partner:8', 3, 'odoo:${odoo}:uom.uom:1', 1.335, 'EUR', 4.01,
      '${quoted}'::jsonb, 'draft') RETURNING id`)
  return { id, product }
}

test("a proposal is sent for approval, approved by another person, and stopped in words without live Odoo", async ({
  page,
  request,
}) => {
  const s = await seed(request)
  const other = await apiAs(request, cred("office (RUAHA)", "admin"))
  const otherId = (await other.get<{ user: { id: string } }>("/me")).user.id
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/integrations/replenishment`)
  const card = page
    .getByTestId("replenish-proposal")
    .filter({ hasText: s.product })
  await expect(card.getByText("Order 3 Units")).toBeVisible()
  await expect(card.getByText("4.01 EUR")).toBeVisible()
  await card.getByRole("button", { name: "Ask for approval" }).click()
  await expect(page.getByText("Sent for approval")).toBeVisible()
  await expectNoRawValues(page)
  const req = sql(
    `SELECT approval_request_id FROM replenish_proposals WHERE id = '${s.id}'`
  )
  expect(
    sql(`SELECT amount_minor FROM approval_requests WHERE id = '${req}'`)
  ).toBe("401")
  // four eyes: hand the request to another requester so the owner may decide
  sql(
    `UPDATE approval_requests SET requester_user_id = '${otherId}' WHERE id = '${req}'`
  )

  await page.goto(`${urls.office}/approvals/purchases`)
  await page
    .getByRole("button", {
      name: /Replenishment proposal/,
    })
    .click()
  await expect(
    page.getByTestId("replenish-approval").getByText("WH/Stock")
  ).toBeVisible()
  await page.getByRole("button", { name: "Approve" }).click()
  await expect(page.getByText(/^Approved/).first()).toBeVisible()
  await expectNoRawValues(page)
  expect(
    sql(`SELECT status FROM replenish_proposals WHERE id = '${s.id}'`)
  ).toBe("executing")
  // The worker may run `wf06_execute` already: the fake provider is not a live Odoo, so it stops
  // before any call; never succeeded.
  expect(["queued", "running", "blocked"]).toContain(
    sql(
      `SELECT e.status FROM workflow_executions e JOIN replenish_proposals p ON p.execution_id = e.id WHERE p.id = '${s.id}'`
    )
  )
  await page.goto(`${urls.office}/integrations/replenishment`)
  await expect(card.getByText("Ordering")).toBeVisible()
  await expectNoRawValues(page)
})
