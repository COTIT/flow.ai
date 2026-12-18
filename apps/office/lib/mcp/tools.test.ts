import Ajv from "ajv"
import { afterEach, expect, it, vi } from "vitest"
import * as server from "../voice/server"
import {
  callMcpTool,
  draftKinds,
  isCustomerDraft,
  isOrderDraft,
  listMcpTools,
  McpToolError,
} from "./tools"

const workspaceId = "01950000-0000-7000-8000-000000000001"
const id = "01950000-0000-7000-8000-00000000000a"
const context: server.VoiceContext = {
  userId: "staff",
  token: "test",
  workspaceId,
  apiUrl: "https://api.test/v1",
  permissions: ["workspace_owner"],
}
const line = { product_id: id, quantity: "1.25" }
const range = { from: "2026-11-01T00:00:00Z", to: "2026-12-01T00:00:00Z" }
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it("discloses only permitted tools and rechecks access on every call", async () => {
  const staff = { ...context, permissions: ["stock.list", "order.create"] }
  expect(listMcpTools(staff).map((t) => t.name)).toEqual([
    "sayla_help",
    "check_stock",
    "list_negative_stock",
    "stock_movements",
  ])
  expect(listMcpTools({ ...context, userId: undefined })).toEqual([])
  expect(listMcpTools({ ...context, permissions: ["farm:admin"] })).toEqual([])
  expect(listMcpTools(context)).toHaveLength(23)
  for (const tool of listMcpTools(context)) {
    const draft = tool.name.startsWith("prepare_")
    expect(tool.title).toMatch(/^[A-Z][a-z]+( [A-Za-z]+)*$/)
    expect(tool.name.length).toBeLessThanOrEqual(64)
    expect(tool.outputSchema).toMatchObject({ type: "object" })
    // A draft stores a proposal for Office review, so clients must treat it as a write.
    expect(tool.annotations).toEqual({
      readOnlyHint: !draft,
      destructiveHint: false,
      openWorldHint: false,
    })
  }
  const fetch = vi.fn()
  vi.stubGlobal("fetch", fetch)
  await expect(
    callMcpTool(staff, "prepare_order_draft", { lines: [line] })
  ).rejects.toThrow(McpToolError)
  await expect(
    callMcpTool(
      { ...context, permissions: ["product.view"] },
      "prepare_order_draft",
      { lines: [line] }
    )
  ).rejects.toThrow(McpToolError)
  await expect(
    callMcpTool(staff, "list_products", { query: "rice" })
  ).rejects.toThrow(McpToolError)
  expect(fetch).not.toHaveBeenCalled()
})

it.each([
  ["orders_create", { lines: [line] }],
  ["constructor", {}],
  ["list_products", { query: "rice", workspaceId: id }],
  ["list_products", { query: "  " }],
  ["list_products", { query: "a".repeat(101) }],
  ["list_products", { query: "x", page: 1001 }],
  ["check_stock", { product_id: "../orders" }],
  ["get_order_status", { order_id: id, path: "/me" }],
  ["sales_summary", { ...range, source: "all" }],
  ["sales_summary", { ...range, from: range.to }],
  ["sales_summary", { ...range, from: "2024-01-01T00:00:00Z" }],
  ["sales_summary", { ...range, from: "2026-02-30T00:00:00Z" }],
  ["prepare_order_draft", { lines: [{ ...line, unit_price: 1 }] }],
  ["prepare_order_draft", { lines: [line], approved: true }],
  [
    "prepare_order_draft",
    { lines: [line, { ...line, product_id: id.toUpperCase() }] },
  ],
  ["prepare_order_draft", { lines: Array(11).fill(line) }],
  ["prepare_order_draft", { lines: [line], customer_id: "x" }],
  ["list_products", { category_id: "../x" }],
  ["list_orders", { status: "deleted" }],
  ["list_orders", { page_size: 100 }],
  ["sales_daily", { from: "2026-11-01T00:00:00Z", to: "2026-11-02" }],
  ["top_products", { ...range, limit: 11 }],
  ["list_invoices", { statuses: ["paid", "refunded"] }],
  ["stock_movements", { product_id: id, type: "delete" }],
  ["search_customers", { query: " " }],
  ["list_purchase_orders", { state: "open" }],
  ["list_sales_returns", { return_id: "1" }],
  ["prepare_customer_draft", { type: "business" }],
  ["prepare_customer_draft", { type: "personal", company_name: "Acme" }],
  [
    "prepare_customer_draft",
    { type: "business", company_name: "A", vat_number: "x" },
  ],
  [
    "prepare_customer_draft",
    { type: "business", company_name: "A", email: "nope" },
  ],
  ["sayla_help", { area: "all" }],
  [
    "prepare_customer_draft",
    { type: "business", company_name: "A", first_name: "B" },
  ],
] as const)("rejects invalid %s before calling the API", async (name, args) => {
  const fetch = vi.fn()
  vi.stubGlobal("fetch", fetch)
  await expect(callMcpTool(context, name, args)).rejects.toThrow(McpToolError)
  expect(fetch).not.toHaveBeenCalled()
})

