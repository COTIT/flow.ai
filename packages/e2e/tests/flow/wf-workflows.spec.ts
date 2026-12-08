import { expectNoRawValues } from "../../src/test"
import { hex64 } from "../business-approvals/fixtures"
import type { FakeApi } from "../office/fake-api"
import { expect, test } from "./storefront-api"
import { expectFits, expectHubLink, list, needsYou } from "./wf-c"

// WF-07 order workflows in Flow: the shared screen in the Flow frame, with how many steps wait
// on a person and one tap to Flow's approvals (Sample data, contracts.md §11.11).

const user = (id: string, name: string) => ({ user_id: id, name })
const steps = [
  {
    key: "so",
    kind: "trigger",
    library: "sales_order_created",
    params: { pair_id: "p7", system: "odoo" },
  },
  {
    key: "invoice",
    kind: "manual_handoff",
    library: "manual_handoff",
    instructions: "Create the invoice in NetSuite.",
  },
]
const validation = {
  ok: true,
  errors: [],
  steps: [
    {
      step: "so",
      owner_system: "odoo",
      dangerous: false,
      gate: "L11",
      gate_passed: false,
    },
    {
      step: "invoice",
      owner_system: "flow",
      dangerous: false,
      gate: null,
      gate_passed: true,
    },
  ],
}
const definition = {
  id: "d1",
  key: "wholesale",
  title: "Wholesale order",
  status: "draft",
  created_by: user("u2", "Bea Author"),
  versions: [
    {
      version: 1,
      spec_hash: hex64("ab"),
      spec: { v: 1, title: "Wholesale order", steps },
      validation,
      created_by: user("u2", "Bea Author"),
      published_by: null,
      published_at: null,
      created_at: "2026-11-30T07:00:00Z",
    },
  ],
  created_at: "2026-11-30T07:00:00Z",
  updated_at: "2026-11-30T08:00:00Z",
}
const waiting = {
  id: "run2",
  definition_id: "d1",
  definition_title: "Wholesale order",
  version: 1,
  trigger_ref: "odoo:c1:sale.order:8",
  correlation_id: "vz-" + "b".repeat(32),
  status: "waiting_handoff",
  current_step: 1,
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
  steps: [],
}

/** Status filters the runs list was asked for. */
const runQueries: string[] = []

function workflowsApi(
  api: FakeApi,
  { defs = [definition], runs = [waiting], publish = 0 } = {}
) {
  runQueries.length = 0
  return api
    .on("GET", "/workspace/:ws/workflows/definitions", () => list(defs))
    .on("GET", "/workspace/:ws/workflows/definitions/:id", () => ({
      data: definition,
    }))
    .on(
      "POST",
      "/workspace/:ws/workflows/definitions/:id/versions/:v/publish",
      () =>
        publish
          ? {
              status: publish,
              body: {
                code: "four_eyes_required",
                message: "You cannot publish a version you wrote.",
              },
            }
          : { data: { ...definition, status: "published" } }
    )
    .on("GET", "/workspace/:ws/workflows/runs", ({ query }) => {
      runQueries.push(query.toString())
      return list(query.get("status") ? runs : [])
    })
}

test("order workflows in Flow: steps waiting on a person lead to approvals, then publish", async ({
  page,
  api,
}) => {
  workflowsApi(api)
  await page.goto("/integrations/workflows")
  await expect(
    page.getByRole("heading", { name: "Order workflows", level: 1 })
  ).toBeVisible()
  await expectHubLink(page)
  await expect(needsYou(page)).toContainText(
    "Needs you now: 1 workflow step waits on a person"
  )
  await expect(
    needsYou(page).getByRole("link", { name: "Open approvals" })
  ).toHaveAttribute("href", "/approvals/purchases")
  expect(runQueries.some((q) => q.includes("waiting_approval"))).toBe(true)
  await expectFits(page)
  await expectNoRawValues(page)

  await page
    .getByTestId("workflow-list")
    .getByRole("button", { name: /Wholesale order/ })
    .click()
  await expect(page.getByTestId("workflow-step")).toHaveCount(2)
  await page.getByRole("button", { name: "Publish" }).click()
  await expect(
    page.getByText("Published. New orders now use this version.")
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("no workflows and nothing waiting: calm empty state", async ({
  page,
  api,
}) => {
  workflowsApi(api, { defs: [], runs: [] })
  await page.goto("/integrations/workflows")
  await expect(page.getByText("No workflows yet")).toBeVisible()
  await expect(needsYou(page)).toHaveText("Nothing needs you now.")
  await expectFits(page)
  await expectNoRawValues(page)
})

test.describe("four eyes", () => {
  test.use({
    allow: {
      responses: [
        {
          url: "/v1/workspace/w1/workflows/definitions/d1/versions/1/publish",
          status: 403,
        },
      ],
    },
  })

  test("the author cannot publish and is told why in words", async ({
    page,
    api,
  }) => {
    workflowsApi(api, { publish: 403 })
    await page.goto("/integrations/workflows")
    await page.getByTestId("workflow-list").getByRole("button").first().click()
    await page.getByRole("button", { name: "Publish" }).click()
    await expect(
      page.getByText("You wrote this version, so someone else must publish it.")
    ).toBeVisible()
    await expectFits(page)
    await expectNoRawValues(page)
  })
})

test.describe("load error", () => {
  test.use({
    allow: {
      responses: [
        { url: "/v1/workspace/w1/workflows/definitions?page=1", status: 500 },
      ],
    },
  })

  test("a failed load says so in words with Try again", async ({
    page,
    api,
  }) => {
    workflowsApi(api).on("GET", "/workspace/:ws/workflows/definitions", () => ({
      status: 500,
      body: { message: "Server Error" },
    }))
    await page.goto("/integrations/workflows")
    await expect(page.getByText("Could not load this")).toBeVisible({
      timeout: 20_000,
    })
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
    await expectNoRawValues(page)
  })
})
