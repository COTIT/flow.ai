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

const search = object(
  {
    query: { type: "string", maxLength: 100, pattern: "\\S" },
    page: { type: "integer", minimum: 1, maximum: 1000 },
  },
  ["query"]
)
const draft = object({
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
})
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

const tools = [
  {
    name: "search_products",
    description:
      "Search workspace products by name or code. Prices are decimal amounts excluding VAT.",
    inputSchema: search,
    operations: ["products_list"],
  },
  {
    name: "check_stock",
    description:
      "Check on-hand, reserved and available quantities per warehouse stock row for a product UUID from search_products.",
    inputSchema: object({ product_id: uuid }),
    operations: ["stock_with_bins"],
  },
  {
    name: "sales_summary",
    description:
      "Sales per currency in minor units, before refunds. Use RFC 3339 timestamps, from inclusive to exclusive, up to 366 days.",
    inputSchema: object(
      {
        from: time,
        to: time,
        source: { type: "string", enum: ["office", "storefront", "till"] },
      },
      ["from", "to"]
    ),
    operations: ["orders_sales_summary"],
  },
  {
    name: "get_order_status",
    description:
      "Look up one workspace order by its UUID. Returns status and milestone timestamps.",
    inputSchema: object({ order_id: uuid }),
    operations: ["orders_get"],
  },
  {
    name: "prepare_order_draft",
    description:
      "Preview up to 10 distinct products for human approval in Office. Catalog prices are estimates excluding VAT. No order is saved or confirmed and no stock is reserved.",
    inputSchema: draft,
    operations: ["orders_create", "products_get"],
  },
]

export function listMcpTools(context: VoiceContext) {
  if (!context.userId || !context.token || !context.workspaceId) return []
  return tools
    .filter(({ operations }) =>
      operations.every((id) => {
        const operation = getOperation(id)
        return (
          operation?.disposition === "execute" &&
          operation.availability !== "unavailable" &&
          isToolAllowed(operation, context.permissions)
        )
      })
    )
    .map(({ name, description, inputSchema }) => ({
      name,
      description,
      inputSchema,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        openWorldHint: false,
      },
    }))
}

type Reads = {
  products_list: PaginatedProductResource
  products_get: EnvelopeProductResource
  stock_with_bins: EnvelopeVecStockWithBins
  orders_get: EnvelopeOrderResource
  orders_sales_summary: EnvelopeSalesSummary
}

// callBackend validates successful envelopes against the generated API contract.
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
    throw new McpToolError("Unable to retrieve this workspace data.")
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
  const tool = listMcpTools(context).find((t) => t.name === name)
  if (!tool)
    throw new McpToolError("Tool unavailable for this workspace or user.")
  if (!ajv.validate(tool.inputSchema, args))
    throw new McpToolError("Invalid tool arguments.")
  try {
    switch (name) {
      case "search_products": {
        const { query, page = 1 } = args as { query: string; page?: number }
        const params = { query: { q: query.trim(), page, page_size: 10 } }
        const { data, meta } = await read(context, "products_list", params)
        return {
          page,
          total: meta.total,
          products: data.map(
            ({ id, name, reference, status, price, currency }) => ({
              product_id: id,
              name,
              reference,
              status,
              price,
              currency,
            })
          ),
        }
      }
      case "check_stock": {
        const { product_id } = args as { product_id: string }
        const { data } = await read(context, "stock_with_bins", {
          path: { product: product_id },
        })
        return {
          product_id,
          stock: data.map(({ id, warehouse, stock_lvl, reserved }) => ({
            stock_id: id,
            warehouse_id:
              typeof warehouse?.id === "string" ? warehouse.id : null,
            warehouse:
              typeof warehouse?.name === "string" ? warehouse.name : null,
            on_hand: stock_lvl,
            reserved,
            available: availableStock(stock_lvl, reserved),
          })),
        }
      }
      case "sales_summary": {
        const query = args as { from: string; to: string; source?: string }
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
      }
      case "get_order_status": {
        const { order_id } = args as { order_id: string }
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
      }
      case "prepare_order_draft": {
        if (!isOrderDraft(args))
          throw new McpToolError(
            "Invalid order quantities or duplicate products."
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
        return { status: "requires_approval", draft: args, preview }
      }
      default:
        throw new McpToolError("Tool unavailable.")
    }
  } catch (error) {
    if (error instanceof McpToolError) throw error
    throw new McpToolError("Unable to retrieve this workspace data.")
  }
}