it("bounds draft quantities and rejects additional fields at the approval boundary", () => {
  for (const quantity of ["0.01", "1", "100000.00"])
    expect(isOrderDraft({ lines: [{ ...line, quantity }] })).toBe(true)
  for (const quantity of ["0", "0.00", "-1", "1.123", "100000.01", 1, "1e3"])
    expect(isOrderDraft({ lines: [{ ...line, quantity }] })).toBe(false)
  expect(isOrderDraft({ lines: [line], relation_id: id })).toBe(false)
  expect(isOrderDraft({ lines: [] })).toBe(false)
})

const product = {
  id,
  name: "Rice",
  status: "active",
  price: "12.50",
  currency: "EUR",
  reference: "R1",
  purchase_price: "secret",
  relationships: { supplier: "secret" },
}

it("encodes product searches and returns no cost, supplier or arbitrary metadata", async () => {
  const backend = vi.spyOn(server, "callBackend").mockResolvedValue({
    status: "completed",
    data: { data: [product], meta: { total: 11 } },
  })
  const result = await callMcpTool(context, "list_products", {
    query: "rice&limit=999",
    category_id: id,
    page: 2,
  })
  const action = backend.mock.calls[0]![0]
  expect(action).toMatchObject({ method: "GET", write: false })
  const url = new URL(action.path, context.apiUrl)
  expect(url.pathname).toBe("/workspace/" + workspaceId + "/products")
  expect(url.searchParams.get("q")).toBe("rice&limit=999")
  expect(url.searchParams.get("page_size")).toBe("10")
  expect(url.searchParams.get("category_id")).toBe(id)
  expect(result).toEqual({
    page: 2,
    total: 11,
    products: [
      {
        product_id: id,
        name: "Rice",
        reference: "R1",
        status: "active",
        price: "12.50",
        currency: "EUR",
        category_id: null,
      },
    ],
  })
})

it("reads only the requested product's stock, preserving signed decimal precision", async () => {
  const row = {
    id,
    stock_lvl: "0.01",
    reserved: "0.10",
    minimal_stock_level: 0,
    maximum_stock_level: 10,
    warehouse: { id, name: "Main", contact: "secret" },
    bin: null,
    shelf: null,
    lot: null,
  }
  const fetch = vi.fn(async () =>
    Response.json({
      data: [row, { ...row, stock_lvl: "99999999999999999.99" }],
    })
  )
  vi.stubGlobal("fetch", fetch)
  const result = await callMcpTool(context, "check_stock", { product_id: id })
  expect(fetch).toHaveBeenCalledWith(
    context.apiUrl +
      "/workspace/" +
      workspaceId +
      "/products/" +
      id +
      "/stock-with-bins",
    expect.objectContaining({
      method: "GET",
      cache: "no-store",
      redirect: "error",
    })
  )
  expect(result.stock).toMatchObject([
    { warehouse: "Main", available: "-0.09" },
    { available: "99999999999999999.89" },
  ])
  expect(JSON.stringify(result)).not.toContain("secret")
})

it("keeps per-currency totals separate, rejects unsafe amounts and suppresses API details", async () => {
  const totals = {
    currency: "EUR",
    decimals: 2,
    orders: 3,
    gross_total: 123,
    net_total: 100,
    vat_total: 23,
    refunded_total: 0,
  }
  const summary = {
    ...range,
    source: "till",
    currencies: [totals, { ...totals, currency: "USD" }],
  }
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(
      Response.json({ data: { ...summary, private: "secret" } })
    )
    .mockResolvedValueOnce(
      Response.json({
        data: {
          ...summary,
          currencies: [{ ...totals, gross_total: Number.MAX_SAFE_INTEGER + 1 }],
        },
      })
    )
    .mockRejectedValueOnce(new Error("secret"))
  vi.stubGlobal("fetch", fetch)
  const args = { ...range, source: "till" }
  await expect(callMcpTool(context, "sales_summary", args)).resolves.toEqual(
    summary
  )
  await expect(callMcpTool(context, "sales_summary", args)).rejects.toThrow(
    McpToolError
  )
  await expect(callMcpTool(context, "sales_summary", args)).rejects.toThrow(
    "Unable to retrieve this workspace data."
  )
})

