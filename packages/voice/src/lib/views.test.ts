import { describe, expect, it } from "vitest"
import { dailyAsSales, resultView } from "./views"

const a = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"
const b = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5c"
const order = (id: string, number: string) => ({
  id,
  number,
  status: "open",
  total: 125050,
  decimals: 2,
  currency: "USD",
  customer: { name: "Neema" },
})
const page = (data: unknown[], total = data.length) => ({
  data,
  meta: { total, current_page: 1, last_page: 1, per_page: 25, from: 1 },
})

describe("resultView", () => {
  it("shows nothing for operations outside the allow-list", () => {
    expect(resultView("orders_create", { data: order(a, "ORD-1") })).toBeUndefined()
    expect(resultView("relations_list", page([]))).toBeUndefined()
  })

  it("keeps sales per currency exactly as the API returned them", () => {
    const view = resultView("orders_sales_summary", {
      data: {
        from: "2026-11-07T00:00:00+03:00",
        to: "2026-11-08T00:00:00+03:00",
        source: "till",
        currencies: [
          {
            currency: "TZS", decimals: 0, gross_total: 1250000, net_total: 1059322,
            vat_total: 190678, refunded_total: 0, orders: 42,
          },
          // An older API without the VAT split still renders.
          { currency: "USD", decimals: 2, gross_total: 9900, refunded_total: 100, orders: 3 },
        ],
      },
    })
    expect(view).toEqual({
      kind: "sales",
      from: "2026-11-07T00:00:00+03:00",
      to: "2026-11-08T00:00:00+03:00",
      source: "till",
      rows: [
        { currency: "TZS", decimals: 0, gross: 1250000, net: 1059322, vat: 190678, refunded: 0, orders: 42 },
        { currency: "USD", decimals: 2, gross: 9900, net: null, vat: null, refunded: 100, orders: 3 },
      ],
    })
  })

  it("lists at most five records with links, the total and the list page", () => {
    const rows = Array.from({ length: 7 }, (_, i) =>
      order(`0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5${i}`, `ORD-${i}`)
    )
    const view = resultView("orders_list", page(rows, 23))
    expect(view).toMatchObject({ kind: "records", resource: "orders", total: 23, href: "/orders" })
    expect(view?.kind === "records" && view.rows).toHaveLength(5)
    expect(view?.kind === "records" && view.rows[0]).toEqual({
      id: "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a50",
      label: "ORD-0",
      detail: "Neema",
      status: "open",
      money: { minor: 125050, decimals: 2, currency: "USD" },
      stock: null,
      href: "/orders/0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a50",
    })
  })

  it("an empty list is still a view, so the screen can say so", () => {
    expect(resultView("invoices_list", page([], 0))).toEqual({
      kind: "records",
      resource: "invoices",
      total: 0,
      href: "/invoices",
      rows: [],
    })
  })

  it("never links a record whose id is not a uuid and caps long text", () => {
    const view = resultView("products_list", page([
      { id: "../settings", name: "Bad", status: "active", total_available_stock: 0 },
      { id: b, name: "x".repeat(300), product_nr: "P-1", status: "active", total_available_stock: 12.5 },
    ]))
    if (view?.kind !== "records") throw new Error("expected records")
    expect(view.rows).toHaveLength(1)
    expect(view.rows[0]!.label).toHaveLength(120)
    expect(view.rows[0]).toMatchObject({ detail: "P-1", stock: 12.5, money: null, href: `/products/${b}` })
  })

  it("reads invoice numbers, customers and open amounts", () => {
    const view = resultView("invoices_list", page([{
      id: a,
      invoice_nr: "INV-7",
      status: "sent",
      customer_name: "Acme",
      money: { currency: "EUR", decimals: 2, open: 5000, paid: 0, subtotal: 5000, total: 5000, vat: 0 },
    }]))
    expect(view?.kind === "records" && view.rows[0]).toMatchObject({
      label: "INV-7",
      detail: "Acme",
      status: "sent",
      money: { minor: 5000, decimals: 2, currency: "EUR" },
    })
  })

  it("lot origin comes from the published passport, else the draft", () => {
    const passport = (title: string) => ({
      title,
      origin: { country: "TZ", region: "Iringa", place: "Ilula" },
      materials: [{ name: "Honey", origin: "Ilula", share_bp: 10000 }],
    })
    expect(resultView("lots_passport_get", {
      data: { draft: passport("Draft"), published: passport("Live"), version: 2, published_at: null },
    })).toEqual({
      kind: "lot_origin",
      title: "Live",
      origin: { country: "TZ", region: "Iringa", place: "Ilula" },
      materials: [{ name: "Honey", origin: "Ilula", share: 10000 }],
    })
    expect(resultView("lots_passport_get", {
      data: { draft: { title: null, origin: null, materials: [] }, published: null, version: 0, published_at: null },
    })).toEqual({ kind: "lot_origin", title: null, origin: null, materials: [] })
  })

  it("a lot's trail keeps the newest six changes and who made them", () => {
    const events = Array.from({ length: 8 }, (_, i) => ({
      id: `e${i}`,
      kind: "status_changed",
      from_status: "quarantine",
      to_status: "released",
      created_at: `2026-11-0${i + 1}T08:00:00Z`,
      user: { id: a, name: i ? "Neema" : null },
      meta: null,
    }))
    const view = resultView("lots_events", page(events))
    if (view?.kind !== "trail") throw new Error("expected trail")
    expect(view.events).toHaveLength(6)
    expect(view.events[0]).toEqual({
      kind: "status_changed",
      from: "quarantine",
      to: "released",
      at: "2026-11-01T08:00:00Z",
      by: null,
    })
  })

  it("attention hides sections the caller may not see and keeps five items each", () => {
    const view = resultView("attention_summary", {
      data: {
        orders: {
          open: 9,
          items: Array.from({ length: 7 }, (_, i) => ({
            id: `0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5${i}`,
            number: `ORD-${i}`,
            status: "open",
            created_at: "2026-11-01T08:00:00Z",
            total: 1000,
            currency: { code: "USD", decimals: 2 },
          })),
        },
        invoices: null,
        stock: {
          negative: 1,
          out_of_stock: 2,
          items: [{ product: { id: a, name: "AFM Stickers" }, warehouse: { id: b, name: "Main" }, level: "0.00" }],
        },
        till_shifts: { open: 1, items: [{ id: b, register: { id: a, name: "Front" }, opened_at: "2026-11-08T06:00:00Z" }] },
        lots: { quarantined: 1, holds: 0 },
        webhooks: { failed: 1, items: [{ id: a, endpoint_id: b, event_type: "order.paid", attempts: 5, last_error: "timeout", updated_at: "2026-11-08T06:00:00Z" }] },
      },
    })
    if (view?.kind !== "attention") throw new Error("expected attention")
    expect(view.sections.map((s) => s.key)).toEqual(["orders", "stock", "till_shifts", "lots", "webhooks"])
    const orders = view.sections[0]!
    expect(orders.counts).toEqual({ open: 9 })
    expect(orders.items).toHaveLength(5)
    expect(orders.items[0]).toMatchObject({
      label: "ORD-0",
      money: { minor: 1000, decimals: 2, currency: "USD" },
      href: "/orders/0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a50",
    })
    expect(view.sections[1]!.counts).toEqual({ negative: 1, out_of_stock: 2 })
    expect(view.sections[1]!.items[0]).toMatchObject({ label: "AFM Stickers", detail: "Main", level: "0.00", href: `/products/${a}` })
    expect(view.sections[2]!.items[0]).toMatchObject({ label: "Front", at: "2026-11-08T06:00:00Z", href: null })
    expect(view.sections[3]).toEqual({ key: "lots", counts: { quarantined: 1, holds: 0 }, items: [] })
    expect(view.sections[4]!.items[0]).toMatchObject({ label: "order.paid", detail: "timeout", attempts: 5 })
  })

  it("Flow noticed priorities show as attention sections in the API's order, unknown kinds left out", () => {
    const view = resultView("attention_priorities", {
      data: {
        generated_at: "2026-11-11T08:00:00Z",
        restricted: ["invoices.overdue"],
        groups: [
          {
            kind: "stock.below_minimum", count: 3, open_count: 3, acknowledged_count: 1, snoozed_count: 0,
            snoozed: false, headline_ref: a, impact: { open_orders: 8 }, actions: ["review"],
            items: Array.from({ length: 7 }, (_, i) => ({
              ref_id: a, label: `Honey ${i}`, available: "2.00", minimum: "5.00", shortfall: "3.00",
              open_orders: 8, money: null, since: null, acknowledged: i === 0,
            })),
          },
          {
            kind: "orders.open", count: 1, open_count: 1, acknowledged_count: 0, snoozed_count: 0,
            snoozed: false, headline_ref: b, impact: { open_orders: null }, actions: [],
            items: [{ ref_id: b, label: "ORD-7", available: null, minimum: null, shortfall: null, open_orders: null,
              money: { currency: "USD", decimals: 2, amount: 1250 }, since: "2026-11-10T09:00:00Z", acknowledged: false }],
          },
          { kind: "unknown.kind", count: 1, items: [] },
        ],
      },
    })
    if (view?.kind !== "attention") throw new Error("expected attention")
    expect(view.sections.map((s) => s.key)).toEqual(["stock_below_minimum", "orders_open"])
    const stock = view.sections[0]!
    expect(stock.counts).toEqual({ open: 3, acknowledged: 1, snoozed: 0 })
    expect(stock.items).toHaveLength(5)
    expect(stock.items[0]).toMatchObject({ label: "Honey 0", level: "2.00", href: `/products/${a}`, money: null })
    expect(view.sections[1]!.items[0]).toMatchObject({
      label: "ORD-7",
      money: { minor: 1250, decimals: 2, currency: "USD" },
      at: "2026-11-10T09:00:00Z",
      href: `/orders/${b}`,
    })
  })

  it("daily sales keep each currency apart and become one sales bar per day, never summed", () => {
    const view = resultView("orders_sales_daily", {
      data: {
        time_zone: "Africa/Nairobi",
        from: "2026-11-09",
        to: "2026-11-11",
        currencies: [
          { currency: "KES", decimals: 2, days: [
            { date: "2026-11-09", gross: 1000, net: 860, orders: 2 },
            { date: "2026-11-10", gross: 0, net: 0, orders: 0 },
            { date: "bad", gross: 5, net: 5, orders: 1 },
          ] },
          { currency: "USD", decimals: 2, days: [{ date: "2026-11-09", gross: 500, net: 500, orders: 1 }] },
        ],
      },
    })
    if (view?.kind !== "sales_daily") throw new Error("expected sales_daily")
    expect(view.currencies.map((c) => c.currency)).toEqual(["KES", "USD"])
    expect(view.currencies[0]!.days).toHaveLength(2)
    const bars = dailyAsSales(view)
    expect(bars.map((v) => v.from)).toEqual(["2026-11-09", "2026-11-10"])
    expect(bars[0]!.rows).toEqual([
      { currency: "KES", decimals: 2, gross: 1000, net: 860, vat: null, refunded: null, orders: 2 },
      { currency: "USD", decimals: 2, gross: 500, net: 500, vat: null, refunded: null, orders: 1 },
    ])
    expect(bars[1]!.rows.map((r) => r.currency)).toEqual(["KES"])
    expect(resultView("orders_sales_daily", { data: { currencies: "x" } })).toBeUndefined()
    expect(resultView("attention_priorities", { data: { groups: "x" } })).toBeUndefined()
  })

  it("an unexpected shape shows nothing rather than guessing", () => {
    expect(resultView("orders_list", { data: "nope" })).toBeUndefined()
    expect(resultView("orders_sales_summary", { data: { currencies: "x" } })).toBeUndefined()
    expect(resultView("attention_summary", null)).toBeUndefined()
  })
})

