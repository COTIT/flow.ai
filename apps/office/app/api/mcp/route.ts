import { authenticateMcp, headers, mcpConfig } from "@/lib/mcp/auth"
import { getMcpPrompt, listMcpPrompts } from "@/lib/mcp/prompts"
import { callWithReview } from "@/lib/mcp/review"
import { listMcpTools, McpToolError } from "@/lib/mcp/tools"
import { readBounded } from "@/lib/voice/bridge"
import { VoiceError } from "@/lib/voice/server"

export const runtime = "nodejs"

const current = "2026-07-28"
const legacy = ["2025-11-25", "2025-06-18", "2025-03-26"]
const supported = [current, ...legacy]
const serverInfo = { name: "sayla", title: "Sayla", version: "1.1.0" }
const capabilities = { tools: {}, prompts: {} }
// Clients show or feed this to the model; it is the only place to explain how tools chain.
const instructions =
  "Sayla is a business back office. Tools act for the signed-in employee in one workspace and only list what that employee may use. " +
  "When asked what Sayla can do, call sayla_help. " +
  "Tools take UUIDs: find them first with list_products, list_categories, list_orders, search_customers, list_invoices or list_purchase_orders. " +
  "Amounts named total, subtotal, vat, paid, open, gross or net are integer minor units: divide by 10^decimals of that currency and never add different currencies. " +
  "prepare_ tools save nothing: they return a review_url that the employee must open in Sayla Office to approve or decline within 10 minutes. Always show that link."

function object(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value)
}

function clientInfo(value: unknown) {
  return (
    object(value) &&
    typeof value.name === "string" &&
    typeof value.version === "string"
  )
}

function matchesName(header: string | null, name: unknown) {
  if (typeof name !== "string" || header === null) return false
  if (header.startsWith("=?base64?") && header.endsWith("?="))
    return header.slice(9, -2) === Buffer.from(name).toString("base64")
  return header === name
}