it("does not expose customers, notes, payments or order lines", async () => {
  vi.spyOn(server, "callBackend").mockResolvedValue({
    status: "completed",
    data: {
      data: {
        id,
        number: "ORD-1",
        status: "open",
        customer: "secret",
        note: "secret",
        lines: ["secret"],
        payment_method: "secret",
      },
    },
  })
  const result = await callMcpTool(context, "get_order_status", {
    order_id: id,
  })
  expect(result).toMatchObject({
    order_id: id,
    number: "ORD-1",
    status: "open",
  })
  expect(JSON.stringify(result)).not.toContain("secret")
})

it("previews product data without sending orders_create or any write", async () => {
  const backend = vi
    .spyOn(server, "callBackend")
    .mockResolvedValue({ status: "completed", data: { data: product } })
  const draft = { lines: [line] }
  const result = await callMcpTool(context, "prepare_order_draft", draft)
  expect(result).toEqual({
    status: "requires_approval",
    kind: "order",
    draft,
    preview: [{ ...line, name: "Rice", price: "12.50", currency: "EUR" }],
  })
  expect(backend).toHaveBeenCalledTimes(1)
  expect(backend.mock.calls[0]![0]).toMatchObject({
    operationId: "products_get",
    method: "GET",
    write: false,
  })
  const other = { ...line, product_id: workspaceId }
  await expect(
    callMcpTool(context, "prepare_order_draft", { lines: [other] })
  ).rejects.toThrow("Product unavailable")
  backend
    .mockResolvedValueOnce({ status: "completed", data: { data: product } })
    .mockResolvedValueOnce({
      status: "completed",
      data: { data: { ...product, id: workspaceId, currency: "USD" } },
    })
  await expect(
    callMcpTool(context, "prepare_order_draft", { lines: [line, other] })
  ).rejects.toThrow("same currency")
})

it("returns results that match each declared output schema", async () => {
  const ajv = new Ajv({ strict: false })
  const order = { id, number: "ORD-1", status: "open", paid_at: null }
  const backend = vi.spyOn(server, "callBackend")
  const cases: [string, unknown, unknown][] = [
    [
      "list_products",
      { query: "rice" },
      { data: [product], meta: { total: 1 } },
    ],
    ["get_order_status", { order_id: id }, { data: order }],
    ["prepare_order_draft", { lines: [line] }, { data: product }],
  ]
  for (const [name, args, data] of cases) {
    backend.mockResolvedValue({ status: "completed", data })
    const schema = listMcpTools(context).find((t) => t.name === name)!
    const result = await callMcpTool(context, name, args)
    expect(ajv.validate(schema.outputSchema, result), name).toBe(true)
    expect(
      ajv.validate(schema.outputSchema, { ...result, leaked: "secret" }),
      name
    ).toBe(false)
  }
})

it("says what to try next when a record is missing or not permitted", async () => {
  const backend = vi.spyOn(server, "callBackend")
  backend.mockResolvedValue({ status: "failed", httpStatus: 404, message: "x" })
  await expect(
    callMcpTool(context, "check_stock", { product_id: id })
  ).rejects.toThrow("Not found in this workspace. Look up the ID first.")
  backend.mockResolvedValue({ status: "failed", httpStatus: 403, message: "x" })
  await expect(
    callMcpTool(context, "check_stock", { product_id: id })
  ).rejects.toThrow("Your Sayla permissions do not allow this.")
})

