import { describe, expect, it } from "vitest"
import { resultView, shapeOf, type ResultView } from "./views"

const A = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"
const B = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5c"
const base = { detail: null, status: null, money: null, level: null, at: null, attempts: null, href: null }
const at = "2026-11-30T08:00:00Z"
const reviewCase = (over: object = {}) => ({
  id: A, workflow_key: "wf02_match", pair_id: B, subject_ref: "odoo:x:purchase.order.line:70",
  reason: "over_billed", status: "open", read_run_id: B, as_of: at,
  evidence: { record_ids: [], summary: "Ordered 10, received 4, billed 6." },
  decisions: [], created_at: at, updated_at: at, title: "P00007 · Maize", ...over,
})

describe("integration check pictures (Flow voice, WF-02..05)", () => {
  it("lists open review cases per workflow with their title, the API's sentence and the Office screen", () => {
    const view = resultView("review_cases_list", {
      data: [
        reviewCase(),
        reviewCase({ id: B, workflow_key: "wf04_stock", reason: "stock_discrepancy", title: "Main WH · Maize 50kg",
          evidence: { summary: "On hand: Odoo 12, NetSuite 10." } }),
        reviewCase({ workflow_key: "wf09_unknown" }),
        reviewCase({ title: null }),
      ],
      meta: { total: 4 },
    })
    expect(view).toEqual({
      kind: "attention",
      sections: [
        { key: "review_cases_wf02_match", counts: {}, items: [
          { ...base, label: "P00007 · Maize", detail: "Ordered 10, received 4, billed 6.", status: "over_billed", at, href: "/integrations/matching" },
          // No title: the API's sentence stands in; never the raw subject reference.
          { ...base, label: "Ordered 10, received 4, billed 6.", status: "over_billed", at, href: "/integrations/matching" },
        ] },
        { key: "review_cases_wf04_stock", counts: {}, items: [
          { ...base, label: "Main WH · Maize 50kg", detail: "On hand: Odoo 12, NetSuite 10.", status: "stock_discrepancy", at, href: "/integrations/stock" },
        ] },
      ],
    })
    expect(shapeOf(view as ResultView)).toBe("counts")
    expect(JSON.stringify(view)).not.toContain("odoo:x:")
  })

  it("draws one review case the same way", () => {
    expect(resultView("review_cases_get", { data: reviewCase() })).toEqual({
      kind: "attention",
      sections: [{ key: "review_cases_wf02_match", counts: {}, items: [
        { ...base, label: "P00007 · Maize", detail: "Ordered 10, received 4, billed 6.", status: "over_billed", at, href: "/integrations/matching" },
      ] }],
    })
  })

  it("lists checked purchase orders by name and worst result", () => {
    expect(resultView("workflows_matches_list", {
      data: [
        { po_ref: "odoo:c:purchase.order:7", pair_id: B, po_name: "P00007", currency_ref: "EUR", worst_result: "mismatch", open_cases: 1, as_of: at, run_id: A },
        { po_ref: "odoo:c:purchase.order:8", pair_id: B, po_name: null, currency_ref: "EUR", worst_result: "matched", open_cases: 0, as_of: at, run_id: B },
      ],
      meta: { total: 2 },
    })).toEqual({
      kind: "attention",
      sections: [{ key: "matches", counts: {}, items: [
        { ...base, label: "P00007", status: "mismatch", at, href: "/integrations/matching" },
      ] }],
    })
  })

  it("lists sync problems with their name, plain sentence and category; no provider code", () => {
    const incident = {
      id: A, kind: "exchange_late", subject_ref: "odoo:x:purchase.order:17", status: "open", title: "P00017",
      category: "missing", created_at: at, detail: {},
      diagnosis: { sentence: "The record has not appeared in the other system in time.", records: [], last_attempt: null },
    }
    const row = { ...base, label: "P00017", detail: "The record has not appeared in the other system in time.", status: "missing", at, href: "/integrations/incidents" }
    expect(resultView("workflows_incidents_list", { data: [incident, { ...incident, title: null, category: null }], meta: { total: 2 } })).toEqual({
      kind: "attention",
      sections: [{ key: "incidents", counts: {}, items: [row, { ...row, label: row.detail, detail: null, status: null }] }],
    })
    expect(resultView("workflows_incidents_get", { data: { ...incident, expectation: null, timeline: [] } })).toEqual({
      kind: "attention",
      sections: [{ key: "incidents", counts: {}, items: [row] }],
    })
  })

  it("shows a stock check's counts from the API and only the lines that need a look", () => {
    const line = (over: object) => ({
      item_label: "Maize 50kg", scope_label: "Main WH", odoo_qty: "12", netsuite_qty: "10", diff: "2",
      odoo_fetched_at: at, netsuite_fetched_at: at, result: "discrepancy", reasons: [], case_id: A, ...over,
    })
    const check = { id: A, pair_id: B, definition: "on_hand", status: "succeeded", error_category: null, freshness_minutes: 60,
      counts: { discrepancy: 1, equal: 1, stale: 1 }, created_at: at }
    expect(resultView("workflows_stock_checks_get", {
      data: { ...check, lines: [line({}), line({ result: "equal", odoo_qty: "5", netsuite_qty: "5" }), line({ result: "stale", netsuite_qty: null })] },
    })).toEqual({
      kind: "attention",
      sections: [{ key: "stock_checks", counts: { discrepancy: 1, equal: 1, stale: 1 }, items: [
        { ...base, label: "Maize 50kg · Main WH", detail: "Odoo 12 · NetSuite 10", status: "discrepancy", at, href: "/integrations/stock" },
        { ...base, label: "Maize 50kg · Main WH", detail: "Odoo 12 · NetSuite —", status: "stale", at, href: "/integrations/stock" },
      ] }],
    })
    // The list read: the newest check's counts only.
    expect(resultView("workflows_stock_checks_list", { data: [check, { ...check, id: B, counts: { equal: 9 } }], meta: { total: 2 } })).toEqual({
      kind: "attention",
      sections: [{ key: "stock_checks", counts: { discrepancy: 1, equal: 1, stale: 1 }, items: [] }],
    })
    expect(resultView("workflows_stock_checks_list", { data: [], meta: { total: 0 } })).toEqual({ kind: "attention", sections: [] })
  })

  it("shows a cross report run's counts and its unmatched or ambiguous rows", () => {
    const row = (state: string, label: string) => ({
      left: { record_id: A, kind: "delivery", ext_id: "5", label, doc_date: "2026-11-20", event_at: null },
      right: [], match_state: state, amount: "10.00", currency_ref: "EUR",
    })
    expect(resultView("reports_cross_runs_get", {
      data: { id: A, pair_id: B, template_key: "fulfilled_without_invoice", status: "succeeded", date_from: "2026-11-01", date_to: "2026-11-30",
        tz: "Africa/Dar_es_Salaam", as_of: at, counts: { matched: 3, unmatched: 1, ambiguous: 1 }, totals: [],
        rows: [row("matched", "WH/OUT/1"), row("unmatched", "WH/OUT/2"), row("ambiguous", "WH/OUT/3")] },
    })).toEqual({
      kind: "attention",
      sections: [{ key: "cross_report", counts: { matched: 3, unmatched: 1, ambiguous: 1 }, items: [
        { ...base, label: "WH/OUT/2", status: "unmatched", at: "2026-11-20", href: `/reports/cross/runs/${A}` },
        { ...base, label: "WH/OUT/3", status: "ambiguous", at: "2026-11-20", href: `/reports/cross/runs/${A}` },
      ] }],
    })
  })

  it("lists one group customer's documents per entity with amount and date (WF-11)", () => {
    const view = resultView("workflows_customer_view_runs_get", {
      data: {
        group_run_id: B, status: "partial", party: { id: A, kind: "customer", label: "Duka Bora", links: [] },
        date_from: "2026-11-01", date_to: "2026-11-30",
        sources: [{ entity_id: B, entity_label: "Retail Ltd", status: "succeeded", reason: null, as_of: at }],
        totals: [],
        timeline: [
          { entity_id: B, kind: "invoice", record_id: A, ext_id: "5", label: "INV/2026/0005", doc_date: "2026-11-03", state: "posted", currency_ref: "KES", amount: "1160.50", link: null },
          { entity_id: B, kind: "delivery", record_id: B, ext_id: "3", label: "WH/OUT/3", doc_date: "2026-11-04", state: "done", currency_ref: null, amount: null, link: null },
        ],
      },
    })
    expect(view).toEqual({
      kind: "attention",
      sections: [{ key: "customer_view", counts: {}, items: [
        { ...base, label: "Retail Ltd · INV/2026/0005", detail: "1160.50 KES", at: "2026-11-03", href: `/customers/group/${A}` },
        { ...base, label: "Retail Ltd · WH/OUT/3", at: "2026-11-04", href: `/customers/group/${A}` },
      ] }],
    })
    expect(JSON.stringify(view)).not.toContain("posted")
  })

  it("draws nothing for replies it cannot read", () => {
    for (const op of ["review_cases_list", "workflows_matches_list", "workflows_incidents_list", "workflows_stock_checks_get", "reports_cross_runs_get", "workflows_customer_view_runs_get"])
      expect(resultView(op, { data: "nope" }), op).toBeUndefined()
  })
})
