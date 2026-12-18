import "server-only"
import Ajv from "ajv"
import addFormats from "ajv-formats"
import type {
  EnvelopeOrderResource,
  EnvelopeProductResource,
  EnvelopeSalesSummary,
  PaginatedProductResource,
  EnvelopeVecStockWithBins,
} from "@sayla/api-client/model"
import {
  getOperation,
  isToolAllowed,
  prepareAction,
  type ActionArguments,
} from "../voice/catalog"
import { callBackend, type VoiceContext } from "../voice/server"

export class McpToolError extends Error {}

export type OrderDraft = {
  lines: { product_id: string; quantity: string }[]
  customer_id?: string
}
export type CustomerDraft = {
  type: "business" | "personal"
  company_name?: string
  first_name?: string
  last_name?: string
  email?: string
  phone_number?: string
}

const ajv = addFormats(new Ajv({ ownProperties: true }))
const uuid = { type: "string", format: "uuid", maxLength: 36 }
const time = { type: "string", format: "date-time", maxLength: 40 }
function object(
  properties: Record<string, object>,
  required = Object.keys(properties)
) {
  return {
    type: "object" as const,
    properties,
    required,
    additionalProperties: false,
  }
}

const text = { type: ["string", "null"] }
const amount = { type: "integer" }
const count = { type: ["integer", "null"] }
const flag = { type: ["boolean", "null"] }
const words = { type: "string", maxLength: 100, pattern: "\\S" }
const page = { type: "integer", minimum: 1, maximum: 1000 }
const day = { type: "string", format: "date", maxLength: 10 }
const when = {
  type: "string",
  maxLength: 40,
  anyOf: [{ format: "date" }, { format: "date-time" }],
  description: "RFC 3339 time, or YYYY-MM-DD for local midnight.",
}
const source = { type: "string", enum: ["office", "storefront", "till"] }
const draft = object(
  {
    customer_id: uuid,
    lines: {
      type: "array",
      minItems: 1,
      maxItems: 10,
      items: object({
        product_id: uuid,
        quantity: {
          type: "string",
          description:
            "Decimal quantity from 0.01 to 100000, up to two decimal places.",
          pattern: "^(?:0|[1-9][0-9]{0,5})(?:\\.[0-9]{1,2})?$",
          maxLength: 9,
        },
      }),
    },
  },
  ["lines"]
)
const validDraft = ajv.compile<OrderDraft>(draft)
export function isOrderDraft(value: unknown): value is OrderDraft {
  return (
    validDraft(value) &&
    value.lines.every(
      ({ quantity }) => Number(quantity) > 0 && Number(quantity) <= 100000
    ) &&
    new Set(value.lines.map(({ product_id }) => product_id.toLowerCase()))
      .size === value.lines.length
  )
}

const name = { type: "string", maxLength: 55, pattern: "\\S" }
const customer = object(
  {
    type: { type: "string", enum: ["business", "personal"] },
    company_name: { type: "string", maxLength: 255, pattern: "\\S" },
    first_name: name,
    last_name: name,
    email: { type: "string", format: "email", maxLength: 255 },
    phone_number: name,
  },
  ["type"]
)
const validCustomer = ajv.compile<CustomerDraft>(customer)
/** A business needs a company name; a person needs a last name and no company. */
export function isCustomerDraft(value: unknown): value is CustomerDraft {
  return (
    validCustomer(value) &&
    // A contact is saved only with a last name, so a lone first name would be shown and dropped.
    (!value.first_name || !!value.last_name) &&
    (value.type === "business"
      ? !!value.company_name
      : !!value.last_name && !value.company_name)
  )
}
function customerFields(draft: CustomerDraft) {
  return Object.fromEntries(
    Object.entries(draft).map(([key, value]) => [key, value.trim()])
  ) as CustomerDraft
}

/** The one fixed API write each approved proposal kind may make. Nothing from the chat picks the path. */
export const draftKinds: Record<
  string,
  {
    tool: string
    path: string
    valid: (draft: unknown) => boolean
    body(draft: unknown): unknown
  }
> = {
  order: {
    tool: "prepare_order_draft",
    path: "/orders",
    valid: isOrderDraft,
    body: ({ lines, customer_id }: OrderDraft) =>
      customer_id ? { lines, relation_id: customer_id } : { lines },
  },
  customer: {
    tool: "prepare_customer_draft",
    path: "/relations",
    valid: isCustomerDraft,
    body(draft: CustomerDraft) {
      const { type, company_name, first_name, last_name, email, phone_number } =
        customerFields(draft)
      return {
        type,
        ...(company_name && { company_name }),
        ...(email && { email }),
        ...(phone_number && { phone_number }),
        ...(last_name && {
          contact: {
            ...(first_name && { first_name }),
            last_name,
            ...(email && { email }),
            default_contact: true,
          },
        }),
      }
    },
  },
}

type Json = Record<string, unknown>
const at = (row: unknown, path: string) =>
  path
    .split(".")
    .reduce<unknown>(
      (value, key) =>
        value && typeof value === "object" ? (value as Json)[key] : undefined,
      row
    )
