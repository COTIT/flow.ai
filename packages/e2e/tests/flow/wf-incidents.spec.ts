import { expectNoRawValues } from "../../src/test"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectHubLink, list, needsYou } from "./wf-c"

// WF-03 sync problems in Flow: the shared screen in the Flow frame, with how many are open and
// the voice question that reads them out (Sample data, contracts.md §11.7).

const late = {
  id: "i1",
  kind: "exchange_late",
  subject_ref: "odoo:c1:purchase.order:17",
  status: "open",
  pair_id: "p1",
  approval_request_id: "r5",
  execution_id: "e2",
  detail: {},
  note: null,
  resolved_by: null,
  created_at: "2026-11-21T09:00:00Z",
  category: "unknown_outcome",
  diagnosis: {
    sentence:
      "We sent the record but could not confirm it arrived. Check the other system before trying again.",
    records: [{ subject_ref: "odoo:c1:purchase.order:17", target_id: null }],
    last_attempt: { attempt_no: 1, outcome: "ambiguous", http_status: null },
  },
  verified_at: null,
  resolution_kind: null,
}
const refused = {
  ...late,
  id: "i2",
  kind: "mapping_invalid",
  category: "data",
  approval_request_id: null,
  execution_id: null,
  diagnosis: {
    ...late.diagnosis,
    sentence:
      "The other system refused a mapped value. Check the mappings for this pair.",
  },
}
const detailOf = (i: typeof late) => ({
  ...i,
  expectation: null,
  timeline: [
    {
      kind: "write_intent",
      actor_kind: "system",
      created_at: "2026-11-21T09:00:00Z",
      summary: "Ready to create the order",
    },
  ],
})

function incidentsApi(api: FakeApi, rows = [late, refused]) {
  const byId = new Map(
    rows.map((r) => [r.id, structuredClone(r) as typeof late])
  )
  return api
    .on("GET", "/workspace/:ws/workflows/incidents", ({ query }) =>
      list(
        [...byId.values()].filter(
          (r) =>
            r.status === (query.get("status") ?? "open") &&
            (!query.get("category") || r.category === query.get("category"))
        )
      )
    )
    .on("GET", "/workspace/:ws/workflows/incidents/:id", ({ params }) => ({
      data: detailOf(byId.get(params[1]!)!),
    }))
    .on(
      "POST",
      "/workspace/:ws/workflows/incidents/:id/resolve",
      ({ params, body }) => {
        const r = byId.get(params[1]!)!
        Object.assign(r, {
          status: "resolved",
          note: (body as { note: string }).note,
          resolution_kind: "manual_closed",
          resolved_by: "u2",
        })
        return { data: r }
      }
    )
}

test("sync problems in Flow: how many are open, the voice question, close one by hand", async ({
  page,
  api,
}) => {
  incidentsApi(api)
  await page.goto("/integrations/incidents")
  await expect(
    page.getByRole("heading", { name: "Sync problems", level: 1 })
  ).toBeVisible()
  await expectHubLink(page)
  await expect(needsYou(page)).toHaveText("Needs you now: 2 sync problems open")
  await expect(page.getByText("Or say “Any sync problems?”")).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page
    .getByTestId("incident-list")
    .getByRole("button", { name: /Mapping refused/ })
    .click()
  const detail = page.getByTestId("incident-detail")
  await detail.getByRole("button", { name: "Close by hand" }).click()
  await detail.getByLabel("What did you do?").fill("Fixed the vendor mapping")
  await detail.getByRole("button", { name: "Close problem" }).click()
  await expect(detail.getByText("Closed by hand").first()).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/incidents/:id/resolve")[0]!
      .body
  ).toEqual({
    note: "Fixed the vendor mapping",
    resolution_kind: "manual_closed",
  })
  await expect(needsYou(page)).toHaveText("Needs you now: 1 sync problem open")
  await expectFits(page)
})

test("no problems: nothing needs you and the calm empty state", async ({
  page,
  api,
}) => {
  incidentsApi(api, [])
  await page.goto("/integrations/incidents")
  await expect(needsYou(page)).toHaveText("Nothing needs you now.")
  await expect(
    page.getByText("No sync problems. Everything Flow sent has arrived.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/incidents?status=open",
          status: 500,
        },
      ],
    },
  })

  test("a failed load says so in words, and claims nothing about what needs you", async ({
    page,
    api,
  }) => {
    api.on("GET", "/workspace/:ws/workflows/incidents", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/integrations/incidents")
    await expect(
      page.getByText("Sync problems could not be loaded.")
    ).toBeVisible({ timeout: 20_000 })
    await expect(needsYou(page)).toHaveCount(0)
    await expectFits(page)
    await expectNoRawValues(page)
  })
})
