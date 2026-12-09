import { readFileSync } from "node:fs"
import { describe, expect, it } from "vitest"

import {
  currentItem,
  flatten,
  navTree,
  recentToShow,
  searchPages,
  visibleTree,
} from "./nav-items"

const en = JSON.parse(
  readFileSync(new URL("../../messages/en.json", import.meta.url), "utf8")
)
const navx: Record<string, string> = {
  "navx.group": "Group",
  "navx.closeControl": "Close & control",
  "navx.partners": "Partners",
}
const t = (key: string) =>
  navx[key] ?? key.split(".").reduce((o, k) => o?.[k], en) ?? key

describe("navTree", () => {
  it("holds every page of the old flat menu exactly once", () => {
    // The pages of the old flat menu (shell.tsx before the redesign), less /voice: the assistant moved to Flow.
    const old = [
      "/",
      "/products",
      "/products/categories",
      "/stock",
      "/orders",
      "/invoices",
      "/payments",
      "/sales-returns",
      "/purchases",
      "/supplier-bills",
      "/supplier-payments",
      "/purchase-returns",
      "/approvals/purchases",
      "/integrations/incidents",
      "/integrations/matching",
      "/integrations/stock",
      "/integrations/replenishment",
      "/integrations/dispatch",
      "/customers/group",
      "/integrations/vendors",
      "/integrations/bank-changes",
      "/integrations/items",
      "/integrations/credit",
      "/integrations/access",
      "/integrations/fx-rates",
      "/integrations/ic-bills",
      "/integrations/ic-orders",
      "/integrations/returns",
      "/integrations/in-transit",
      "/integrations/intercompany",
      "/finance/group-close",
      "/finance/group-receivables",
      "/integrations/workflows",
      "/reports/cross",
      "/lots",
      "/supply/links",
      "/till/registers",
      "/accounting/journals",
      "/settings/scheduled-reports",
      "/settings/imports",
      "/settings/taxes",
      "/settings/storefront",
      "/settings/app-keys",
      "/settings/payments",
      "/settings/shipping",
      "/settings/webhooks",
      "/settings/integrations",
      "/settings/invites",
      "/settings/members",
    ]
    expect(old).toHaveLength(49)
    const hrefs = flatten(navTree).map((x) => x.href)
    expect(hrefs).toHaveLength(49)
    expect(new Set(hrefs).size).toBe(49)
    expect([...hrefs].sort()).toEqual([...old].sort())
  })

  it("uses only labels the English messages have (nav.*)", () => {
    for (const x of flatten(navTree))
      expect(t(x.label), x.label).not.toBe(x.label)
  })

  it("marks the deepest page current", () => {
    expect(currentItem(navTree, "/products/categories/9")?.label).toBe(
      "nav.categories"
    )
    expect(currentItem(navTree, "/products/abc")?.label).toBe("nav.products")
    expect(currentItem(navTree, "/approvals/bills")?.label).toBe(
      "nav.purchaseApprovals"
    )
    expect(currentItem(navTree, "/")?.label).toBe("nav.overview")
    expect(currentItem(navTree, "/nowhere")).toBeUndefined()
  })

  it("drops hidden pages, then empty columns and groups", () => {
    const seen = visibleTree(navTree, (h) => !h.startsWith("/integrations"))
    const g = seen.main.find((n) => n.kind === "group" && n.id === "group")
    expect(g && g.kind === "group" && g.columns.map((c) => c.heading)).toEqual([
      "navx.partners",
      "navx.closeControl",
    ])
    const none = visibleTree(navTree, (h) => h === "/")
    expect(none.main).toEqual([])
    expect(none.end).toEqual([])
    expect(none.start.map((x) => x.href)).toEqual(["/"])
  })
})

describe("recentToShow", () => {
  it("puts the current page first, then newest first, skipping pins", () => {
    const recents = ["/orders", "/stock", "/invoices"]
    expect(recentToShow(recents, [], "/lots")).toEqual([
      "/lots",
      "/orders",
      "/stock",
    ])
    // Already in the list: moves to the top, never twice.
    expect(recentToShow(recents, [], "/stock")).toEqual([
      "/stock",
      "/orders",
      "/invoices",
    ])
    // A pinned current page stays in Pinned only.
    expect(recentToShow(recents, ["/lots"], "/lots")).toEqual([
      "/orders",
      "/stock",
      "/invoices",
    ])
  })

  it("skips pinned, newest first, sharing four rows with pins", () => {
    const recents = ["/orders", "/stock", "/invoices", "/payments", "/lots"]
    expect(recentToShow(recents, [], undefined)).toEqual([
      "/orders",
      "/stock",
      "/invoices",
    ])
    expect(recentToShow(recents, ["/stock"], undefined)).toEqual([
      "/orders",
      "/invoices",
      "/payments",
    ])
    expect(recentToShow(recents, ["/a", "/b"], undefined)).toEqual([
      "/orders",
      "/stock",
    ])
    expect(recentToShow(recents, ["/a", "/b", "/c"], undefined)).toEqual([
      "/orders",
    ])
  })
})

describe("searchPages", () => {
  const all = flatten(navTree)
  it("finds by label, any case and accent", () => {
    expect(searchPages(all, "EXCHANGE", t).map((x) => x.href)).toEqual([
      "/integrations/fx-rates",
    ])
  })
  it("finds by section and column name, label hits first", () => {
    const hits = searchPages(all, "group", t).map((x) => t(x.label))
    expect(hits[0]).toMatch(/group/i)
    expect(hits).toContain("Exchange rates")
    expect(searchPages(all, "close control", t).length).toBe(7)
  })
  it("answers nothing for no match or blank", () => {
    expect(searchPages(all, "zzz", t)).toEqual([])
    expect(searchPages(all, "  ", t)).toEqual([])
  })
})
