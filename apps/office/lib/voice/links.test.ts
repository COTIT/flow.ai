import { describe, expect, it } from "vitest"
import { recordLinks } from "./links"

const order = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"
const other = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5c"

describe("recordLinks", () => {
  it("links a created record by its number or name", () => {
    expect(
      recordLinks(
        { write: true, path: "/workspace/w1/orders" },
        { id: order, number: "ORD-0229" }
      )
    ).toEqual([{ label: "ORD-0229", href: `/orders/${order}` }])
    expect(
      recordLinks(
        { write: true, path: "/workspace/w1/products" },
        { data: { id: order, name: "Testing 123" } }
      )
    ).toEqual([{ label: "Testing 123", href: `/products/${order}` }])
  })
  it("links the record in the path when a write changes a part of it", () => {
    expect(
      recordLinks(
        { write: true, path: `/workspace/w1/invoices/${order}/send` },
        { id: other, status: "sent" }
      )
    ).toEqual([{ label: null, href: `/invoices/${order}` }])
  })
  it("a bought label links its order (where the label prints), named by carrier and tracking code", () => {
    const label = (over: Record<string, unknown> = {}) => ({
      data: { id: other, order_id: order, label: { carrier: "USPS", tracking_code: "9400111", ...over } },
    })
    const path = `/workspace/w1/orders/${order}/shipments/${other}/label`
    expect(recordLinks({ write: true, path }, label())).toEqual([
      { label: "USPS 9400111", href: `/orders/${order}` },
    ])
    expect(recordLinks({ write: true, path: `${path}/void` }, label({ tracking_code: null }))).toEqual([
      { label: "USPS", href: `/orders/${order}` },
    ])
  })
  it("gives no link for reads, pages without a detail view, or ids that are not uuids", () => {
    expect(
      recordLinks({ write: false, path: "/workspace/w1/orders" }, { id: order })
    ).toEqual([])
    expect(
      recordLinks(
        { write: true, path: "/workspace/w1/stock/adjustments" },
        { id: order }
      )
    ).toEqual([])
    expect(
      recordLinks({ write: true, path: "/workspace/w1/orders" }, { id: "../x" })
    ).toEqual([])
  })
  it("links a cross-ERP report run to its Office page, also for the read tools", () => {
    expect(
      recordLinks(
        { write: false, path: "/workspace/w1/reports/cross/runs" },
        { data: { report_run_id: order } }
      )
    ).toEqual([{ label: null, href: `/reports/cross/runs/${order}` }])
    expect(
      recordLinks(
        { write: false, path: `/workspace/w1/reports/cross/runs/${order}` },
        { data: { id: order, status: "succeeded" } }
      )
    ).toEqual([{ label: null, href: `/reports/cross/runs/${order}` }])
    expect(
      recordLinks(
        { write: false, path: "/workspace/w1/reports/cross/runs" },
        { data: { report_run_id: "nope" } }
      )
    ).toEqual([])
  })

  it("links an integration check, case or sync problem to its Office screen", () => {
    const at = (path: string, data: unknown = {}, write = false) =>
      recordLinks({ write, path: `/workspace/w1/${path}` }, data)
    const screen = (href: string) => [{ label: null, href }]
    expect(
      at(
        `review-cases/${order}/decide`,
        { data: { workflow_key: "wf02_match" } },
        true
      )
    ).toEqual(screen("/integrations/matching"))
    expect(
      at(`review-cases/${order}`, { data: { workflow_key: "wf04_stock" } })
    ).toEqual(screen("/integrations/stock"))
    expect(
      at(`review-cases/${order}`, { data: { workflow_key: "wf09" } })
    ).toEqual([])
    expect(at(`workflows/incidents/${order}/resolve`, {}, true)).toEqual(
      screen("/integrations/incidents")
    )
    expect(at(`workflows/incidents/${order}`)).toEqual(
      screen("/integrations/incidents")
    )
    expect(
      at("workflows/matches/odoo%3Ax%3Apurchase.order%3A7/rerun", {}, true)
    ).toEqual(screen("/integrations/matching"))
    expect(
      at("workflows/stock-checks", { data: { stock_check_id: order } }, true)
    ).toEqual(screen("/integrations/stock"))
    // Lists draw their own rows with links; no extra link under them.
    expect(at("workflows/incidents")).toEqual([])
    expect(at("review-cases")).toEqual([])
  })
})
