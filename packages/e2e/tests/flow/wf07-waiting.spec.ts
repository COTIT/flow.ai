import { expectNoRawValues } from "../../src/test"
import { approvalsApi, meta1 } from "../business-approvals/fixtures"
import { expect, test } from "./storefront-api"

// WF-07 in Flow: workflow steps that wait on a person sit below the purchase approvals, one
// primary action each (Sample data, contracts.md §11.11).

const run = {
  id: "run2",
  definition_id: "d1",
  definition_title: "Wholesale order",
  version: 1,
  trigger_ref: "odoo:c1:sale.order:8",
  correlation_id: "vz-" + "b".repeat(32),
  status: "waiting_handoff",
  current_step: 3,
  created_at: "2026-11-30T09:00:00Z",
  updated_at: "2026-11-30T09:00:00Z",
  steps: [
    {
      step_no: 3,
      step_key: "invoice",
      capability_key: null,
      status: "handed_off",
      output: { instructions: "Create the invoice in NetSuite." },
      due_at: null,
      approval_request_id: null,
      execution: null,
      updated_at: "2026-11-30T09:00:00Z",
    },
  ],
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

test("a hand-off waiting on a person is marked done with one action", async ({
  page,
  api,
}) => {
  approvalsApi(api, [])
  api
    .on("GET", "/workspace/:ws/workflows/runs", () =>
      list([{ ...run, steps: [] }])
    )
    .on("GET", "/workspace/:ws/workflows/runs/:id", () => ({ data: run }))
    .on("POST", "/workspace/:ws/workflows/runs/:id/resume", () => ({
      data: { ...run, status: "running", current_step: 4 },
    }))
  await page.goto("/approvals/purchases")
  const waiting = page.getByTestId("waiting-runs")
  await expect(
    waiting.getByRole("heading", { name: "Workflow steps waiting" })
  ).toBeVisible()
  await expect(
    waiting.getByText("Create the invoice in NetSuite.")
  ).toBeVisible()
  await waiting.getByLabel("Reason").fill("Invoice INV-88 made")
  await waiting.getByRole("button", { name: "Mark done" }).click()
  await expect(
    waiting.getByText("Marked done. The run continues within a minute.")
  ).toBeVisible()
  expect(
    api.callsTo("POST", "/workspace/:ws/workflows/runs/:id/resume")[0]!.body
  ).toEqual({
    reason: "Invoice INV-88 made",
  })
  await expectNoRawValues(page)
})

test("nothing waiting shows the calm empty state", async ({ page, api }) => {
  approvalsApi(api, [])
  await page.goto("/approvals/purchases")
  await expect(
    page.getByTestId("waiting-runs").getByText("Nothing is waiting")
  ).toBeVisible()
})
