import { expect, it } from "vitest"
import type { VoiceContext } from "../voice/server"
import { getMcpPrompt, listMcpPrompts } from "./prompts"
import { listMcpTools } from "./tools"

const context: VoiceContext = {
  userId: "staff",
  token: "test",
  workspaceId: "01950000-0000-7000-8000-000000000001",
  apiUrl: "https://api.test/v1",
  permissions: ["workspace_owner"],
}
const stock = { ...context, permissions: ["stock.list"] }

it("offers a starter only when the caller holds every tool it needs", () => {
  const all = listMcpPrompts(context)
  expect(all.map((p) => p.name)).toEqual([
    "what_can_sayla_do",
    "get_product",
    "products_in_category",
    "sales_overview",
    "unpaid_invoices",
    "draft_order",
  ])
  for (const prompt of all) {
    expect(prompt.title).toMatch(/^[A-Z]/)
    expect(prompt.description).toBeTruthy()
    expect(Object.keys(prompt).sort()).toEqual([
      "arguments",
      "description",
      "name",
      "title",
    ])
  }
  expect(listMcpPrompts(stock).map((p) => p.name)).toEqual([
    "what_can_sayla_do",
  ])
  expect(listMcpPrompts({ ...context, permissions: [] })).toEqual([])
})

it("names only tools the server really has", () => {
  const names = listMcpTools(context).map((t) => t.name)
  for (const { name, arguments: args } of listMcpPrompts(context)) {
    const filled = Object.fromEntries(args.map((a) => [a.name, "x"]))
    const text = getMcpPrompt(context, name, filled)!.messages[0]!.content.text
    for (const tool of text.match(/\b[a-z]+(_[a-z]+)+\b/g) ?? [])
      expect(names).toContain(tool)
  }
})

it("fills arguments as quoted data and refuses bad or hidden requests", () => {
  const prompt = getMcpPrompt(context, "get_product", {
    product: '  olive\n"jacket"\u0000 ',
  })
  expect(prompt).toEqual({
    description: expect.any(String),
    messages: [
      {
        role: "user",
        content: {
          type: "text",
          text: expect.stringContaining("“olive 'jacket'”"),
        },
      },
    ],
  })
  expect(getMcpPrompt(context, "get_product", {})).toBeNull()
  expect(getMcpPrompt(context, "get_product", { product: 1 })).toBeNull()
  expect(
    getMcpPrompt(context, "get_product", { product: "a".repeat(201) })
  ).toBeNull()
  expect(
    getMcpPrompt(context, "get_product", { product: "a", extra: "b" })
  ).toBeNull()
  expect(getMcpPrompt(context, "constructor", {})).toBeNull()
  expect(getMcpPrompt(stock, "get_product", { product: "a" })).toBeNull()
  expect(getMcpPrompt(context, "unpaid_invoices", {})).not.toBeNull()
})