const rows = (value: unknown) => (Array.isArray(value) ? value : [])
type Fields = Record<
  string,
  [from: string | ((row: unknown) => unknown), schema: object]
>
/** One whitelist drives both what a tool returns and its declared output schema. */
function shape(fields: Fields) {
  const entries = Object.entries(fields)
  return {
    schema: object(
      Object.fromEntries(entries.map(([key, [, schema]]) => [key, schema])),
      []
    ),
    pick(row: unknown): Json {
      return Object.fromEntries(
        entries.map(([key, [from]]) => {
          if (typeof from === "function") return [key, from(row) ?? null]
          const value = at(row, from)
          // A plain path never passes a nested record on.
          return [
            key,
            value == null || typeof value === "object" ? null : value,
          ]
        })
      )
    },
  }
}
const many = (item: ReturnType<typeof shape>, from: string): Fields[string] => [
  (row) => rows(at(row, from)).map(item.pick),
  { type: "array", items: item.schema },
]
const listOf = (key: string, item: ReturnType<typeof shape>) =>
  object({ page, total: count, [key]: { type: "array", items: item.schema } }, [
    key,
  ])

const productFields: Fields = {
  product_id: ["id", uuid],
  name: ["name", text],
  reference: ["reference", text],
  status: ["status", text],
  price: ["price", text],
  currency: ["currency", text],
  category_id: ["category_id", text],
}
const productRow = shape(productFields)
const productDetail = shape({
  ...productFields,
  product_nr: ["product_nr", text],
  description: ["description", text],
  brand: ["brand", text],
  barcode: ["ean13", text],
  price_incl: ["price_incl", text],
  order_unit: ["order_unit", text],
})
const categoryRow = shape({
  category_id: ["id", uuid],
  name: ["name", text],
  description: ["description", text],
  products_count: ["products_count", count],
})
const orderRow = shape({
  order_id: ["id", uuid],
  number: ["number", text],
  status: ["status", text],
  source: ["source", text],
  customer_id: ["relation_id", text],
  customer_name: ["customer_name", text],
  currency: ["currency", text],
  decimals: ["decimals", count],
  subtotal: ["subtotal", count],
  vat: ["vat", count],
  total: ["total", count],
  created_at: ["created_at", text],
  paid_at: ["paid_at", text],
  completed_at: ["completed_at", text],
  cancelled_at: ["cancelled_at", text],
})
const totals: Fields = {
  orders: ["orders", count],
  gross_total: ["gross_total", count],
  net_total: ["net_total", count],
  vat_total: ["vat_total", count],
}
const sums = shape({ ...totals, refunded_total: ["refunded_total", count] })
const money: Fields = {
  currency: ["currency", text],
  decimals: ["decimals", count],
}
const dailyShape = shape({
  from: ["from", text],
  to: ["to", text],
  time_zone: ["time_zone", text],
  currencies: many(
    shape({
      ...money,
      days: many(
        shape({
          date: ["date", text],
          orders: ["orders", count],
          gross: ["gross", count],
          net: ["net", count],
        }),
        "days"
      ),
    }),
    "currencies"
  ),
})
const period = shape({ from: ["from", text], to: ["to", text] })
const compareShape = shape({
  period: [(row) => period.pick(at(row, "period")), period.schema],
  compare_to_period: [
    (row) => period.pick(at(row, "compare_to_period")),
    period.schema,
  ],
  source: ["source", text],
  time_zone: ["time_zone", text],
  currencies: many(
    shape({
      ...money,
      current: [(row) => sums.pick(at(row, "current")), sums.schema],
      base: [(row) => sums.pick(at(row, "base")), sums.schema],
      gross_difference: ["gross_difference", count],
      net_difference: ["net_difference", count],
      orders_difference: ["orders_difference", count],
      gross_change_bp: ["gross_change_bp", count],
      net_change_bp: ["net_change_bp", count],
    }),
    "currencies"
  ),
})
const ranking = (row: ReturnType<typeof shape>, extra: Fields = {}) =>
  shape({
    from: ["from", text],
    to: ["to", text],
    source: ["source", text],
    currencies: many(
      shape({ ...money, rows: many(row, "rows"), ...extra }),
      "currencies"
    ),
  })