async function handle(request: Request) {
  let id: string | number | undefined
  function error(code: number, message: string, status = 400, data?: unknown) {
    return Response.json(
      { jsonrpc: "2.0", id, error: { code, message, data } },
      { status, headers }
    )
  }
  const invalid = () => error(-32602, "Invalid params")
  const mismatch = () => error(-32020, "Header mismatch")
  try {
    const config = await mcpConfig()
    if (!config) return new Response(null, { status: 404, headers })
    const origin = request.headers.get("origin")
    if (origin !== null && origin !== config.origin)
      return new Response(null, { status: 403, headers })
    if (request.method !== "POST")
      return new Response(null, {
        status: 405,
        headers: { ...headers, Allow: "POST" },
      })

    const context = await authenticateMcp(request, config)
    if (context instanceof Response) return context
    if (
      request.headers
        .get("content-type")
        ?.split(";")[0]
        ?.trim()
        .toLowerCase() !== "application/json"
    )
      return error(-32600, "Expected application/json", 415)
    const accept = request.headers
      .get("accept")
      ?.toLowerCase()
      .split(",")
      .map((value) => value.split(";")[0]?.trim())
    if (
      !accept?.includes("application/json") ||
      !accept.includes("text/event-stream")
    )
      return error(-32600, "Accept application/json and text/event-stream", 406)

    let body: Uint8Array
    try {
      body = await readBounded(request.body, 131072)
    } catch (cause) {
      if (
        cause instanceof VoiceError &&
        (cause.status === 413 || cause.status === 408)
      )
        return error(-32600, "Request body limit exceeded", cause.status)
      throw cause
    }
    let rpc: unknown
    try {
      rpc = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(body))
    } catch {
      return error(-32700, "Parse error")
    }
    if (
      !object(rpc) ||
      rpc.jsonrpc !== "2.0" ||
      typeof rpc.method !== "string" ||
      !rpc.method ||
      "result" in rpc ||
      "error" in rpc
    )
      return error(-32600, "Invalid request")
    const { method, params = {} } = rpc
    if (
      typeof rpc.id === "string" ||
      (typeof rpc.id === "number" && Number.isSafeInteger(rpc.id))
    )
      id = rpc.id
    else if ("id" in rpc || !method.startsWith("notifications/"))
      return error(-32600, "Invalid request")
    if (
      !object(params) ||
      (params._meta !== undefined && !object(params._meta))
    )
      return invalid()

    // Legacy clients negotiate via initialize. Modern clients mirror request metadata in HTTP.
    const version = request.headers.get("mcp-protocol-version")
    const meta = params._meta
    const requested = meta?.["io.modelcontextprotocol/protocolVersion"]
    const modern = version === current || requested !== undefined
    const methodHeader = request.headers.get("mcp-method")
    const nameHeader = request.headers.get("mcp-name")
    if ((modern || methodHeader !== null) && methodHeader !== method)
      return mismatch()
    if (
      method === "tools/call" &&
      (modern || nameHeader !== null) &&
      !matchesName(nameHeader, params.name)
    )
      return mismatch()
    if (
      method === "prompts/get" &&
      nameHeader !== null &&
      !matchesName(nameHeader, params.name)
    )
      return mismatch()
    if (modern) {
      const client = meta?.["io.modelcontextprotocol/clientInfo"]
      if (
        typeof requested !== "string" ||
        !object(meta?.["io.modelcontextprotocol/clientCapabilities"]) ||
        (client !== undefined && !clientInfo(client))
      )
        return invalid()
      if (version !== requested) return mismatch()
      if (version !== current)
        return error(-32022, "Unsupported protocol version", 400, {
          supported,
          requested,
        })
    } else if (version !== null && !legacy.includes(version)) {
      return error(-32600, "Unsupported protocol version")
    }

    if (id === undefined) return new Response(null, { status: 202, headers })
    function success(value: Record<string, unknown>) {
      const result = modern
        ? {
            resultType: "complete",
            _meta: { "io.modelcontextprotocol/serverInfo": serverInfo },
            ...value,
          }
        : value
      return Response.json({ jsonrpc: "2.0", id, result }, { headers })
    }

    if (method === "initialize" && !modern) {
      const { protocolVersion, capabilities: clientCapabilities } = params
      if (
        typeof protocolVersion !== "string" ||
        !object(clientCapabilities) ||
        !clientInfo(params.clientInfo)
      )
        return invalid()
      return success({
        protocolVersion: legacy.includes(protocolVersion)
          ? protocolVersion
          : legacy[0],
        capabilities,
        serverInfo,
        instructions,
      })
    }
    if (method === "server/discover" && modern)
      return success({
        supportedVersions: supported,
        capabilities,
        instructions,
      })
    if (method === "ping") return success({})
    if (method === "tools/list") {
      if (params.cursor !== undefined) return invalid()
      return success({ tools: listMcpTools(context) })
    }
    if (method === "prompts/list") {
      if (params.cursor !== undefined) return invalid()
      return success({ prompts: listMcpPrompts(context) })
    }
    if (method === "prompts/get") {
      const { name, arguments: args = {} } = params
      if (typeof name !== "string" || !object(args)) return invalid()
      const prompt = getMcpPrompt(context, name, args)
      return prompt ? success(prompt) : invalid()
    }
    if (method === "tools/call") {
      const { name, arguments: args = {} } = params
      if (typeof name !== "string" || !object(args)) return invalid()
      if (!listMcpTools(context).some((tool) => tool.name === name))
        return error(-32602, "Unknown tool")
      try {
        const data = await callWithReview(context, name, args, config)
        // Text mirrors the structured result for clients that predate structuredContent.
        return success({
          structuredContent: data,
          content: [{ type: "text", text: JSON.stringify(data) }],
        })
      } catch (cause) {
        if (!(cause instanceof McpToolError)) throw cause
        return success({
          isError: true,
          content: [{ type: "text", text: cause.message }],
        })
      }
    }
    return error(-32601, "Method not found", modern ? 404 : 200)
  } catch {
    return error(-32603, "Internal error", 500)
  }
}

// Apply the same Origin and disabled checks to unsupported methods, including preflights.
export {
  handle as POST,
  handle as GET,
  handle as DELETE,
  handle as OPTIONS,
  handle as PUT,
  handle as PATCH,
}
