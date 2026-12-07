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
    const shell = readFileSync(new URL("../shell.tsx", import.meta.url), "utf8")
    const old = [
      ...shell.matchAll(/^\s+href: "([^"]+)",?$|\{ href: "([^"]+)"/gm),
    ]
      .map((m) => m[1] ?? m[2])
      // The flat list only: stop at the first `items` consumer.
      .slice(0, 49)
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
  it("skips pinned and current, newest first, sharing four rows with pins", () => {
    const recents = ["/orders", "/stock", "/invoices", "/payments", "/lots"]
    expect(recentToShow(recents, [], undefined)).toEqual([
      "/orders",
      "/stock",
      "/invoices",
    ])
    expect(recentToShow(recents, ["/stock"], "/orders")).toEqual([
      "/invoices",
      "/payments",
      "/lots",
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
