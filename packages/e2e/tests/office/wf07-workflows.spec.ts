import { expectNoRawValues } from "../../src/test"
import { hex64, meta1 } from "../business-approvals/fixtures"
import { expect, expectFits, test, type FakeApi } from "./fake-api"

// WF-07 order workflows against the mocked API. Shapes from contracts.md §11.11 (Sample data).

const user = (id: string, name: string) => ({ user_id: id, name })
const steps = [
  {
    key: "so",
    kind: "trigger",
    library: "sales_order_created",
    params: { pair_id: "p7", system: "odoo" },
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
      step: "artwork",
      owner_system: "flow",
      dangerous: false,
      gate: null,
      gate_passed: true,
    },
    {
      step: "shipped",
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
const version = (n: number, published: boolean) => ({
  version: n,
  spec_hash: hex64("ab"),
  spec: { v: 1, title: "Wholesale order", steps },
  validation: structuredClone(validation),
  created_by: user("u2", "Bea Author"),
  published_by: published ? user("u1", "Ada Owner") : null,
  published_at: published ? "2026-11-30T08:00:00Z" : null,
  created_at: "2026-11-30T07:00:00Z",
})
const definition = (published: boolean) => ({
  id: "d1",
  key: "wholesale",
  title: "Wholesale order",
  status: published ? "published" : "draft",
  created_by: user("u2", "Bea Author"),
  versions: [version(1, published)],
  created_at: "2026-11-30T07:00:00Z",
  updated_at: "2026-11-30T08:00:00Z",
})
const step = (n: number, key: string, status: string, extra = {}) => ({
  step_no: n,
  step_key: key,
  capability_key: null,
  status,
  output: null,
  due_at: null,
  approval_request_id: null,
  execution: null,
  updated_at: "2026-11-30T09:00:00Z",
  ...extra,
})
const run = (status: string, current: number) => ({
  id: "run1",
  definition_id: "d1",
  definition_title: "Wholesale order",
  version: 1,
  trigger_ref: "odoo:c1:sale.order:7",
  correlation_id: "vz-" + "a".repeat(32),
  status,
  current_step: current,
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
  steps: [
    step(0, "so", "done", {
      output: {
        order_id: "7",
        name: "S00007",
        amount: "1250.50",
        currency: "EUR",
      },
    }),
    step(1, "artwork", current === 1 ? "waiting" : "done", {
      approval_request_id: "a1",
    }),
    step(
      2,
      "shipped",
      current === 2 ? "waiting" : "pending",
      current === 2
        ? { due_at: "2026-12-03T09:00:00Z", output: { done_deliveries: "0" } }
        : {}
    ),
    step(3, "invoice", "pending"),
  ],
})
const approval = {
  id: "a1",
  workflow_key: "wf07_custom",
  pair_id: "p7",
  subject_ref: "wf07:run1:1",
  revision: 1,
  fingerprint: hex64("7f"),
  status: "pending",
  blocked_reasons: [],
  invalidated_reason: null,
  amount: { minor: 0, currency_ref: "XXX", decimals: 0 },
  required_permission: "integration.approve",
  requester: user("u1", "Ada Owner"),
  decision: null,
  can_decide: true,
  execution: null,
  open_incidents: [],
  snapshot: {
    v: 1,
    wf07: {
      step_key: "artwork",
      title: "Wholesale order",
      instructions: "Check the artwork.",
    },
  },
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
}
const list = <T>(rows: T[]) => ({
  data: rows,
  meta: {
    ...meta1,
    from: rows.length ? 1 : null,
    to: rows.length || null,
    total: rows.length,
  },
})

function workflowsApi(
  api: FakeApi,
  opts: {
    published?: boolean
    publish?: number
    runStatus?: string
    system?: string
  } = {}
) {
  let def = definition(opts.published ?? false)
  if (opts.system)
    for (const s of def.versions[0]!.validation.steps)
      if (s.owner_system !== "flow") s.owner_system = opts.system
  let r = run(
    opts.runStatus ?? "waiting_approval",
    opts.runStatus === "waiting_data" ? 2 : 1
  )
  return api
    .on("GET", "/workspace/:ws/workflows/definitions", () => list([def]))
    .on("GET", "/workspace/:ws/workflows/definitions/:id", () => ({
      data: def,
    }))
    .on(
      "POST",
      "/workspace/:ws/workflows/definitions/:id/versions/:v/test",
      () => ({
        data: {
          writes: 0,
          steps: [
            {
              step: "so",
              kind: "trigger",
              owner_system: "odoo",
              outcome: "Read the newest confirmed sale order.",
              data: null,
            },
            {
              step: "artwork",
              kind: "approval",
              owner_system: "flow",
              outcome: "Would ask for an approval in Flow.",
              data: null,
            },
          ],
        },
      })
    )
    .on(
      "POST",
      "/workspace/:ws/workflows/definitions/:id/versions/:v/publish",
      () => {
        if (opts.publish)
          return {
            status: opts.publish,
            body: {
              code: "four_eyes_required",
              message: "You cannot publish a version you wrote.",
            },
          }
        def = definition(true)
        return { data: def }
      }
    )
    .on("GET", "/workspace/:ws/workflows/runs", () =>
      list(opts.published ? [{ ...r, steps: [] }] : [])
    )
    .on("GET", "/workspace/:ws/workflows/runs/:id", () => ({ data: r }))
    .on("POST", "/workspace/:ws/workflows/runs/:id/resume", () => {
      r = { ...run("running", 3) }
      return { data: r }
    })
    .on("GET", "/workspace/:ws/approvals/requests/:id", () => ({
      data: approval,
    }))
    .on("POST", "/workspace/:ws/approvals/requests/:id/approve", () => ({
      data: { ...approval, status: "approved", can_decide: false },
    }))
}

test("shows the steps with owner and checks, tests, and publishes a draft", async ({
  page,
  api,
}) => {
  workflowsApi(api)
  await page.goto("/integrations/workflows")
  await expect(
    page.getByRole("heading", { name: "Order workflows", level: 1 })
  ).toBeVisible()
  await page
    .getByTestId("workflow-list")
    .getByRole("button", { name: /Wholesale order/ })
    .click()
  const stepsList = page.getByTestId("workflow-step")
  await expect(stepsList).toHaveCount(4)
  await expect(stepsList.nth(0).getByText("New sales order")).toBeVisible()
  await expect(
    stepsList.nth(0).getByText("Documented contract only")
  ).toBeVisible()
  await expect(
    stepsList.nth(1).getByText("Flow", { exact: true })
  ).toBeVisible()
  await expect(stepsList.nth(2).getByText("Wait for delivery")).toBeVisible()
  await expect(
    page.getByText(/Verified against the documented Odoo and NetSuite contract/)
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)

  await page.getByRole("button", { name: "Test run" }).click()
  await expect(
    page
      .getByTestId("test-result")
      .getByText("Changes made in Odoo or NetSuite: 0")
  ).toBeVisible()

  await page.getByRole("button", { name: "Publish" }).click()
  await expect(
    page.getByText("Published. New orders now use this version.")
  ).toBeVisible()
  const call = api.callsTo(
    "POST",
    "/workspace/:ws/workflows/definitions/:id/versions/:v/publish"
  )
  expect(call).toHaveLength(1)
  expect(call[0]!.headers["idempotency-key"]).toMatch(/^[0-9a-f-]{36}$/)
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
    await expectNoRawValues(page)
  })
})