// Every row plants "secret" in fields a tool must not pass on.
const secret = "secret"
const sums = { orders: 1, gross_total: 121, net_total: 100, vat_total: 21 }
const money = {
  currency: "EUR",
  decimals: 2,
  subtotal: 100,
  vat: 21,
  total: 121,
  paid: 0,
  open: 121,
}
const page = { meta: { total: 1, per_page: 20 } }
const reads: [string, object, string[], unknown, string[]][] = [
  [
    "get_product",
    { product_id: id },
    ["products_get"],
    {
      data: {
        ...product,
        description: "Long grain",
        ean13: "871",
        price_incl: "13.63",
      },
    },
    ["Long grain", "13.63"],
  ],
  [
    "list_categories",
    { query: "food" },
    ["product_categories_list"],
    {
      data: [{ id, name: "Food", products_count: 4, meta: { x: secret } }],
      ...page,
    },
    ["Food"],
  ],
  [
    "list_orders",
    { status: "open", customer_id: id, created_from: "2026-11-01" },
    ["orders_list"],
    {
      data: [
        {
          id,
          number: "ORD-1",
          status: "open",
          relation_id: id,
          customer_name: "Acme",
          total: 121,
          currency: "EUR",
          note: secret,
          lines: [secret],
          customer: { email: secret },
          payment_method: secret,
        },
      ],
      ...page,
    },
    ["ORD-1", "Acme"],
  ],
  [
    "sales_daily",
    { from: "2026-11-01", to: "2026-11-08" },
    ["orders_sales_daily"],
    {
      data: {
        from: "2026-11-01",
        to: "2026-11-08",
        time_zone: "UTC",
        extra: secret,
        currencies: [
          {
            currency: "EUR",
            decimals: 2,
            days: [
              {
                date: "2026-11-01",
                gross: 121,
                net: 100,
                orders: 1,
                x: secret,
              },
            ],
          },
        ],
      },
    },
    ["2026-11-01"],
  ],
  [
    "sales_compare",
    {
      ...range,
      compare_from: "2026-10-01T00:00:00Z",
      compare_to: "2026-11-01T00:00:00Z",
    },
    ["orders_sales_compare"],
    {
      data: {
        period: range,
        compare_to_period: range,
        source: null,
        time_zone: "UTC",
        currencies: [
          {
            currency: "EUR",
            decimals: 2,
            current: { ...sums, refunded_total: 0 },
            base: { ...sums, refunded_total: 0, x: secret },
            gross_difference: 0,
            net_difference: 0,
            orders_difference: 0,
            gross_change_bp: null,
            net_change_bp: 0,
          },
        ],
      },
    },
    ["EUR"],
  ],
  [
    "top_products",
    { ...range, limit: 3 },
    ["products_top_sellers"],
    {
      data: {
        ...range,
        by: "product",
        currencies: [
          {
            currency: "EUR",
            decimals: 2,
            rows: [
              {
                ...sums,
                lines: 2,
                units: "3.00",
                title: "Rice",
                product: { id, name: "Rice", cost: secret },
                variant: null,
              },
            ],
          },
        ],
      },
    },
    ["Rice", "3.00"],
  ],
  [
    "top_customers",
    range,
    ["orders_top_customers"],
    {
      data: {
        ...range,
        currencies: [
          {
            currency: "EUR",
            decimals: 2,
            without_customer: sums,
            rows: [{ ...sums, relation: { id, name: "Acme", email: secret } }],
          },
        ],
      },
    },
    ["Acme"],
  ],
  [
    "list_negative_stock",
    {},
    ["stock_negative"],
    {
      data: [
        {
          id,
          stock_lvl: "-2.00",
          reserved: "0.00",
          available: "-2.00",
          meta: { x: secret },
          relationships: {
            product: { id, name: "Rice", purchase_price: secret },
            warehouse: { id, name: "Main", contact: secret },
          },
        },
      ],
      ...page,
    },
    ["Rice", "Main", "-2.00"],
  ],
  [
    "stock_movements",
    { product_id: id, type: "decrease" },
    ["stock_movements"],
    {
      data: [
        {
          id,
          movement_type: "decrease",
          quantity_change: "-1.00",
          quantity_before: "3.00",
          quantity_after: "2.00",
          reason: "sale",
          created_at: "2026-11-01T00:00:00Z",
          meta: { user: secret },
          relationships: { user: secret },
        },
      ],
      ...page,
    },
    ["decrease", "-1.00"],
  ],
  [
    "search_customers",
    { query: "acme" },
    ["relations_list"],
    {
      data: [
        {
          id,
          type: "business",
          company_name: "Acme",
          alias: null,
          relation_nr: "C1",
          email: secret,
          phone_number: secret,
          website: secret,
          addresses: [
            {
              main_address: true,
              city: "Arusha",
              country: "TZ",
              address: secret,
              zipcode: secret,
              formatted: secret,
              search_format: secret,
              phone_number: secret,
            },
          ],
        },
      ],
      ...page,
    },
    ["Acme", "Arusha", "TZ"],
  ],
  [
    "list_invoices",
    { statuses: ["pending", "partially_paid"], due_before: "2026-12-01" },
    ["invoices_list"],
    {
      data: [
        {
          id,
          invoice_nr: "INV-1",
          status: "pending",
          is_credit: false,
          customer_name: "Acme",
          due_date: "2026-11-20",
          money,
          note: secret,
          payment_hash: secret,
          relationships: { relation: { email: secret } },
        },
      ],
      meta: { total: 1, open_totals: [secret] },
    },
    ["INV-1", "Acme"],
  ],
  [
    "get_invoice",
    { invoice_id: id },
    ["invoices_get"],
    {
      data: {
        id,
        invoice_nr: "INV-1",
        status: "pending",
        is_credit: false,
        due_date: "2026-11-20",
        money,
        billing_address: { city: secret },
        addressed_contact: { email: secret },
        payment_hash: secret,
        items: [{ title: secret }],
        marge_calculation_summary: { margin: secret },
      },
    },
    ["INV-1"],
  ],
  [
    "list_purchase_orders",
    { state: "confirmed" },
    ["purchase_orders_list"],
    {
      data: [
        {
          id,
          number: 7,
          state: "confirmed",
          receipt_status: "open",
          supplier: { id, name: "Farm Co" },
          currency: { id, code: "EUR", decimals: 2 },
          totals: { ordered: "10.00", received: "0.00", open: "10.00" },
          note: secret,
          supplier_snapshot: { iban: secret },
          lines: [{ note: secret }],
        },
      ],
      ...page,
    },
    ["Farm Co", "10.00"],
  ],
  [
    "get_purchase_order",
    { purchase_order_id: id },
    ["purchase_orders_get", "purchase_receipts_list"],
    {
      data: {
        id,
        number: 7,
        state: "confirmed",
        supplier: { id, name: "Farm Co" },
        note: secret,
        lines: [
          {
            id,
            product: { id, name: "Rice", unit: "kg" },
            base_quantity: "10.00",
            received_quantity: "0.00",
            open_quantity: "10.00",
            unit_price: "1.50",
            extension: "15.00",
            ratio: secret,
          },
        ],
      },
    },
    ["Farm Co", "1.50"],
  ],
  [
    "list_order_shipments",
    { order_id: id },
    ["shipments_list"],
    {
      data: [
        {
          id,
          state: "posted",
          posted_at: "2026-11-02T00:00:00Z",
          note: secret,
          label: {
            carrier: "DHL",
            service: "Parcel",
            tracking_code: "T1",
            public_url: secret,
            rate_minor: 500,
          },
          tracking: {
            status: "in_transit",
            status_detail: null,
            events: [{ location: secret }],
          },
          lines: [{ x: secret }],
        },
      ],
      ...page,
    },
    ["DHL", "T1", "in_transit"],
  ],
  [
    "list_sales_returns",
    {},
    ["sales_returns_list"],
    {
      data: [
        {
          id,
          state: "posted",
          kind: "return",
          reason: "damaged",
          order_number: "ORD-1",
          relation_name: "Acme",
          net: "10.00",
          tax: "2.10",
          credit: "12.10",
          lines: [{ x: secret }],
          restocks: [{ x: secret }],
          cancel_reason: secret,
        },
      ],
      ...page,
    },
    ["ORD-1", "12.10"],
  ],
  [
    "list_sales_returns",
    { return_id: id },
    ["sales_returns_get"],
    {
      data: {
        id,
        state: "posted",
        kind: "return",
        reason: "damaged",
        order_number: "ORD-2",
        lines: [{ x: secret }],
      },
    },
    ["ORD-2"],
  ],
]

