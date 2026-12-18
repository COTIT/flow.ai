import { beforeEach, expect, test, vi } from "vitest"
import { McpToolError } from "@/lib/mcp/tools"
import { DELETE, GET, POST } from "./route"

const { config, authenticate, list, call, prompts, prompt } = vi.hoisted(
  () => ({
    config: vi.fn(),
    authenticate: vi.fn(),
    list: vi.fn(),
    call: vi.fn(),
    prompts: vi.fn(),
    prompt: vi.fn(),
  })
)
vi.mock("@/lib/mcp/prompts", () => ({
  listMcpPrompts: prompts,
  getMcpPrompt: prompt,
}))
vi.mock("@/lib/mcp/auth", () => ({
  headers: { "Cache-Control": "no-store" },
  mcpConfig: config,
  authenticateMcp: authenticate,
}))
vi.mock("@/lib/mcp/tools", () => ({
  listMcpTools: list,
  McpToolError: class extends Error {},
}))
vi.mock("@/lib/mcp/review", () => ({ callWithReview: call }))

const origin = "https://office.example"
const url = origin + "/api/mcp"
const context = { workspaceId: "ours", token: "private-token" }
const base = { jsonrpc: "2.0", id: 0 }
const invoke = {
  ...base,
  method: "tools/call",
  params: { name: "lookup", arguments: { key: "test" } },
}
const current = "2026-07-28"
const meta = {
  "io.modelcontextprotocol/protocolVersion": current,
  "io.modelcontextprotocol/clientCapabilities": {},
}
const modern = {
  "mcp-protocol-version": current,
  "mcp-method": invoke.method,
  "mcp-name": invoke.params.name,
}
const modernCall = { ...invoke, params: { ...invoke.params, _meta: meta } }

function post(value: unknown, headers: Record<string, string> = {}) {
  return POST(
    new Request(url, {
      method: "POST",
      headers: {
        "content-type": "application/json; charset=utf-8",
        accept: "application/json, text/event-stream",
        ...headers,
      },
      body:
        typeof value === "string"
          ? value
          : value instanceof Uint8Array
            ? new Uint8Array(value)
            : JSON.stringify(value),
    })
  )
}

beforeEach(() => {
  vi.resetAllMocks()
  config.mockResolvedValue({ origin })
  authenticate.mockResolvedValue(context)
  list.mockReturnValue([{ name: "lookup" }])
  call.mockResolvedValue({ found: true })
  prompts.mockReturnValue([{ name: "starter" }])
  prompt.mockReturnValue({ messages: [] })
})

test("disabled endpoint and wrong origins fail before authentication", async () => {
  config.mockResolvedValueOnce(null)
  expect((await post(invoke)).status).toBe(404)
  for (const bad of ["null", "", origin + ".example", origin + "/"]) {
    expect((await post(invoke, { origin: bad })).status).toBe(403)
    expect(
      (await GET(new Request(url, { headers: { origin: bad } }))).status
    ).toBe(403)
  }
  expect(authenticate).not.toHaveBeenCalled()
})

test("no server streams or session state", async () => {
  for (const method of ["GET", "DELETE"]) {
    const response = await (method === "GET" ? GET : DELETE)(
      new Request(url, { method })
    )
    expect(response.status).toBe(405)
    expect(response.headers.get("allow")).toBe("POST")
  }
})

test("preserves OAuth challenges before parsing or dispatch", async () => {
  const auth =
    await vi.importActual<typeof import("@/lib/mcp/auth")>("@/lib/mcp/auth")
  authenticate.mockImplementationOnce(auth.authenticateMcp)
  const response = await post("not-json", { accept: "*/*" })
  expect(response.status).toBe(401)
  expect(response.headers.get("www-authenticate")).toBe(
    'Bearer resource_metadata="https://office.example/.well-known/oauth-protected-resource/api/mcp", scope="sayla:assist"'
  )
  expect(response.headers.get("cache-control")).toBe("no-store")
  expect(list).not.toHaveBeenCalled()
  expect(call).not.toHaveBeenCalled()
})