test("a run waiting for approval is approved from its timeline", async ({
  page,
  api,
}) => {
  workflowsApi(api, { published: true })
  await page.goto("/integrations/workflows")
  await page.getByTestId("workflow-list").getByRole("button").first().click()
  await page
    .getByTestId("run-list")
    .getByRole("button", { name: /Sales order 7/ })
    .click()
  const timeline = page.getByTestId("run-timeline")
  await expect(timeline.getByText("Order S00007: 1250.50 EUR")).toBeVisible()
  const card = timeline.getByTestId("workflow-approval")
  await expect(card.getByText("Check the artwork.")).toBeVisible()
  await card.getByRole("button", { name: "Approve" }).click()
  await expect(
    page.getByText("Decision saved. The run continues within a minute.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/approvals/requests/:id/approve")[0]!
      .body
  ).toEqual({
    fingerprint: hex64("7f"),
  })
  await expectFits(page)
  await expectNoRawValues(page)
})

test("a late delivery is confirmed by hand with a reason", async ({
  page,
  api,
}) => {
  workflowsApi(api, { published: true, runStatus: "waiting_data" })
  await page.goto("/integrations/workflows")
  await page.getByTestId("workflow-list").getByRole("button").first().click()
  await page.getByTestId("run-list").getByRole("button").first().click()
  const timeline = page.getByTestId("run-timeline")
  await expect(timeline.getByText(/Deadline/)).toBeVisible()
  await timeline
    .getByLabel("Reason")
    .first()
    .fill("Customer confirmed by phone")
  await timeline.getByRole("button", { name: "Confirm delivered" }).click()
  await expect(
    page.getByText("Marked done. The run continues within a minute.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/runs/:id/resume")[0]!.body
  ).toEqual({
    reason: "Customer confirmed by phone",
  })
  await expectNoRawValues(page)
})

test("a Zoho order workflow names Zoho Inventory as the step owner", async ({
  page,
  api,
}) => {
  workflowsApi(api, { system: "zoho_inventory" })
  await page.goto("/integrations/workflows")
  await page
    .getByTestId("workflow-list")
    .getByRole("button", { name: /Wholesale order/ })
    .click()
  const stepsList = page.getByTestId("workflow-step")
  await expect(
    stepsList.nth(0).getByText("Zoho Inventory", { exact: true })
  ).toBeVisible()
  await expectFits(page)
  await expectNoRawValues(page)
})

test("no workflows shows the calm empty state", async ({ page, api }) => {
  api.on("GET", "/workspace/:ws/workflows/definitions", () => list([]))
  await page.goto("/integrations/workflows")
  await expect(page.getByText("No workflows yet")).toBeVisible()
  await expectFits(page)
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
    api.on("GET", "/workspace/:ws/workflows/definitions", () => ({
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