const topProductsShape = ranking(
  shape({
    product_id: ["product.id", text],
    name: ["product.name", text],
    title: ["title", text],
    units: ["units", text],
    lines: ["lines", count],
    ...totals,
  })
)
const orderTotals = shape(totals)
const topCustomersShape = ranking(
  shape({
    customer_id: ["relation.id", text],
    name: ["relation.name", text],
    ...totals,
  }),
  {
    without_customer: [
      (row) => orderTotals.pick(at(row, "without_customer")),
      orderTotals.schema,
    ],
  }
)
const stockRow = shape({
  stock_id: ["id", text],
  product_id: ["relationships.product.id", text],
  product: ["relationships.product.name", text],
  warehouse_id: ["relationships.warehouse.id", text],
  warehouse: ["relationships.warehouse.name", text],
  on_hand: ["stock_lvl", text],
  reserved: ["reserved", text],
  available: ["available", text],
})
const movementRow = shape({
  movement_id: ["id", text],
  type: ["movement_type", text],
  quantity_change: ["quantity_change", text],
  quantity_before: ["quantity_before", text],
  quantity_after: ["quantity_after", text],
  reason: ["reason", text],
  location: ["location", text],
  is_correction: ["is_correction", flag],
  created_at: ["created_at", text],
})
const purchaseFields: Fields = {
  purchase_order_id: ["id", uuid],
  number: ["number", count],
  state: ["state", text],
  receipt_status: ["receipt_status", text],
  supplier_id: ["supplier.id", text],
  supplier: ["supplier.name", text],
  currency: ["currency.code", text],
  ordered: ["totals.ordered", text],
  received: ["totals.received", text],
  open: ["totals.open", text],
  purchase_date: ["purchase_date", text],
  expected_date: ["expected_date", text],
}
const purchaseRow = shape(purchaseFields)
const receiptRow = shape({
  receipt_id: ["id", text],
  number: ["number", count],
  booking_status: ["booking_status", text],
  received_on: ["effective_receipt_date", text],
})
const purchaseDetail = shape({
  ...purchaseFields,
  lines: many(
    shape({
      product_id: ["product.id", text],
      product: ["product.name", text],
      unit: ["product.unit", text],
      ordered: ["base_quantity", text],
      received: ["received_quantity", text],
      open: ["open_quantity", text],
      unit_price: ["unit_price", text],
      extension: ["extension", text],
    }),
    "lines"
  ),
})
const mainAddress = (row: unknown) => {
  const all = rows(at(row, "addresses"))
  return all.find((address) => at(address, "main_address") === true) ?? all[0]
}
const place = (key: string) => (row: unknown) => {
  const value = at(mainAddress(row), key)
  return typeof value === "string" ? value : null
}
const customerName = (row: unknown) =>
  [at(row, "company_name"), at(row, "alias"), at(row, "relation_nr")].find(
    (value) => typeof value === "string" && value.trim()
  ) ?? null
// Contact details and street addresses stay in Office.
const customerRow = shape({
  customer_id: ["id", uuid],
  type: ["type", text],
  name: [customerName, text],
  reference: ["relation_nr", text],
  city: [place("city"), text],
  country: [place("country"), text],
})
const invoiceFields: Fields = {
  invoice_id: ["id", uuid],
  invoice_nr: ["invoice_nr", text],
  status: ["status", text],
  is_credit: ["is_credit", flag],
  due_date: ["due_date", text],
  send_date: ["send_date", text],
  currency: ["money.currency", text],
  decimals: ["money.decimals", count],
  subtotal: ["money.subtotal", count],
  vat: ["money.vat", count],
  total: ["money.total", count],
  paid: ["money.paid", count],
  open: ["money.open", count],
}
const invoiceRow = shape({
  ...invoiceFields,
  customer_name: ["customer_name", text],
})
const invoiceDetail = shape({
  ...invoiceFields,
  reference: ["reference", text],
})
const invoiceStatuses = [
  "draft",
  "planned",
  "pending",
  "awaiting_payment",
  "awaiting_pos_payment",
  "partially_paid",
  "paid",
  "credited",
  "cancelled",
]
const shipmentRow = shape({
  shipment_id: ["id", text],
  state: ["state", text],
  carrier: ["label.carrier", text],
  service: ["label.service", text],
  tracking_code: ["label.tracking_code", text],
  tracking_status: ["tracking.status", text],
  tracking_detail: ["tracking.status_detail", text],
  created_at: ["created_at", text],
  posted_at: ["posted_at", text],
  cancelled_at: ["cancelled_at", text],
})
const returnRow = shape({
  return_id: ["id", text],
  state: ["state", text],
  kind: ["kind", text],
  reason: ["reason", text],
  order_id: ["order_id", text],
  order_number: ["order_number", text],
  customer_id: ["relation_id", text],
  customer_name: ["relation_name", text],
  net: ["net", text],
  tax: ["tax", text],
  credit: ["credit", text],
  accounting_date: ["accounting_date", text],
  posted_at: ["posted_at", text],
  created_at: ["created_at", text],
})
// The catalog still marks these reads "Internal until ERP M7 assistant review". The workspace
// owner approved them for MCP on 2026-12-18; any other marked route keeps its tool hidden.
const approvedInternal = new Set([
  "purchase_orders_list",
  "purchase_orders_get",
  "purchase_receipts_list",
  "shipments_list",
  "sales_returns_list",
  "sales_returns_get",
])
const range = { from: when, to: when, source }
const areas = [
  "Products",
  "Orders and sales",
  "Stock and purchasing",
  "Customers and invoices",
  "Shipments and returns",
  "Drafts for approval",
] as const

type Tool = {
  name: string
  title: string
  description: string
  inputSchema: object
  outputSchema: object
  operations: string[]
  area?: (typeof areas)[number]
  /** What to type after @Sayla; shown by sayla_help. */
  example?: string
  /** Stores a proposal for Office review; clients must not treat it as a read. */
  draft?: true
  run: (context: VoiceContext, args: never) => Promise<Record<string, unknown>>
}