it.each(reads)(
  "%s reads only whitelisted fields through GET",
  async (name, args, operations, data, shown) => {
    const ajv = new Ajv({ strict: false })
    const backend = vi
      .spyOn(server, "callBackend")
      .mockImplementation(async (action) => ({
        status: "completed",
        data:
          action.operationId === "purchase_receipts_list"
            ? {
                data: [
                  {
                    id,
                    number: 1,
                    booking_status: "booked",
                    effective_receipt_date: "2026-11-03",
                    note: secret,
                  },
                ],
              }
            : data,
      }))
    const result = await callMcpTool(context, name, args)
    expect(backend.mock.calls.map(([action]) => action.operationId)).toEqual(
      operations
    )
    for (const [action] of backend.mock.calls) {
      expect(action).toMatchObject({ method: "GET", write: false })
      expect(action.path).toContain("/workspace/" + workspaceId + "/")
    }
    const text = JSON.stringify(result)
    expect(text).not.toContain(secret)
    for (const value of shown) expect(text).toContain(value)
    const tool = listMcpTools(context).find((t) => t.name === name)!
    expect(ajv.validate(tool.outputSchema, result), ajv.errorsText()).toBe(true)
    expect(tool.annotations.readOnlyHint).toBe(true)
  }
)

it.each([
  ["get_product", ["product.view"]],
  ["list_categories", ["productcategory.list"]],
  ["list_orders", ["order.list"]],
  ["top_customers", ["order.list", "relation.list"]],
  ["search_customers", ["relation.list"]],
  ["list_invoices", ["invoice.list"]],
  ["get_invoice", ["invoice.view"]],
  ["list_purchase_orders", ["purchaseorder.list"]],
  ["get_purchase_order", ["purchaseorder.get"]],
  ["list_order_shipments", ["shipment.list"]],
  ["list_sales_returns", ["salesreturn.list", "salesreturn.get"]],
  ["prepare_customer_draft", ["relation.create"]],
])(
  "%s is hidden until every needed permission is held",
  (name, permissions) => {
    const names = (held: string[]) =>
      listMcpTools({ ...context, permissions: held }).map((t) => t.name)
    expect(names(permissions)).toContain(name)
    for (const missing of permissions)
      expect(names(permissions.filter((p) => p !== missing))).not.toContain(
        name
      )
  }
)

