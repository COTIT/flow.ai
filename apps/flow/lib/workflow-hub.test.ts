import { readdirSync } from "node:fs"

import { describe, expect, it } from "vitest"

import { FLOW_CAPABILITIES } from "@verzo/voice/lib/capabilities"
import { HUB_SECTIONS, hubSections, waitingByScreen } from "./workflow-hub"

const office = new URL("../../office/app/(app)/integrations/", import.meta.url)
const all = () => true

describe("group workflows hub", () => {
  it("opens every Office workflow screen, plus purchase approvals, once", () => {
    const hrefs = HUB_SECTIONS.flatMap((s) => s.caps).map((id) => {
      const cap = FLOW_CAPABILITIES.find((c) => c.id === id)
      expect(cap, id).toBeDefined()
      return "href" in cap!.entry ? cap!.entry.href : id
    })
    const dirs = readdirSync(office, { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => `/integrations/${d.name}`)
    expect(hrefs.sort()).toEqual([...dirs, "/approvals/purchases"].sort())
    expect(dirs).toHaveLength(17)
  })

  it("groups the screens: orders & stock, finance, suppliers & control", () => {
    expect(HUB_SECTIONS.map((s) => [s.id, s.caps.length])).toEqual([
      ["orders", 6],
      ["finance", 6],
      ["control", 6],
    ])
  })

  it("shows every tile to an owner", () => {
    expect(hubSections(all).flatMap((s) => s.caps)).toHaveLength(18)
  })

  it("hides tiles the role may not use, and sections left empty", () => {
    // Only purchase approvals needs no integration right.
    const clerk = hubSections(() => false)
    expect(clerk.map((s) => s.id)).toEqual(["control"])
    expect(clerk[0]!.caps).toEqual(["purchase_approvals"])
    // Access review needs integration.manage, bank changes integration.reconcile, on top of view.
    const viewer = hubSections((r) => r === "integration.view")
    expect(viewer.flatMap((s) => s.caps)).not.toContain("access_review")
    expect(viewer.flatMap((s) => s.caps)).not.toContain("bank_changes")
    expect(viewer.flatMap((s) => s.caps)).toHaveLength(16)
  })

  it("counts open review cases per screen; unknown workflows are ignored", () => {
    expect(
      waitingByScreen([
        { workflow_key: "wf02_match" },
        { workflow_key: "wf02_match" },
        { workflow_key: "wf18_bank_change" },
        { workflow_key: "wf99_unknown" },
      ])
    ).toEqual({ purchase_matching: 2, bank_changes: 1 })
  })
})