const tools: Tool[] = [
  {
    name: "sayla_help",
    title: "What can Sayla do",
    description:
      "List the Sayla actions this employee may use, grouped by area, each with an example request. Call this when asked what Sayla can do or which commands exist.",
    inputSchema: object({}),
    outputSchema: object({
      areas: {
        type: "array",
        items: object({
          area: { type: "string" },
          actions: {
            type: "array",
            items: object({
              tool: { type: "string" },
              title: { type: "string" },
              example: { type: "string" },
            }),
          },
        }),
      },
    }),
    operations: [],
    async run(context) {
      const allowed = permitted(context)
      return {
        areas: areas
          .map((area) => ({
            area,
            actions: allowed
              .filter((tool) => tool.area === area)
              .map(({ name, title, example }) => ({
                tool: name,
                title,
                example: "@Sayla " + example,
              })),
          }))
          .filter(({ actions }) => actions.length),
      }
    },
  },
  {
    name: "list_products",
    title: "List products",
    area: "Products",
    example: "list products in the Rice category",
    description:
      "List or search workspace products by name or code, optionally within one category UUID from list_categories. Ten per page. Prices are decimal amounts excluding VAT.",
    inputSchema: object({ query: words, category_id: uuid, page }, []),
    outputSchema: listOf("products", productRow),
    operations: ["products_list"],
    async run(
      context,
      {
        query,
        category_id,
        page = 1,
      }: { query?: string; category_id?: string; page?: number }
    ) {
      const { data, total } = await get(context, "products_list", {
        query: {
          ...(query && { q: query.trim() }),
          ...(category_id && { category_id }),
          page,
          page_size: 10,
        },
      })
      return { page, total, products: rows(data).map(productRow.pick) }
    },
  },
  {
    name: "get_product",
    title: "Get product",
    area: "Products",
    example: "get product olive jacket",
    description:
      "Details of one product by its UUID from list_products: codes, description, brand, category and prices excluding and including VAT.",
    inputSchema: object({ product_id: uuid }),
    outputSchema: productDetail.schema,
    operations: ["products_get"],
    async run(context, { product_id }: { product_id: string }) {
      const { data } = await get(context, "products_get", {
        path: { product: product_id },
      })
      return productDetail.pick(data)
    },
  },
  {
    name: "list_categories",
    title: "List categories",
    area: "Products",
    example: "list categories",
    description:
      "List or search product categories with their product counts. Use a category UUID with list_products.",
    inputSchema: object({ query: words, parent_id: uuid, page }, []),
    outputSchema: listOf("categories", categoryRow),
    operations: ["product_categories_list"],
    async run(
      context,
      {
        query,
        parent_id,
        page = 1,
      }: { query?: string; parent_id?: string; page?: number }
    ) {
      const { data, total } = await get(context, "product_categories_list", {
        query: {
          ...(query && { q: query.trim() }),
          ...(parent_id && { parent_id }),
          page,
        },
      })
      return { page, total, categories: rows(data).map(categoryRow.pick) }
    },
  },
  {
    name: "check_stock",
    title: "Check stock",
    area: "Stock and purchasing",
    example: "check stock for olive jacket",
    description:
      "Check on-hand, reserved and available quantities per warehouse stock row for a product UUID from list_products.",
    inputSchema: object({ product_id: uuid }),
    outputSchema: object(
      {
        product_id: uuid,
        stock: {
          type: "array",
          items: object(
            {
              stock_id: text,
              warehouse_id: text,
              warehouse: text,
              on_hand: text,
              reserved: text,
              available: text,
            },
            ["available"]
          ),
        },
      },
      ["stock"]
    ),
    operations: ["stock_with_bins"],
    async run(context, { product_id }: { product_id: string }) {
      const { data } = await read(context, "stock_with_bins", {
        path: { product: product_id },
      })
      return {
        product_id,
        stock: data.map(({ id, warehouse, stock_lvl, reserved }) => ({
          stock_id: id,
          warehouse_id: typeof warehouse?.id === "string" ? warehouse.id : null,
          warehouse:
            typeof warehouse?.name === "string" ? warehouse.name : null,
          on_hand: stock_lvl,
          reserved,
          available: availableStock(stock_lvl, reserved),
        })),
      }
    },
  },
  {
    name: "sales_summary",
    title: "Sales summary",
    area: "Orders and sales",
    example: "sales summary for last month",
    description:
      "Sales per currency in minor units, before refunds. Use RFC 3339 timestamps, from inclusive to exclusive, up to 366 days.",
    inputSchema: object(
      {
        from: time,
        to: time,
        source,
      },
      ["from", "to"]
    ),
    outputSchema: object(
      {
        from: text,
        to: text,
        source: text,
        currencies: {
          type: "array",
          items: object({
            currency: text,
            decimals: amount,
            orders: amount,
            gross_total: amount,
            net_total: amount,
            vat_total: amount,
            refunded_total: amount,
          }),
        },
      },
      ["currencies"]
    ),
    operations: ["orders_sales_summary"],
    async run(context, query: { from: string; to: string; source?: string }) {
      const span = Date.parse(query.to) - Date.parse(query.from)
      if (!(span > 0 && span <= 366 * 86400000))
        throw new McpToolError("Invalid sales date range.")
      const { data } = await read(context, "orders_sales_summary", { query })
      return {
        from: data.from,
        to: data.to,
        source: data.source,
        currencies: data.currencies.map(
          ({
            currency,
            decimals,
            orders,
            gross_total,
            net_total,
            vat_total,
            refunded_total,
          }) => ({
            currency,
            decimals,
            orders,
            gross_total,
            net_total,
            vat_total,
            refunded_total,
          })
        ),
      }
    },
  },
  {
    name: "get_order_status",
    title: "Get order status",
    area: "Orders and sales",
    example: "get order status for ORD-1042",
    description:
      "Look up one workspace order by its UUID from list_orders. Returns status and milestone timestamps.",
    inputSchema: object({ order_id: uuid }),
    outputSchema: object(
      {
        order_id: uuid,
        number: text,
        status: text,
        paid_at: text,
        confirmed_at: text,
        picked_at: text,
        completed_at: text,
        cancelled_at: text,
        updated_at: text,
      },
      ["order_id"]
    ),
    operations: ["orders_get"],
    async run(context, { order_id }: { order_id: string }) {
      const { data } = await read(context, "orders_get", {
        path: { order: order_id },
      })
      if (data.id !== order_id.toLowerCase())
        throw new McpToolError("Order unavailable.")
      const {
        id,
        number,
        status,
        paid_at,
        confirmed_at,
        picked_at,
        completed_at,
        cancelled_at,
        updated_at,
      } = data
      return {
        order_id: id,
        number,
        status,
        paid_at,
        confirmed_at,
        picked_at,
        completed_at,
        cancelled_at,
        updated_at,
      }
    },
  },
  {
    name: "list_orders",
    title: "List orders",
    area: "Orders and sales",
    example: "list open orders from this week",
    description:
      "List workspace orders, newest first, 20 per page. Filter by status, customer UUID from search_customers, or creation time. Totals are integer minor units of the order currency.",
    inputSchema: object(
      {
        status: {
          type: "string",
          enum: [
            "draft",
            "awaiting_payment",
            "open",
            "completed",
            "cancelled",
            "partially_returned",
            "returned",
          ],
        },
        customer_id: uuid,
        created_from: when,
        created_to: when,
        page,
      },
      []
    ),
    outputSchema: listOf("orders", orderRow),
    operations: ["orders_list"],
    async run(
      context,
      {
        customer_id,
        page = 1,
        ...filters
      }: { customer_id?: string; page?: number } & Record<string, string>
    ) {
      const { data, total } = await get(context, "orders_list", {
        query: {
          ...filters,
          ...(customer_id && { relation_id: customer_id }),
          page,
        },
      })
      return { page, total, orders: rows(data).map(orderRow.pick) }
    },
  },
  {
    name: "sales_daily",
    title: "Sales per day",
    area: "Orders and sales",
    example: "sales per day for the last two weeks",
    description:
      "Orders, gross and net sales per local day and currency in minor units. Dates are YYYY-MM-DD in the workspace time zone, from inclusive to exclusive, at most 92 days.",
    inputSchema: object({ from: day, to: day, source }, ["from", "to"]),
    outputSchema: dailyShape.schema,
    operations: ["orders_sales_daily"],
    async run(context, query: Record<string, string>) {
      const { data } = await get(context, "orders_sales_daily", { query })
      return dailyShape.pick(data)
    },
  },
  {
    name: "sales_compare",
    title: "Compare sales periods",
    area: "Orders and sales",
    example: "compare sales this month with last month",
    description:
      "Compare sales totals of one period against a base period, per currency in minor units. Change is in basis points (100 = 1%).",
    inputSchema: object({ ...range, compare_from: when, compare_to: when }, [
      "from",
      "to",
      "compare_from",
      "compare_to",
    ]),
    outputSchema: compareShape.schema,
    operations: ["orders_sales_compare"],
    async run(context, query: Record<string, string>) {
      const { data } = await get(context, "orders_sales_compare", { query })
      return compareShape.pick(data)
    },
  },
  {
    name: "top_products",
    title: "Top selling products",
    area: "Orders and sales",
    example: "top selling products this month",
    description:
      "Best-selling products per currency for a period, with units, orders and totals in minor units. Up to 10 rows per currency.",
    inputSchema: object(
      { ...range, limit: { type: "integer", minimum: 1, maximum: 10 } },
      ["from", "to"]
    ),
    outputSchema: topProductsShape.schema,
    operations: ["products_top_sellers"],
    async run(context, query: Record<string, string | number>) {
      const { data } = await get(context, "products_top_sellers", { query })
      return topProductsShape.pick(data)
    },
  },
  {
    name: "list_negative_stock",
    title: "List negative stock",
    area: "Stock and purchasing",
    example: "list negative stock",
    description:
      "Stock rows whose on-hand quantity is below zero, with product and warehouse. Optional search on product code or warehouse name.",
    inputSchema: object({ query: words, page }, []),
    outputSchema: listOf("stock", stockRow),
    operations: ["stock_negative"],
    async run(context, { query, page = 1 }: { query?: string; page?: number }) {
      const { data, total } = await get(context, "stock_negative", {
        query: { ...(query && { q: query.trim() }), page },
      })
      return { page, total, stock: rows(data).map(stockRow.pick) }
    },
  },
  {
    name: "stock_movements",
    title: "Stock movements",
    area: "Stock and purchasing",
    example: "stock movements for olive jacket",
    description:
      "Recent stock changes of one product UUID from list_products, newest first, 20 per page: type, quantity before and after, and reason.",
    inputSchema: object(
      {
        product_id: uuid,
        type: {
          type: "string",
          enum: ["increase", "decrease", "set_level", "set_requirements"],
        },
        page,
      },
      ["product_id"]
    ),
    outputSchema: listOf("movements", movementRow),
    operations: ["stock_movements"],
    async run(
      context,
      {
        product_id,
        type,
        page = 1,
      }: { product_id: string; type?: string; page?: number }
    ) {
      const { data, total } = await get(context, "stock_movements", {
        path: { product: product_id },
        query: { ...(type && { type }), page, per_page: 20 },
      })
      return { page, total, movements: rows(data).map(movementRow.pick) }
    },
  },
  {
    name: "list_purchase_orders",
    title: "List purchase orders",
    area: "Stock and purchasing",
    example: "list confirmed purchase orders",
    description:
      "List purchase orders with supplier, state, receipt status and ordered, received and open amounts as decimals.",
    inputSchema: object(
      {
        state: { type: "string", enum: ["draft", "confirmed", "cancelled"] },
        supplier_id: uuid,
        page,
      },
      []
    ),
    outputSchema: listOf("purchase_orders", purchaseRow),
    operations: ["purchase_orders_list"],
    async run(
      context,
      { page = 1, ...filters }: { page?: number } & Record<string, string>
    ) {
      const { data, total } = await get(context, "purchase_orders_list", {
        query: { ...filters, page: String(page) },
      })
      return {
        page,
        total,
        purchase_orders: rows(data).map(purchaseRow.pick),
      }
    },
  },
  {
    name: "get_purchase_order",
    title: "Get purchase order",
    area: "Stock and purchasing",
    example: "get purchase order 7",
    description:
      "One purchase order by its UUID from list_purchase_orders: lines with ordered, received and open quantities, and its goods receipts.",
    inputSchema: object({ purchase_order_id: uuid }),
    outputSchema: object(
      {
        ...purchaseDetail.schema.properties,
        receipts: { type: "array", items: receiptRow.schema },
      },
      []
    ),
    operations: ["purchase_orders_get", "purchase_receipts_list"],
    async run(context, { purchase_order_id }: { purchase_order_id: string }) {
      const path = { order: purchase_order_id }
      const order = await get(context, "purchase_orders_get", { path })
      const receipts = await get(context, "purchase_receipts_list", { path })
      return {
        ...purchaseDetail.pick(order.data),
        receipts: rows(receipts.data).map(receiptRow.pick),
      }
    },
  },
  {
    name: "search_customers",
    title: "Search customers",
    area: "Customers and invoices",
    example: "search customers named Acme",
    description:
      "Search customers by name or number. Returns name, type, reference, city and country only. Ten per page.",
    inputSchema: object({ query: words, page }, ["query"]),
    outputSchema: listOf("customers", customerRow),
    operations: ["relations_list"],
    async run(context, { query, page = 1 }: { query: string; page?: number }) {
      const { data, total } = await get(context, "relations_list", {
        query: { q: query.trim(), page },
      })
      return { page, total, customers: rows(data).map(customerRow.pick) }
    },
  },
  {
    name: "top_customers",
    title: "Top customers",
    area: "Customers and invoices",
    example: "top customers this quarter",
    description:
      "Customers with the highest sales per currency for a period, in minor units, plus sales without a customer. Up to 10 rows per currency.",
    inputSchema: object(
      { ...range, limit: { type: "integer", minimum: 1, maximum: 10 } },
      ["from", "to"]
    ),
    outputSchema: topCustomersShape.schema,
    // Naming customers also needs the customer list permission.
    operations: ["orders_top_customers", "relations_list"],
    async run(context, query: Record<string, string | number>) {
      const { data } = await get(context, "orders_top_customers", { query })
      return topCustomersShape.pick(data)
    },
  },
  {
    name: "list_invoices",
    title: "List invoices",
    area: "Customers and invoices",
    example: "list unpaid invoices due before today",
    description:
      "Up to 10 invoices with amounts in minor units. Filter by statuses, customer UUID, search text, or due_before. Unpaid is pending, awaiting_payment, awaiting_pos_payment and partially_paid; overdue adds due_before with today's date.",
    inputSchema: object(
      {
        statuses: {
          type: "array",
          minItems: 1,
          maxItems: 9,
          uniqueItems: true,
          items: { type: "string", enum: invoiceStatuses },
        },
        customer_id: uuid,
        query: words,
        due_before: when,
      },
      []
    ),
    outputSchema: object({
      invoices: { type: "array", items: invoiceRow.schema },
    }),
    operations: ["invoices_list"],
    async run(
      context,
      {
        statuses,
        customer_id,
        query,
        due_before,
      }: {
        statuses?: string[]
        customer_id?: string
        query?: string
        due_before?: string
      }
    ) {
      const { data } = await get(context, "invoices_list", {
        query: {
          ...(statuses && { in_status: statuses.join(",") }),
          ...(customer_id && { relation_id: customer_id }),
          ...(query && { q: query.trim() }),
          ...(due_before && { due_before }),
        },
      })
      return { invoices: rows(data).map(invoiceRow.pick) }
    },
  },
  {
    name: "get_invoice",
    title: "Get invoice",
    area: "Customers and invoices",
    example: "get invoice INV-2031",
    description:
      "Status, dates and amounts in minor units of one invoice by its UUID from list_invoices.",
    inputSchema: object({ invoice_id: uuid }),
    outputSchema: invoiceDetail.schema,
    operations: ["invoices_get"],
    async run(context, { invoice_id }: { invoice_id: string }) {
      const { data } = await get(context, "invoices_get", {
        path: { invoice: invoice_id },
      })
      return invoiceDetail.pick(data)
    },
  },
  {
    name: "list_order_shipments",
    title: "List order shipments",
    area: "Shipments and returns",
    example: "list shipments for order ORD-1042",
    description:
      "Shipments of one order UUID from list_orders: state, carrier, tracking code and tracking status. No addresses.",
    inputSchema: object({ order_id: uuid, page }, ["order_id"]),
    outputSchema: listOf("shipments", shipmentRow),
    operations: ["shipments_list"],
    async run(
      context,
      { order_id, page = 1 }: { order_id: string; page?: number }
    ) {
      const { data, total } = await get(context, "shipments_list", {
        path: { order: order_id },
        query: { page: String(page) },
      })
      return { page, total, shipments: rows(data).map(shipmentRow.pick) }
    },
  },
  {
    name: "list_sales_returns",
    title: "List sales returns",
    area: "Shipments and returns",
    example: "list sales returns",
    description:
      "Customer returns with state, reason, order number and net, tax and credit amounts as decimals. Pass return_id for one return.",
    inputSchema: object({ return_id: uuid, page }, []),
    outputSchema: listOf("returns", returnRow),
    operations: ["sales_returns_list", "sales_returns_get"],
    async run(
      context,
      { return_id, page = 1 }: { return_id?: string; page?: number }
    ) {
      if (return_id) {
        const { data } = await get(context, "sales_returns_get", {
          path: { return: return_id },
        })
        return { page: 1, total: 1, returns: [returnRow.pick(data)] }
      }
      const { data, total } = await get(context, "sales_returns_list", {
        query: { page: String(page) },
      })
      return { page, total, returns: rows(data).map(returnRow.pick) }
    },
  },
  {
    name: "prepare_order_draft",
    title: "Prepare order draft",
    area: "Drafts for approval",
    example: "prepare an order draft with 2 olive jackets for Acme",
    description:
      "Preview up to 10 distinct products, optionally for a customer UUID from search_customers, for human approval in Office. Catalog prices are estimates excluding VAT. No order is saved or confirmed and no stock is reserved.",
    inputSchema: draft,
    outputSchema: object(
      {
        status: { type: "string" },
        kind: { type: "string" },
        draft,
        customer: object({ customer_id: uuid, name: text }),
        preview: {
          type: "array",
          items: object({
            product_id: uuid,
            name: text,
            quantity: { type: "string" },
            price: text,
            currency: { type: "string" },
          }),
        },
        review_url: { type: "string" },
        expires_in: amount,
        instructions: { type: "string" },
      },
      ["status", "draft", "preview"]
    ),
    operations: ["orders_create", "products_get"],
    draft: true,
    async run(context, args: unknown) {
      if (!isOrderDraft(args))
        throw new McpToolError(
          "Invalid order quantities or duplicate products."
        )
      const list = getOperation("relations_list")
      if (
        args.customer_id &&
        !(list && isToolAllowed(list, context.permissions))
      )
        throw new McpToolError(
          "Your Sayla permissions do not allow choosing a customer."
        )
      const preview = await Promise.all(
        args.lines.map(async ({ product_id, quantity }) => {
          const { data } = await read(context, "products_get", {
            path: { product: product_id },
          })
          if (data.id !== product_id.toLowerCase() || !data.currency)
            throw new McpToolError("Product unavailable.")
          return {
            product_id,
            name: data.name,
            quantity,
            price: data.price,
            currency: data.currency,
          }
        })
      )
      if (new Set(preview.map((line) => line.currency)).size !== 1)
        throw new McpToolError("All products must use the same currency.")
      const base = { status: "requires_approval", kind: "order", draft: args }
      if (!args.customer_id) return { ...base, preview }
      const { data } = await get(context, "relations_get", {
        path: { relation: args.customer_id },
      })
      if (at(data, "id") !== args.customer_id.toLowerCase())
        throw new McpToolError("Customer unavailable.")
      // The approver must see who the order is for.
      const name = customerName(data)
      if (!name) throw new McpToolError("Customer unavailable.")
      return {
        ...base,
        preview,
        customer: { customer_id: args.customer_id, name },
      }
    },
  },
  {
    name: "prepare_customer_draft",
    title: "Prepare customer draft",
    area: "Drafts for approval",
    example: "prepare a new business customer called Acme BV",
    description:
      "Propose one new customer for human approval in Office. A business needs company_name; a person needs last_name and no company_name. Nothing is saved until the employee approves.",
    inputSchema: customer,
    outputSchema: object(
      {
        status: { type: "string" },
        kind: { type: "string" },
        draft: customer,
        preview: customer,
        review_url: { type: "string" },
        expires_in: amount,
        instructions: { type: "string" },
      },
      ["status", "draft", "preview"]
    ),
    operations: ["relations_create"],
    draft: true,
    async run(_context, args: unknown) {
      if (!isCustomerDraft(args))
        throw new McpToolError(
          "A business needs company_name. A person needs last_name and no company_name."
        )
      return {
        status: "requires_approval",
        kind: "customer",
        draft: args,
        preview: customerFields(args),
      }
    },
  },
]

