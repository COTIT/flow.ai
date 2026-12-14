import { expect, it } from "vitest"
import { savedRead, visibleRead } from "./cache"

it("persists only vetted reads for the verified workspace", () => {
  for (const name of [
    "attention",
    "attention/priorities",
    "sales-summary",
    "sales/daily",
    "sales/compare",
    "flow/scenes",
  ])
    expect(savedRead("w", ["/workspace/w/" + name])).toBe(true)
  for (const key of [
    "/me",
    "/workspace/w/settings",
    "/workspace/b/attention",
    "/workspace/w/attention/advisor",
    "/workspace/w/storefront/pages/home/preview-links",
    "/workspace/w/integrations",
    "/workspace/w/scheduled-reports",
    "/workspace/w/new",
    "conversation-history",
    "product-bulk",
  ])
    expect(savedRead("w", [key])).toBe(false)
  // This endpoint returns full customer objects, notes and line items alongside totals.
  const orders = ["/workspace/w/orders", { status: "open", page_size: 10 }]
  expect(savedRead("w", orders)).toBe(false)
  expect(visibleRead("/scenes/orders", "w", orders, 1)).toBe(true)
  expect(savedRead("w", ["/workspace/w/orders", { search: "private" }])).toBe(
    false
  )
})
it("only reports refreshes belonging to the visible screen", () => {
  const priority = ["/workspace/w/attention/priorities"]
  expect(visibleRead("/history", "w", priority, 1)).toBe(false)
  expect(visibleRead("/scenes/stock", "w", priority, 1)).toBe(false)
  expect(visibleRead("/scenes/noticed", "w", priority, 2)).toBe(true)
  expect(visibleRead("/dashboard", "w", ["/workspace/w/attention"], 1)).toBe(
    true
  )
  expect(visibleRead("/dashboard", "w", ["/workspace/b/attention"], 1)).toBe(
    false
  )
  expect(visibleRead("/", "w", ["voice-readiness"], 1)).toBe(false)
})

it("accepts the closed storefront document and workflow summaries, excluding details and previews", () => {
  expect(savedRead("w", ["/workspace/w/storefront/pages/home"])).toBe(true)
  expect(
    savedRead("w", [
      "/workspace/w/workflows/runs",
      { status: "waiting_approval,waiting_handoff", page_size: "1" },
    ])
  ).toBe(true)
  expect(savedRead("w", ["/workspace/w/workflows/runs/r1"])).toBe(false)
  expect(savedRead("w", ["/workspace/w/storefront/pages/home/revisions"])).toBe(
    false
  )
  expect(savedRead("w", ["/workspace/w/approvals/requests"])).toBe(false)
})

it("ignores the assistant's scene subscription and rejects untrusted sales parameters", () => {
  expect(visibleRead("/dashboard", "w", ["/workspace/w/flow/scenes"], 1)).toBe(
    false
  )
  expect(
    savedRead("w", ["/workspace/w/sales/daily", { from: { token: "secret" } }])
  ).toBe(false)
})

it("accepts workspace-local midnight instants sent by sales-summary", () => {
  expect(
    savedRead("w", [
      "/workspace/w/sales-summary",
      { from: "2026-07-01T22:00:00.000Z", to: "2026-07-02T22:00:00.000Z" },
    ])
  ).toBe(true)
})
