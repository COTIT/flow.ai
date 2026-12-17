import { afterEach, expect, it, vi } from "vitest"
import * as server from "../voice/server"
import { callMcpTool, isOrderDraft, listMcpTools, McpToolError } from "./tools"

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
  expect(listMcpTools(staff).map((t) => t.name)).toEqual(["check_stock"])
  expect(listMcpTools({ ...context, userId: undefined })).toEqual([])
  expect(listMcpTools({ ...context, permissions: ["farm:admin"] })).toEqual([])
  expect(listMcpTools(context)).toHaveLength(5)
  expect(listMcpTools(context).every((t) => t.annotations.readOnlyHint)).toBe(
    true
  )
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
    callMcpTool(staff, "search_products", { query: "rice" })
  ).rejects.toThrow(McpToolError)
  expect(fetch).not.toHaveBeenCalled()
})

it.each([
  ["orders_create", { lines: [line] }],
  ["constructor", {}],
  ["search_products", { query: "rice", workspaceId: id }],
  ["search_products", { query: "  " }],
  ["search_products", { query: "a".repeat(101) }],
  ["search_products", { query: "x", page: 1001 }],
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
  const result = await callMcpTool(context, "search_products", {
    query: "rice&limit=999",
    page: 2,
  })
  const action = backend.mock.calls[0]![0]
  expect(action).toMatchObject({ method: "GET", write: false })
  const url = new URL(action.path, context.apiUrl)
  expect(url.pathname).toBe("/workspace/" + workspaceId + "/products")
  expect(url.searchParams.get("q")).toBe("rice&limit=999")
  expect(url.searchParams.get("limit")).toBe("10")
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
