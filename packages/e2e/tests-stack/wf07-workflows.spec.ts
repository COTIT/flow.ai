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
import { expectNoRawValues, markInjected } from "../src/test"

// WF-07 order workflows against the real API (INTEGRATIONS_PROVIDERS=fake). Connections, the pair
// and the draft go through the real API; the waiting run is inserted with SQL (the tick needs a
// live Odoo).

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
    workflow_key: "wf07_custom",
    source_connection_id: odoo.connection_id,
    target_connection_id: netsuite.connection_id,
  })
  return p.pair_id
}

/** A draft written by the owner (as Sayla would draft it) and one run waiting for a hand-off. */
async function seed(request: APIRequestContext) {
  const api = await apiAs(request, owner())
  const pairId = await pair(api)
  const title = `Wholesale ${unique()}`
  const steps = [
    {
      key: "so",
      kind: "trigger",
      library: "sales_order_created",
      params: { pair_id: pairId, system: "odoo" },
    },
    {
      key: "artwork",
      kind: "approval",
      library: "approval",
      instructions: "Check the artwork.",
    },
    {
      key: "shipped",
      kind: "wait_until",
      library: "wait_fulfillment",
      params: { system: "odoo", deadline_hours: 72 },
    },
    {
      key: "invoice",
      kind: "manual_handoff",
      library: "manual_handoff",
      instructions: "Create the invoice in NetSuite.",
    },
  ]
  const d = await api.post<{ definition_id: string }>(
    api.ws("/workflows/definitions"),
    {
      key: `w${unique()
        .toLowerCase()
        .replace(/[^a-z0-9]/g, "")}`.slice(0, 60),
      title,
      steps,
    }
  )
  const ws = api.workspace
  const version = sql(
    `SELECT id FROM workflow_definition_versions WHERE workspace_id = '${ws}' AND definition_id = '${d.definition_id}'`
  )
  const run =
    sql(`INSERT INTO workflow_runs (workspace_id, version_id, trigger_ref, correlation_id, status, current_step)
    VALUES ('${ws}', '${version}', 'odoo:x:sale.order:9', 'vz-' || md5(random()::text), 'waiting_handoff', 3) RETURNING id`)
  sql(`INSERT INTO workflow_run_steps (workspace_id, run_id, step_no, step_key, status, output)
    SELECT '${ws}', '${run}', n, k, s, CASE WHEN n = 3 THEN '{"instructions":"Create the invoice in NetSuite."}'::jsonb END
    FROM unnest(ARRAY[0, 1, 2, 3], ARRAY['so', 'artwork', 'shipped', 'invoice'],
                ARRAY['done', 'done', 'done', 'handed_off']) AS x(n, k, s)`)
  return { title, run }
}

test("a drafted workflow shows its steps; its author cannot publish it; a hand-off is marked done", async ({
  page,
  request,
}) => {
  const s = await seed(request)
  await loginOffice(page, owner())
  await page.goto(`${urls.office}/integrations/workflows`)
  await page
    .getByTestId("workflow-list")
    .getByRole("button", { name: new RegExp(s.title) })
    .click()
  await expect(page.getByTestId("workflow-step")).toHaveCount(4)
  await expect(page.getByText("No problems found")).toBeVisible()

  await page.getByRole("button", { name: "Test run" }).click()
  await expect(
    page
      .getByTestId("test-result")
      .getByText("Changes made in Odoo or NetSuite: 0")
  ).toBeVisible()

  // The author's own publish is refused on purpose (four eyes): an expected 403.
  markInjected(page, {
    test: (url) => new URL(url).pathname.endsWith("/versions/1/publish"),
  })
  await page.getByRole("button", { name: "Publish" }).click()
  await expect(
    page.getByText("You wrote this version, so someone else must publish it.")
  ).toBeVisible()
  expect(
    sql(`SELECT count(*) FROM workflow_definition_versions v JOIN workflow_definitions d ON d.id = v.definition_id
    WHERE d.title = '${s.title}' AND v.published_at IS NOT NULL`)
  ).toBe("0")

  await page.getByTestId("run-list").getByRole("button").first().click()
  const timeline = page.getByTestId("run-timeline")
  await timeline.getByLabel("Reason").first().fill("Invoice made by hand")
  await timeline.getByRole("button", { name: "Mark done" }).click()
  await expect(
    page.getByText("Marked done. The run continues within a minute.")
  ).toBeVisible()
  await expectNoRawValues(page)
  expect(
    sql(
      `SELECT status || ':' || current_step FROM workflow_runs WHERE id = '${s.run}'`
    )
  ).toBe("running:4")
})