it("bounds list filters to the documented API forms", async () => {
  const backend = vi.spyOn(server, "callBackend").mockResolvedValue({
    status: "completed",
    data: { data: [], meta: { total: 0 } },
  })
  await callMcpTool(context, "list_invoices", {
    statuses: ["pending", "paid"],
    customer_id: id,
  })
  await callMcpTool(context, "search_customers", { query: " acme " })
  const [invoices, customers] = backend.mock.calls.map(
    ([action]) => new URL(action.path, context.apiUrl).searchParams
  )
  expect(Object.fromEntries(invoices!)).toEqual({
    in_status: "pending,paid",
    relation_id: id,
    page_size: "20",
    limit: "10",
  })
  expect(Object.fromEntries(customers!)).toEqual({
    q: "acme",
    page: "1",
    limit: "10",
  })
})

it("lists only the caller's own actions in help, grouped with an example each", async () => {
  const fetch = vi.fn()
  vi.stubGlobal("fetch", fetch)
  const staff = { ...context, permissions: ["stock.list"] }
  const help = await callMcpTool(staff, "sayla_help", {})
  expect(help).toEqual({
    areas: [
      {
        area: "Stock and purchasing",
        actions: [
          expect.objectContaining({
            tool: "check_stock",
            title: "Check stock",
          }),
          expect.objectContaining({ tool: "list_negative_stock" }),
          expect.objectContaining({ tool: "stock_movements" }),
        ],
      },
    ],
  })
  const all = (await callMcpTool(context, "sayla_help", {})) as {
    areas: { area: string; actions: { tool: string; example: string }[] }[]
  }
  const actions = all.areas.flatMap((a) => a.actions)
  expect(actions.map((a) => a.tool).sort()).toEqual(
    listMcpTools(context)
      .map((t) => t.name)
      .filter((n) => n !== "sayla_help")
      .sort()
  )
  for (const { example } of actions) expect(example).toMatch(/^@Sayla \S/)
  expect(fetch).not.toHaveBeenCalled()
})

