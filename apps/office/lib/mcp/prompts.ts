import "server-only"
import type { VoiceContext } from "../voice/server"
import { listMcpTools } from "./tools"

type Prompt = {
  name: string
  title: string
  description: string
  arguments: { name: string; description: string; required: true }[]
  /** Every tool the starter relies on; missing one hides it. */
  tools: string[]
  text: (args: Record<string, string>) => string
}

const arg = (name: string, description: string) => ({
  name,
  description,
  required: true as const,
})

// Starters a client may show in its own menu. They only phrase a request; tools still enforce access.
const prompts: Prompt[] = [
  {
    name: "what_can_sayla_do",
    title: "What can Sayla do",
    description: "List the Sayla actions you can use, with examples.",
    arguments: [],
    tools: ["sayla_help"],
    text: () =>
      "Call sayla_help and show me the Sayla actions I can use, grouped by area, with one example each.",
  },
  {
    name: "get_product",
    title: "Get product",
    description: "Find a product by name or code and show details and stock.",
    arguments: [arg("product", "Product name or code")],
    tools: ["list_products", "get_product"],
    text: ({ product }) =>
      `Find the Sayla product ${product} with list_products, then show its details with get_product. If several match, ask me which one.`,
  },
  {
    name: "products_in_category",
    title: "Products in a category",
    description: "List the products of one category.",
    arguments: [arg("category", "Category name")],
    tools: ["list_categories", "list_products"],
    text: ({ category }) =>
      `Find the Sayla category ${category} with list_categories, then list its products with list_products.`,
  },
  {
    name: "sales_overview",
    title: "Sales overview",
    description: "Summarize sales for a period.",
    arguments: [arg("period", "For example: last month")],
    tools: ["sales_summary"],
    text: ({ period }) =>
      `Summarize Sayla sales for ${period} with sales_summary. Keep currencies separate and format minor units with each currency's decimals.`,
  },
  {
    name: "unpaid_invoices",
    title: "Unpaid invoices",
    description: "List invoices that are still unpaid.",
    arguments: [],
    tools: ["list_invoices"],
    text: () =>
      "List unpaid Sayla invoices with list_invoices. Show number, customer, due date and open amount.",
  },
  {
    name: "draft_order",
    title: "Draft an order",
    description: "Prepare an order draft for your approval in Office.",
    arguments: [arg("items", "Products and quantities")],
    tools: ["list_products", "prepare_order_draft"],
    text: ({ items }) =>
      `Prepare a Sayla order draft for ${items}. Look up each product with list_products first, then call prepare_order_draft and give me the Office review link.`,
  },
]

function allowed(context: VoiceContext) {
  const names = new Set(listMcpTools(context).map((tool) => tool.name))
  return prompts.filter(({ tools }) => tools.every((tool) => names.has(tool)))
}

export function listMcpPrompts(context: VoiceContext) {
  return allowed(context).map(({ name, title, description, arguments: a }) => ({
    name,
    title,
    description,
    arguments: a,
  }))
}

// Arguments are data inside curly quotes: no control characters, no quote that could close them.
const quoted = (value: string) =>
  "“" +
  value
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u001f\u007f\s]+/g, " ")
    .replace(/["“”]/g, "'")
    .trim() +
  "”"

export function getMcpPrompt(
  context: VoiceContext,
  name: string,
  args: Record<string, unknown>
) {
  const prompt = allowed(context).find((p) => p.name === name)
  if (!prompt) return null
  const wanted = prompt.arguments.map((a) => a.name)
  const values: Record<string, string> = {}
  for (const key of wanted) {
    const value = args[key]
    if (typeof value !== "string" || !value.trim() || value.length > 200)
      return null
    values[key] = quoted(value)
  }
  if (Object.keys(args).some((key) => !wanted.includes(key))) return null
  return {
    description: prompt.description,
    messages: [
      {
        role: "user" as const,
        content: { type: "text" as const, text: prompt.text(values) },
      },
    ],
  }
}