describe("resultView shipping", () => {
  const rate = (rid: string, carrier: string, service: string, minor: number, days: number, eligible = true) => ({
    id: rid, carrier, service, rate_minor: minor, currency: "USD", delivery_days: days, eligible,
  })
  const quote = (over: Record<string, unknown> = {}) => ({
    data: {
      shipment_id: a,
      shipment_version: 1,
      rates: [rate(a, "USPS", "GroundAdvantage", 520, 5), rate(b, "UPS", "Ground", 780, 4)],
      recommended_rate_id: a,
      address: { ok: true, messages: [] },
      charged_net: 995,
      margin_minor: 475,
      expires_at: "2026-12-10T10:00:00Z",
      post_review: { shipment_id: a, version: 1, accounting_date: "2026-12-09", lines: [], recognition: null, review_fingerprint: "f" },
      ...over,
    },
  })
  const usd = (minor: number) => ({ minor, decimals: 2, currency: "USD" })

  it("shows the recommended rate first with price, delivery days and margin as the API gave them", () => {
    const view = resultView("shipping_quote", quote())
    expect(view).toMatchObject({ kind: "document", resource: "shipments", title: "USPS GroundAdvantage", lineMoney: "rates" })
    if (view?.kind !== "document") throw new Error("document")
    expect(view.facts).toEqual([
      { key: "carrier", text: "USPS" },
      { key: "service", text: "GroundAdvantage" },
      { key: "deliveryDays", text: "5" },
    ])
    expect(view.lines).toEqual([
      { label: "USPS GroundAdvantage", quantity: null, money: usd(520) },
      { label: "UPS Ground", quantity: null, money: usd(780) },
    ])
    expect(view.totals).toEqual([
      { key: "charged", money: usd(995) },
      { key: "postage", money: usd(520) },
      { key: "margin", money: usd(475) },
    ])
  })

  it("names an address problem and leaves out a margin the API could not give", () => {
    const view = resultView("shipping_quote", quote({ address: { ok: false, messages: ["Street not found", "Check the ZIP"] }, margin_minor: null, recommended_rate_id: null }))
    if (view?.kind !== "document") throw new Error("document")
    expect(view.title).toBeNull()
    expect(view.facts).toEqual([{ key: "address", text: "Street not found; Check the ZIP" }])
    expect(view.totals.map((t) => t.key)).toEqual([])
  })

  const shipment = (over: Record<string, unknown> = {}) => ({
    data: {
      id: b, order_id: a, state: "posted", version: 2, lines: [],
      label: {
        id: a, status: "purchased", carrier: "USPS", service: "GroundAdvantage", rate_minor: 520, currency: "USD",
        tracking_code: "9400100000000000000000", public_url: "https://track.example/9400", label_pdf_file_id: a, label_zpl_file_id: null,
        purchased_at: "2026-12-09T10:00:00Z",
      },
      tracking: {
        status: "in_transit", status_detail: null, updated_at: "2026-12-09T12:00:00Z", last_checked_at: "2026-12-09T12:05:00Z", stale: false,
        events: [
          { occurred_at: "2026-12-09T12:00:00Z", status: "in_transit", status_detail: null, message: "Departed facility", city: "Denver", country: "US" },
        ],
      },
      ...over,
    },
  })

  for (const op of ["shipments_buy_label", "shipments_get", "shipments_refresh_tracking", "shipments_void_label"])
    it(`${op}: the label, tracking code with its link and the latest scan`, () => {
      const view = resultView(op, shipment())
      expect(view).toMatchObject({ kind: "document", resource: "shipments", title: "USPS GroundAdvantage", status: "in_transit", href: `/orders/${a}`, lineMoney: "events" })
      if (view?.kind !== "document") throw new Error("document")
      expect(view.facts).toEqual([
        { key: "trackingCode", text: "9400100000000000000000", href: "https://track.example/9400" },
        { key: "updated", date: "2026-12-09T12:00:00Z" },
      ])
      expect(view.lines).toEqual([{ label: "Departed facility · Denver", quantity: null, money: null }])
      expect(view.totals).toEqual([{ key: "postage", money: usd(520) }])
    })

  it("marks a stale parcel and a voided label", () => {
    const stale = resultView("shipments_get", shipment({ tracking: { status: "pre_transit", status_detail: null, updated_at: null, last_checked_at: null, stale: true, events: [] } }))
    if (stale?.kind !== "document") throw new Error("document")
    expect(stale.facts).toContainEqual({ key: "stale", text: "24h" })
    const s = shipment()
    const voided = resultView("shipments_void_label", { data: { ...s.data, label: { ...s.data.label, status: "voided" }, tracking: null } })
    expect(voided).toMatchObject({ status: "voided" })
  })

  it("where is the order: shipments_list shows the newest labelled shipment", () => {
    const view = resultView("shipments_list", page([shipment({ label: null, tracking: null }).data, shipment().data]))
    expect(view).toMatchObject({ kind: "document", status: "in_transit" })
    expect(resultView("shipments_list", page([shipment({ label: null, tracking: null }).data]))).toBeUndefined()
  })

  it("parcel attention: stale and exception parcels link their order; a disabled webhook links nowhere", () => {
    const group = (kind: string, ref: string | null) => ({
      kind, open_count: 1, acknowledged_count: 0, snoozed_count: 0,
      items: [{ ref_id: ref, label: "ORD-9 · USPS EZ1", since: "2026-12-08T10:00:00Z" }],
    })
    const view = resultView("attention_priorities", {
      data: { groups: [group("shipping.stale", a), group("shipping.exception", b), group("shipping.webhook", null)] },
    })
    if (view?.kind !== "attention") throw new Error("attention")
    expect(view.sections.map((s) => [s.key, s.items[0]?.href])).toEqual([
      ["shipping_stale", `/orders/${a}`],
      ["shipping_exception", `/orders/${b}`],
      ["shipping_webhook", null],
    ])
  })

  it("shows nothing for a shipment before any label", () => {
    expect(resultView("shipments_get", shipment({ label: null, tracking: null }))).toBeUndefined()
  })
})