test.each([
  ["2025-03-26", "2025-03-26"],
  ["2025-06-18", "2025-06-18"],
  ["2025-11-25", "2025-11-25"],
  ["2099-01-01", "2025-11-25"],
])("negotiates initialize %s", async (protocolVersion, expected) => {
  const response = await post(
    {
      ...base,
      method: "initialize",
      params: {
        protocolVersion,
        capabilities: {},
        clientInfo: { name: "client", version: "1" },
      },
    },
    { origin }
  )
  expect(response.headers.get("mcp-session-id")).toBeNull()
  expect(response.headers.get("cache-control")).toBe("no-store")
  expect(await response.json()).toEqual({
    ...base,
    result: {
      protocolVersion: expected,
      capabilities: { tools: {}, prompts: {} },
      serverInfo: { name: "sayla", title: "Sayla", version: "1.1.0" },
      instructions: expect.stringContaining("sayla_help"),
    },
  })
})

test("accepts notifications without dispatch and handles ping and list with current authorization", async () => {
  const notification = await post({
    jsonrpc: "2.0",
    method: "notifications/initialized",
  })
  expect(notification.status).toBe(202)
  expect(await notification.text()).toBe("")
  const ping = await post({ ...base, method: "ping" })
  expect(await ping.json()).toEqual({ ...base, result: {} })
  const listing = await post(
    { ...base, id: "abc", method: "tools/list" },
    { "mcp-protocol-version": "2025-11-25" }
  )
  expect(await listing.json()).toEqual({
    ...base,
    id: "abc",
    result: { tools: [{ name: "lookup" }] },
  })
  expect(list).toHaveBeenCalledWith(context)
  expect(call).not.toHaveBeenCalled()
  expect(authenticate).toHaveBeenCalledTimes(3)
})

test("supports current protocol discovery without initialize", async () => {
  const method = "server/discover"
  const response = await post(
    { ...base, method, params: { _meta: meta } },
    { "mcp-protocol-version": current, "mcp-method": method }
  )
  expect(await response.json()).toMatchObject({
    ...base,
    result: {
      resultType: "complete",
      supportedVersions: [current, "2025-11-25", "2025-06-18", "2025-03-26"],
      capabilities: { tools: {}, prompts: {} },
      instructions: expect.stringContaining("review_url"),
      _meta: { "io.modelcontextprotocol/serverInfo": { name: "sayla" } },
    },
  })
})

test("calls through review with only tool arguments in both protocol versions", async () => {
  for (const response of [
    await post(invoke),
    await post(modernCall, { ...modern, "mcp-name": "=?base64?bG9va3Vw?=" }),
  ]) {
    expect(await response.json()).toMatchObject({
      ...base,
      result: {
        structuredContent: { found: true },
        content: [{ type: "text", text: '{"found":true}' }],
      },
    })
  }
  expect(call).toHaveBeenCalledTimes(2)
  expect(call).toHaveBeenCalledWith(
    context,
    "lookup",
    { key: "test" },
    { origin }
  )
})

test("rejects bad media types, malformed JSON, non-UTF-8 and oversized bodies even without accurate Content-Length", async () => {
  expect(
    (await post(invoke, { "content-type": "application/jsonp" })).status
  ).toBe(415)
  expect((await post(invoke, { accept: "application/json" })).status).toBe(406)
  expect(
    (await post(" ".repeat(131073), { "content-length": "1" })).status
  ).toBe(413)
  for (const value of ["{", new Uint8Array([34, 255, 34])]) {
    const response = await post(value)
    expect(await response.json()).toMatchObject({ error: { code: -32700 } })
  }
  expect(call).not.toHaveBeenCalled()
})

