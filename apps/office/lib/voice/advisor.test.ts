import { describe, expect, it, vi } from "vitest"
import { advise, planReads } from "./advisor"
import { discoverTools } from "./catalog"
import type { VoiceContext } from "./server"
import { scenarios } from "./advisor.fixture"

const owner: VoiceContext = {
  apiUrl: "https://example.invalid",
  token: "test",
  workspaceId: "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b",
  permissions: ["workspace_owner"],
}
const overview = { operationId: "attention_advisor" }

describe("financial analysis graph", () => {
  it("isolates denied, invalid and failed branches and deduplicates reads", async () => {
    const run = vi.fn(async (action: { operationId: string }) => {
      if (action.operationId === "attention_summary") throw new Error("timeout")
      return { status: "completed" as const, data: { data: { items: [] } } }
    })
    const outcome = await advise(
      [
        overview,
        null,
        { operationId: "accounting_balance_sheet" },
        { operationId: "attention_summary" },
        overview,
        {
          operationId: "attention_priorities",
          arguments: { query: { workspace: "other" } },
        },
      ],
      { ...owner, permissions: ["stock.list"] },
      run
    )
    expect(run).toHaveBeenCalledTimes(2)
    expect(outcome.status).toBe("partial")
    expect(outcome.data).toMatchObject({
      evidence: [
        "completed",
        "invalid",
        "denied",
        "unavailable",
        "completed",
        "invalid",
      ].map((status) => ({ status })),
    })
  })
  it("distinguishes disabled monitoring from a clean report", async () => {
    const outcome = await advise([overview], owner, async () => ({
      status: "completed",
      data: { data: null },
    }))
    expect(outcome.data).toEqual({
      evidence: [{ operation: "attention_advisor", status: "disabled" }],
    })
  })
  it("returns a permitted order shipment without disclosing profit", async () => {
    const run = vi.fn(async () => ({
      status: "completed" as const,
      data: { tracking: "example" },
    }))
    const result = await advise(
      [
        {
          operationId: "shipments_list",
          arguments: { path: { order: owner.workspaceId } },
        },
        { operationId: "accounting_profit_and_loss" },
      ],
      { ...owner, permissions: ["shipment.list"] },
      run
    )
    expect(run).toHaveBeenCalledTimes(1)
    expect(result.data).toEqual({
      evidence: [
        {
          operation: "shipments_list",
          status: "completed",
          data: { tracking: "example" },
        },
        { operation: "restricted", status: "denied" },
      ],
    })
  })
  it("blocks writes, arbitrary URLs and unrelated tools even for owners", () => {
    for (const operationId of [
      "accounting_journals_post",
      "attention_advisor_update",
      "assistant_actions_get",
      "https://example.com",
      "users_me",
    ])
      expect(planReads([{ operationId }], owner)[0]?.status).toBe("denied")
    expect(() => planReads(Array(7).fill(overview), owner)).toThrow()
  })
  it("keeps financial tools out of field worker discovery", () => {
    for (const id of [
      "accounting_profit_and_loss",
      "attention_advisor",
      "pricing_calculate_marge",
      "supplier_bills_list",
    ])
      expect(
        discoverTools(id, ["farm:field_officer", "product.view_margin"])
      ).toEqual([])
  })
  it("finds an advisor in each language", () => {
    for (const query of [
      "Where are we losing money and what can we do about it?",
      "Waar verliezen we geld?",
      "Tunapoteza pesa wapi?",
    ])
      expect(
        discoverTools(query, owner.permissions).map((t) => t.id)
      ).toContain("attention_advisor")
  })
  it("covers unique compound requests and validates each expected tool plan", () => {
    expect(new Set(scenarios.map((x) => x.text)).size).toBeGreaterThanOrEqual(
      200
    )
    for (const scenario of scenarios) {
      const plan = planReads(scenario.reads, owner)
      expect(
        plan.every((step) => step.action && !step.action.write),
        scenario.text
      ).toBe(true)
    }
  })
})
