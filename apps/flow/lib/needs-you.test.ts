import { describe, expect, it } from "vitest"

import { suggestedLinks } from "./needs-you"

describe("suggestedLinks", () => {
  it("counts only the links still waiting for a person", () => {
    expect(
      suggestedLinks([
        { links: [{ status: "suggested" }, { status: "confirmed" }] },
        { links: [{ status: "suggested" }, { status: "rejected" }] },
      ])
    ).toBe(2)
  })

  it("is zero for no parties", () => {
    expect(suggestedLinks([])).toBe(0)
  })
})