function permitted(context: VoiceContext) {
  if (!context.userId || !context.token || !context.workspaceId) return []
  const allowed = tools.filter(({ operations }) =>
    operations.every((id) => {
      const operation = getOperation(id)
      return (
        operation?.disposition === "execute" &&
        operation.availability !== "unavailable" &&
        // The catalog marks routes not yet reviewed for assistants; a tool on one stays hidden unless approved above.
        (approvedInternal.has(id) ||
          !operation.authorization.predicates.some((p) =>
            p.startsWith("Internal")
          )) &&
        isToolAllowed(operation, context.permissions)
      )
    })
  )
  // Help alone would advertise a connector that can do nothing for this person.
  return allowed.some(({ area }) => area) ? allowed : []
}

export function listMcpTools(context: VoiceContext) {
  return permitted(context).map(
    ({ name, title, description, inputSchema, outputSchema, draft }) => ({
      name,
      title,
      description,
      inputSchema,
      outputSchema,
      annotations: {
        readOnlyHint: !draft,
        destructiveHint: false,
        openWorldHint: false,
      },
    })
  )
}

type Reads = {
  products_list: PaginatedProductResource
  products_get: EnvelopeProductResource
  stock_with_bins: EnvelopeVecStockWithBins
  orders_get: EnvelopeOrderResource
  orders_sales_summary: EnvelopeSalesSummary
}