it("previews an order for a named customer only with customer access", async () => {
  const backend = vi
    .spyOn(server, "callBackend")
    .mockImplementation(async (action) => ({
      status: "completed",
      data: {
        data:
          action.operationId === "relations_get"
            ? { id, type: "business", company_name: "Acme", email: secret }
            : product,
      },
    }))
  const draft = { lines: [line], customer_id: id }
  const result = await callMcpTool(context, "prepare_order_draft", draft)
  expect(result).toMatchObject({
    kind: "order",
    draft,
    customer: { customer_id: id, name: "Acme" },
  })
  expect(JSON.stringify(result)).not.toContain(secret)
  expect(
    backend.mock.calls.every(([a]) => a.method === "GET" && !a.write)
  ).toBe(true)
  expect(isOrderDraft(draft)).toBe(true)
  expect(draftKinds.order!.body(draft)).toEqual({
    lines: [line],
    relation_id: id,
  })
  expect(draftKinds.order!.body({ lines: [line] })).toEqual({ lines: [line] })
  backend.mockClear()
  await expect(
    callMcpTool(
      { ...context, permissions: ["order.create", "product.view"] },
      "prepare_order_draft",
      draft
    )
  ).rejects.toThrow("Your Sayla permissions do not allow choosing a customer.")
  expect(backend).not.toHaveBeenCalled()
})

it("previews a new customer without sending any request", async () => {
  const fetch = vi.fn()
  vi.stubGlobal("fetch", fetch)
  const business = {
    type: "business",
    company_name: " Acme BV ",
    email: "info@acme.test",
  }
  const result = await callMcpTool(context, "prepare_customer_draft", business)
  expect(result).toEqual({
    status: "requires_approval",
    kind: "customer",
    draft: business,
    preview: {
      type: "business",
      company_name: "Acme BV",
      email: "info@acme.test",
    },
  })
  const person = { type: "personal", first_name: "Asha", last_name: "Mushi" }
  expect(isCustomerDraft(person)).toBe(true)
  expect(isCustomerDraft({ ...person, workspace_id: id })).toBe(false)
  expect(draftKinds.customer!.body(business)).toEqual({
    type: "business",
    company_name: "Acme BV",
    email: "info@acme.test",
  })
  expect(draftKinds.customer!.body(person)).toEqual({
    type: "personal",
    contact: { first_name: "Asha", last_name: "Mushi", default_contact: true },
  })
  expect(draftKinds.customer!.path).toBe("/relations")
  expect(fetch).not.toHaveBeenCalled()
  const tool = listMcpTools(context).find(
    (t) => t.name === "prepare_customer_draft"
  )!
  expect(tool.annotations.readOnlyHint).toBe(false)
})

it("keeps the operator guide and the API contract in step with the tool list", async () => {
  const { readFileSync } = await import("node:fs")
  const names = listMcpTools(context).map((t) => t.name)
  for (const file of ["deploy/MCP.md", "apps/api/docs/api/mcp.md"]) {
    const doc = readFileSync(
      new URL("../../../../" + file, import.meta.url),
      "utf8"
    )
    // Later tables repeat names; presence is what matters.
    const documented = new Set(
      [...doc.matchAll(/^\| `([a-z_]+)` \|/gm)].map((m) => m[1]!)
    )
    expect(
      [...documented].filter((n) => names.includes(n)).sort(),
      file
    ).toEqual([...names].sort())
  }
})

it("uses internal-marked routes only for the six reads the owner approved", async () => {
  const { getOperation } = await import("../voice/catalog")
  const approved = [
    "purchase_orders_get",
    "purchase_orders_list",
    "purchase_receipts_list",
    "sales_returns_get",
    "sales_returns_list",
    "shipments_list",
  ]
  const source = (await import("node:fs")).readFileSync(
    new URL("./tools.ts", import.meta.url),
    "utf8"
  )
  const used = new Set(
    source
      .match(/(?<=operations: \[)[^\]]*/g)!
      .flatMap((list) => list.match(/[a-z_]+/g) ?? [])
  )
  const marked = [...used].filter((id) =>
    getOperation(id)!.authorization.predicates.some((p) =>
      p.startsWith("Internal")
    )
  )
  expect(marked.sort()).toEqual(approved)
  // Approved reads still need their own permission.
  for (const id of approved) {
    expect(getOperation(id)).toMatchObject({ method: "GET", write: false })
    expect(getOperation(id)!.authorization.allOf).not.toEqual([])
  }
})

it("refuses an order for a customer the approver could not be shown", async () => {
  vi.spyOn(server, "callBackend").mockImplementation(async (action) => ({
    status: "completed",
    data: {
      data:
        action.operationId === "relations_get"
          ? { id, type: "personal", company_name: null, alias: " " }
          : product,
    },
  }))
  await expect(
    callMcpTool(context, "prepare_order_draft", {
      lines: [line],
      customer_id: id,
    })
  ).rejects.toThrow("Customer unavailable.")
})
