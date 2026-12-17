import { existsSync, readdirSync, readFileSync } from "node:fs"
import { describe, expect, it } from "vitest"
import { businessPages, localPages } from "./business"
import { flowHref } from "./links"

describe("Business screens", () => {
  it("opens every listed workspace in Flow and retains protected Office settings", () => {
    expect(Object.keys(businessPages).length).toBeGreaterThan(0)
    for (const path of localPages) {
      expect(
        existsSync("app/(app)/(business)" + path + "/page.tsx"),
        path
      ).toBe(true)
      expect(flowHref(path, null)).toBe(path)
    }
    expect(flowHref("/settings/payments", "https://office.example")).toBe(
      "https://office.example/settings/payments"
    )
    expect(flowHref("/purchases/new?approved=1", null)).toBe("")
    expect(flowHref("/mcp?review=sample", "https://office.example")).toBe("")
  })
})

it("requires a decision for every new Office staff page", () => {
  const pages = (root: string) =>
    readdirSync(root, { recursive: true, encoding: "utf8" })
      .filter((file) => file.endsWith("page.tsx"))
      .map((file) =>
        file.replace(/^\(business\)\//, "").replace(/\/?page\.tsx$/, "")
      )
  const flow = new Set(pages("app/(app)"))
  expect(
    pages("../office/app/(app)")
      .filter((route) => !flow.has(route))
      .sort()
  ).toEqual([
    "design/overview",
    "mcp", // Consent and draft approval require a cookie-bound Office session.
    "payments",
    "settings/app-keys",
    "settings/integrations",
    "settings/integrations/[pair]/mappings",
    "settings/integrations/entities",
    "settings/invites",
    "settings/members",
    "settings/payments",
    "settings/shipping",
    "settings/storefront",
    "settings/webhooks",
    "till",
    "till/registers",
    "till/sales",
    "till/shifts",
    "till/users",
    "till/vaults",
    "voice",
    "voice/secure",
  ])
})

it("keeps credentials and physical verification in Office and native reviews in Flow", () => {
  const office = "https://office.example"
  const catalog = JSON.parse(
    readFileSync("../office/lib/voice/catalog.generated.json", "utf8")
  ) as {
    id: string
    disposition: string
    handoff?: { route: string; kind: string }
  }[]
  for (const { id, disposition, handoff } of catalog) {
    if (disposition !== "secure_ui") continue
    expect(handoff, id).toBeDefined()
    const { route, kind } = handoff!
    if (kind === "native_review") {
      expect(flowHref(route, null), id).toBe(route)
    } else {
      expect(flowHref(route, null), id).toBe("")
      expect(flowHref(route, office), id).toBe(office + route)
    }
  }
})
