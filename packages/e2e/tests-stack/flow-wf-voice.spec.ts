import { execFileSync } from "node:child_process"
import type { APIRequestContext, Page } from "@playwright/test"

import { resultView } from "../../voice/src/lib/views"
import {
  apiAs,
  container,
  cred,
  expect,
  loginFlow,
  test,
  unique,
  urls,
  type Api,
} from "../src/stack"
import { expectNoHorizontalScroll } from "../src/test"
import { receipt, scene } from "../tests/flow/task"
import { fakeAgent, startText, v } from "../tests/flow/voice"
import { fakeFlowTransport } from "./flow-voice"

// REAL API (review case list with its title, decide with its stale check), Flow and its login;
// SIMULATED only the voice side: the browser's /api/voice calls are answered here as Office does,
// reads with resultView() over the real reply, the approval with the exact request and key.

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
    {
      encoding: "utf8",
    }
  )
    .trim()
    .split("\n")[0]!
}

/** A WF-02 pair through the real API, then one over-billed line and its open case (SQL, like wf02-matching). */
async function seed(api: Api) {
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
  const [ws, conn, n] = [api.workspace, odoo.connection_id, unique()]
  const rr =
    sql(`INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
    VALUES ('${ws}', '${conn}', 'wf02_match', 'succeeded', now()) RETURNING id`)
  sql(`INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, currency_ref, state,
      source_modified_at, fetched_at, raw)
    VALUES ('${ws}', '${conn}', '${rr}', 'purchase_order', '${n}', 'EUR', 'purchase', now() - interval '1 hour', now(),
      '{"name":"PO-VOICE-${n}"}') RETURNING id`)
  sql(`INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, parent_ext_id, currency_ref,
      qty, amount, fetched_at, raw)
    VALUES ('${ws}', '${conn}', '${rr}', 'purchase_order_line', '${n}1', '${n}', 'EUR', 10, 100, now(),
      '{"product_id":[9,"Maize seed"],"product_uom_id":[1,"Bags"]}') RETURNING id`)
  const kase =
    sql(`INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason, read_run_id, evidence)
    VALUES ('${ws}', 'wf02_match', '${p.pair_id}', 'odoo:${conn}:purchase.order.line:${n}1', 'over_billed', '${rr}',
      '{"record_ids":[],"summary":"Ordered 10, received 4, billed 6."}') RETURNING id`)
  return { title: `PO-VOICE-${n} · Maize seed`, kase, readRun: rr }
}

/** What Office does for Flow: reads go to the real API; the decision is a review, approved for real. */
async function office(
  page: Page,
  request: APIRequestContext,
  api: Api,
  s: Awaited<ReturnType<typeof seed>>
) {
  const auth = { Authorization: `Bearer ${api.token}` }
  const body = {
    decision: "accept",
    reason: "Vendor sent extra bags, agreed by phone",
    snapshot_seen: s.readRun,
  }
  await page.route("**/api/voice/readiness", (route) =>
    route.fulfill({ json: { enabled: true, ready: true } })
  )
  await fakeFlowTransport(page)
  await page.route("**/api/voice/tools", async (route) => {
    const sent = route.request().postDataJSON() as {
      command?: string
      operationId?: string
    }
    if (sent.command !== "execute")
      return route.fulfill({ json: { status: "completed", data: [] } })
    if (sent.operationId === "review_cases_list") {
      const res = await request.get(
        `${urls.api}/v1${api.ws("/review-cases?status=open&workflow_key=wf02_match")}`,
        { headers: auth }
      )
      const data = await res.json()
      return route.fulfill({
        json: {
          status: "completed",
          data,
          view: resultView("review_cases_list", data),
        },
      })
    }
    // The review card names the case through its own GET, as Office's review target does.
    const one = await request.get(
      `${urls.api}/v1${api.ws(`/review-cases/${s.kase}`)}`,
      { headers: auth }
    )
    expect(one.status()).toBe(200)
    const label = ((await one.json()) as { data: { title: string } }).data.title
    return route.fulfill({
      json: {
        status: "requires_confirmation",
        data: { actionId: "0193f6b0-1c2d-7e3f-8a9b-eeeeeeeeeeee" },
        review: {
          ticket: `stack-decide-${unique()}`,
          operationId: "review_cases_decide",
          method: "POST",
          summary: "Accept a variance or request a correction",
          confirmationCode: "445566",
          confirmationPhrase: "Confirm action 445566",
          target: "review cases",
          details: {
            target: { case: s.kase },
            record: { type: "Review case", label },
            changes: body,
          },
          expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
        },
      },
    })
  })
  await page.route("**/api/voice/confirm", async (route) => {
    const sent = route.request().postDataJSON() as { decision?: string }
    if (sent.decision !== "approve")
      return route.fulfill({ json: { status: "cancelled" } })
    const res = await request.post(
      `${urls.api}/v1${api.ws(`/review-cases/${s.kase}/decide`)}`,
      {
        headers: { ...auth, "Idempotency-Key": `voice-${unique()}` },
        data: body,
      }
    )
    return route.fulfill({
      json: res.ok()
        ? {
            status: "completed",
            actionId: "0193f6b0-1c2d-7e3f-8a9b-eeeeeeeeeeee",
            data: await res.json(),
          }
        : {
            status: "failed",
            reason: res.status() === 403 ? "forbidden" : "conflict",
            actionId: "0193f6b0-1c2d-7e3f-8a9b-eeeeeeeeeeee",
          },
    })
  })
  return body
}

for (const [label, viewport] of [
  ["phone 375", { width: 375, height: 812 }],
  ["desktop 1280", { width: 1280, height: 800 }],
] as const) {
  test.describe(label, () => {
    test.use({ viewport })

    test("a review case is read by voice with its real title and accepted through the real route", async ({
      page,
      request,
    }) => {
      const who = owner()
      const api = await apiAs(request, who)
      const s = await seed(api)
      await loginFlow(page, who)
      const body = await office(page, request, api, s)
      const agent = await fakeAgent(page)
      await page.goto(`${urls.flow}/`)
      await startText(page)
      agent.call("review_cases_list", { query: { status: "open" } })
      const picture = page
        .getByRole("log")
        .first()
        .locator("[data-inline-result]")
        .locator('[data-role="result"]')
      await expect(picture).toContainText(s.title)
      await expect(picture).toContainText("Ordered 10, received 4, billed 6.")
      await expect(picture).not.toContainText("odoo:")
      agent.call("review_cases_decide", { path: { case: s.kase }, body })
      await expect(scene(page)).toContainText(s.title)
      await expect(scene(page)).not.toContainText(s.readRun)
      expect(
        sql(`SELECT status FROM review_cases WHERE id = '${s.kase}'`)
      ).toBe("open")
      await scene(page).getByRole("button", { name: v.approve }).click()
      await expect(receipt(page)).toBeVisible()
      expect(
        sql(`SELECT status FROM review_cases WHERE id = '${s.kase}'`)
      ).toBe("accepted")
      expect(
        sql(
          `SELECT decision || ':' || actor_kind FROM review_case_decisions WHERE case_id = '${s.kase}'`
        )
      ).toBe("accept:user")
      await expectNoHorizontalScroll(page)
    })
  })
}