test("refuses invalid envelopes, params, hidden tools and unknown methods", async () => {
  for (const value of [
    [invoke],
    null,
    { ...invoke, jsonrpc: "1.0" },
    { ...invoke, id: null },
    { ...invoke, id: 1.5 },
    { ...invoke, id: undefined },
    { ...invoke, result: {} },
  ]) {
    expect(await (await post(value)).json()).toMatchObject({
      error: { code: -32600 },
    })
  }
  for (const params of [
    [],
    null,
    {},
    { name: "secret" },
    { name: "lookup", arguments: [] },
    { name: "lookup", arguments: null },
  ]) {
    expect(await (await post({ ...invoke, params })).json()).toMatchObject({
      ...base,
      error: { code: -32602 },
    })
  }
  expect(
    await (await post({ ...base, method: "resources/list" })).json()
  ).toMatchObject({ ...base, error: { code: -32601 } })
  expect(call).not.toHaveBeenCalled()
})

test("rejects mismatched and missing headers, metadata and unsupported versions", async () => {
  for (const headers of [
    {},
    { ...modern, "mcp-method": "ping" },
    { ...modern, "mcp-name": "else" },
    { ...modern, "mcp-protocol-version": "2025-11-25" },
  ]) {
    const response = await post(modernCall, headers)
    expect(response.status).toBe(400)
    expect(await response.json()).toMatchObject({ error: { code: -32020 } })
  }
  expect((await post(invoke, { "mcp-method": "ping" })).status).toBe(400)
  expect((await post(invoke, { "mcp-name": "else" })).status).toBe(400)
  expect((await post(invoke, { "mcp-protocol-version": "bad" })).status).toBe(
    400
  )
  expect(await (await post(invoke, modern)).json()).toMatchObject({
    error: { code: -32602 },
  })
  const requested = "2099-01-01"
  const response = await post(
    {
      ...invoke,
      params: {
        ...invoke.params,
        _meta: {
          ...meta,
          "io.modelcontextprotocol/protocolVersion": requested,
        },
      },
    },
    { ...modern, "mcp-protocol-version": requested }
  )
  expect(await response.json()).toMatchObject({
    error: {
      code: -32022,
      data: { requested, supported: expect.arrayContaining([current]) },
    },
  })
  expect(call).not.toHaveBeenCalled()
})

test("shows only explicit tool errors and hides internal failures", async () => {
  call.mockRejectedValueOnce(new McpToolError("Check the key."))
  expect(await (await post(invoke)).json()).toEqual({
    ...base,
    result: {
      isError: true,
      content: [{ type: "text", text: "Check the key." }],
    },
  })
  call.mockRejectedValueOnce(new Error(context.token))
  expect(await (await post(invoke)).json()).toEqual({
    ...base,
    error: { code: -32603, message: "Internal error" },
  })
})

test("lists and fills prompts with current authorization, never as a tool call", async () => {
  const listing = await post({ ...base, method: "prompts/list" })
  expect(await listing.json()).toEqual({
    ...base,
    result: { prompts: [{ name: "starter" }] },
  })
  expect(prompts).toHaveBeenCalledWith(context)
  const get = { ...base, method: "prompts/get" }
  const params = { name: "starter", arguments: { product: "rice" } }
  expect(await (await post({ ...get, params })).json()).toEqual({
    ...base,
    result: { messages: [] },
  })
  expect(prompt).toHaveBeenCalledWith(context, "starter", { product: "rice" })
  expect((await post({ ...get, params }, { "mcp-name": "else" })).status).toBe(
    400
  )
  prompt.mockReturnValue(null)
  for (const bad of [
    params,
    {},
    { name: 1 },
    { name: "starter", arguments: [] },
    { cursor: "x" },
  ]) {
    const method = "cursor" in bad ? "prompts/list" : "prompts/get"
    expect(
      await (await post({ ...base, method, params: bad })).json()
    ).toMatchObject({ ...base, error: { code: -32602 } })
  }
  expect(call).not.toHaveBeenCalled()
})