// callBackend validates successful envelopes against the generated API contract.
async function get(context: VoiceContext, id: string, args: ActionArguments) {
  const body = await read(context, id as keyof Reads, args)
  const total = at(body, "meta.total")
  return {
    data: at(body, "data"),
    total: typeof total === "number" ? total : null,
  }
}

async function read<K extends keyof Reads>(
  context: VoiceContext,
  id: K,
  args: ActionArguments
): Promise<Reads[K]> {
  const action = prepareAction(id, args, context.workspaceId)
  if (action.write || action.method !== "GET")
    throw new McpToolError("Read unavailable.")
  const result = await callBackend(action, context, "")
  if (result.status !== "completed")
    throw new McpToolError(
      result.httpStatus === 404
        ? "Not found in this workspace. Look up the ID first."
        : result.httpStatus === 403
          ? "Your Sayla permissions do not allow this."
          : "Unable to retrieve this workspace data."
    )
  return result.data as Reads[K]
}

// Stock quantities are decimal(19,2) and can exceed Number's safe precision.
function availableStock(onHand: string, reserved: string) {
  if (![onHand, reserved].every((value) => /^-?\d{1,17}\.\d{2}$/.test(value)))
    throw new McpToolError("Invalid stock quantities.")
  const units =
    BigInt(onHand.replace(".", "")) - BigInt(reserved.replace(".", ""))
  const digits = (units < 0n ? -units : units).toString().padStart(3, "0")
  return (units < 0n ? "-" : "") + digits.slice(0, -2) + "." + digits.slice(-2)
}

export async function callMcpTool(
  context: VoiceContext,
  name: string,
  args: unknown
): Promise<Record<string, unknown>> {
  const tool = permitted(context).find((t) => t.name === name)
  if (!tool)
    throw new McpToolError("Tool unavailable for this workspace or user.")
  if (!ajv.validate(tool.inputSchema, args))
    throw new McpToolError("Invalid tool arguments.")
  try {
    return await tool.run(context, args as never)
  } catch (error) {
    if (error instanceof McpToolError) throw error
    throw new McpToolError("Unable to retrieve this workspace data.")
  }
}
