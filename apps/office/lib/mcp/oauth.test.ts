import { createHash, randomBytes } from "node:crypto"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { POST as office } from "@/app/api/mcp/office/route"
import { POST as rpc } from "@/app/api/mcp/route"
import * as backend from "../voice/server"
import { hash, opaque, scope, mcpConfig } from "./auth"
import { issuerInfo, resourceInfo, authorize, exchange } from "./oauth"

const origin = "https://office.test",
  resource = origin + "/api/mcp"
const workspaceId = "00000000-0000-4000-8000-000000000001"
const actor = "00000000-0000-4000-8000-000000000002"
const product = "00000000-0000-4000-8000-000000000003"
const authSecret = opaque(),
  verifier = opaque()
const client_id = "sayla-claude",
  redirect_uri = "https://claude.ai/api/mcp/auth_callback"
const base = {
  resource,
  client_id,
  redirect_uri,
  response_type: "code",
  code_challenge: hash(verifier),
  code_challenge_method: "S256",
  state: opaque(),
  scope: scope + " offline_access",
}
const start = (fields = {}) =>
  authorize(
    new Request(
      resource + "/authorize?" + new URLSearchParams({ ...base, ...fields })
    )
  )
const database = process.env.MCP_TEST_DATABASE_URL
beforeEach(() => {
  for (const [key, value] of Object.entries({
    MCP_ENABLED: "true",
    MCP_ORIGIN: origin,
    API_URL: "https://api.test/v1",
    MCP_DATABASE_URL: database ?? "postgresql://localhost/unused",
    MCP_ENCRYPTION_KEY: randomBytes(32).toString("hex"),
    MCP_CLAUDE_SECRET: authSecret,
    MCP_CHATGPT_SECRET: opaque(),
    ASSISTANT_ENABLED: "true",
    ASSISTANT_WORKSPACE_ALLOWLIST: workspaceId,
  }))
    vi.stubEnv(key, value)
})
afterEach(() => {
  vi.unstubAllEnvs()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})
it("publishes the exact protected resource, issuer and PKCE requirement only when enabled", async () => {
  expect(await (await resourceInfo()).json()).toMatchObject({
    resource,
    authorization_servers: [origin],
  })
  expect(await (await issuerInfo()).json()).toMatchObject({
    issuer: origin,
    code_challenge_methods_supported: ["S256"],
    authorization_response_iss_parameter_supported: true,
  })
  vi.stubEnv("MCP_ENABLED", "false")
  expect((await resourceInfo()).status).toBe(404)
})
it("requires separate encryption and provider secrets", async () => {
  vi.stubEnv("MCP_CHATGPT_SECRET", authSecret)
  expect((await issuerInfo()).status).toBe(503)
  vi.stubEnv("MCP_CHATGPT_SECRET", "")
  expect((await issuerInfo()).status).toBe(200)
  const reused = randomBytes(32).toString("hex")
  vi.stubEnv("MCP_ENCRYPTION_KEY", reused)
  vi.stubEnv("MCP_CLAUDE_SECRET", reused)
  expect((await issuerInfo()).status).toBe(503)
})
it("rejects unapproved clients and callbacks without redirecting", async () => {
  for (const fields of [
    { client_id: "other" },
    { redirect_uri: redirect_uri + "?next=1" },
    { state: "" },
  ]) {
    const res = await start(fields)
    expect(res.status).toBe(400)
    expect(res.headers.has("Location")).toBe(false)
  }
  const chat = await start({
    client_id: "sayla-chatgpt",
    redirect_uri: "https://chatgpt.com/connector_platform_oauth_redirect",
  })
  expect(chat.headers.get("location")).toMatch(
    /^https:\/\/office.test\/mcp\?connect=/
  )
})
it("binds the audience, scope and code challenge", async () => {
  for (const fields of [
    { resource: "https://elsewhere.test/" },
    { scope: "write" },
    { code_challenge_method: "plain" },
  ]) {
    const url = new URL((await start(fields)).headers.get("location")!)
    expect(url.searchParams.get("error")).toBeTruthy()
    expect(url.searchParams.get("iss")).toBe(origin)
    expect(url.searchParams.has("code")).toBe(false)
  }
})
it("requires the Office cookie and exact origin for decisions", async () => {
  for (const [source, bearer] of [
    ["https://untrusted.test", "browser.office." + "a".repeat(64)],
    [origin, "sm_access_" + opaque()],
  ] as const) {
    const res = await office(
      new Request(resource + "/office", {
        method: "POST",
        headers: {
          Origin: source,
          Authorization: "Bearer " + bearer,
          "Content-Type": "application/json",
        },
        body: "{}",
      })
    )
    expect(res.status).toBe(403)
  }
})

it.skipIf(!database)(
  "runs real PostgreSQL consent, rotation, review, concurrent approval and revocation",
  async () => {
    const c = await mcpConfig()
    if (!c) throw Error("missing config")
    const plain = randomBytes(32).toString("hex")
    const replacement = randomBytes(32).toString("hex")
    let originalRevoked = false,
      profilesDown = false
    const browser = (session: string) =>
      "browser.office." +
      createHash("sha256")
        .update("sayla:office:" + session)
        .digest("hex")
    let current = actor,
      price = "12.50"
    const writes: string[] = []
    const targets: string[] = []
    const lines = [{ product_id: product, quantity: "1" }]
    vi.stubGlobal("fetch", async (url: string, opts: RequestInit) => {
      const auth = new Headers(opts.headers).get("Authorization")
      expect(["Bearer " + plain, "Bearer " + replacement]).toContain(auth)
      if (originalRevoked && auth === "Bearer " + plain)
        return new Response(null, { status: 401 })
      if (profilesDown && url.endsWith("/me"))
        return new Response(null, { status: 503 })
      if (url.endsWith("/me/workspaces"))
        return Response.json({ data: [{ id: workspaceId }] })
      if (url.endsWith("/farm/me")) return new Response(null, { status: 403 })
      if (url.endsWith("/me"))
        return Response.json({
          data: {
            user: {
              id: current,
              permissions: [
                { workspace: workspaceId, permissions: ["workspace_owner"] },
              ],
            },
          },
        })
      if (/\/(orders|relations)$/.test(url) && opts.method === "POST") {
        targets.push(new URL(url).pathname)
        writes.push(String(opts.body))
        return Response.json({ data: { order_id: product } }, { status: 201 })
      }
      throw Error("Unexpected backend request")
    })
    vi.spyOn(backend, "callBackend").mockImplementation(async (action) => {
      expect(action.method).toBe("GET")
      return {
        status: "completed",
        data: {
          data:
            action.operationId === "relations_get"
              ? { id: actor, company_name: "Acme", email: "private@acme.test" }
              : { id: product, name: "Book", price, currency: "EUR" },
        },
      }
    })
    const decision = (
      mode: string,
      ticket: string,
      command: string,
      session = plain
    ) =>
      office(
        new Request(resource + "/office", {
          method: "POST",
          headers: {
            Origin: origin,
            Authorization: "Bearer " + browser(session),
            Cookie: "__Host-sayla-office=" + session,
            "Content-Type": "application/json",
          },
          body: JSON.stringify({ workspaceId, mode, ticket, command }),
        })
      )
    const ticket = new URL(
      (await start()).headers.get("location")!
    ).searchParams.get("connect")!
    expect((await decision("connect", ticket + "x", "allow")).ok).toBe(false)
    const consent = await decision("connect", ticket, "allow")
    expect(consent.status).toBe(200)
    expect((await decision("connect", ticket, "allow")).ok).toBe(false)
    const callback = new URL((await consent.json()).location)
    expect(callback.searchParams.get("state")).toBe(base.state)
    const code = callback.searchParams.get("code")!
    const request = (extra: Record<string, string>, revoke = false) =>
      exchange(
        new Request(resource + "/token", {
          method: "POST",
          body: new URLSearchParams({
            client_id,
            client_secret: authSecret,
            resource,
            ...extra,
          }),
        }),
        revoke
      )
    const grant = {
      grant_type: "authorization_code",
      redirect_uri,
      code_verifier: verifier,
      code,
    }
    expect((await request({ ...grant, code_verifier: opaque() })).ok).toBe(
      false
    )
    expect((await request({ ...grant, client_secret: opaque() })).status).toBe(
      401
    )
    const initial = await request(grant)
    expect(initial.status).toBe(200)
    const tokens = await initial.json()
    expect((await request(grant)).ok).toBe(false)
    const call = (access: string, method = "tools/list", params = {}) =>
      rpc(
        new Request(resource, {
          method: "POST",
          headers: {
            Authorization: "Bearer " + access,
            Accept: "application/json, text/event-stream",
            "Content-Type": "application/json",
          },
          body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
        })
      )
    const refresh = {
      grant_type: "refresh_token",
      refresh_token: tokens.refresh_token,
    }
    const rotated = await request(refresh)
    expect(rotated.status).toBe(200)
    const { access_token } = await rotated.json()
    expect((await request(refresh)).ok).toBe(false)
    expect((await call(tokens.access_token)).status).toBe(401)
    const list = await (await call(access_token)).json()
    expect(list.result.tools).toHaveLength(23)
    const prepare = async (
      name = "prepare_order_draft",
      args: object = { lines }
    ) => {
      const prepared = await (
        await call(access_token, "tools/call", { name, arguments: args })
      ).json()
      expect(prepared.result.structuredContent.instructions).toContain(
        "Nothing has been saved"
      )
      const link = JSON.parse(prepared.result.content[0].text).review_url
      return new URL(link).searchParams.get("review")!
    }
    const chatId = "sayla-chatgpt"
    const chatRedirect = "https://chatgpt.com/connector_platform_oauth_redirect"
    const chatSecret = opaque()
    vi.stubEnv("MCP_CHATGPT_SECRET", chatSecret)
    const chatRequest = await start({
      client_id: chatId,
      redirect_uri: chatRedirect,
      scope,
    })
    const chatTicket = new URL(
      chatRequest.headers.get("location")!
    ).searchParams.get("connect")!
    const chatConsent = await decision("connect", chatTicket, "allow")
    const chatCode = new URL(
      (await chatConsent.json()).location
    ).searchParams.get("code")!
    const chatExchange = await exchange(
      new Request(resource + "/token", {
        method: "POST",
        headers: {
          Authorization:
            "Basic " +
            Buffer.from(chatId + ":" + chatSecret).toString("base64"),
        },
        body: new URLSearchParams({
          ...grant,
          resource,
          code: chatCode,
          redirect_uri: chatRedirect,
        }),
      })
    )
    expect(chatExchange.status).toBe(200)
    const chatTokens = await chatExchange.json()
    expect(chatTokens.refresh_token).toBeUndefined()
    expect((await call(chatTokens.access_token)).ok).toBe(true)
    expect((await request({ token: chatTokens.access_token }, true)).ok).toBe(
      true
    )
    expect((await call(chatTokens.access_token)).ok).toBe(true)
    const ref = await prepare()
    expect(writes).toHaveLength(0)
    current = product
    expect((await decision("review", ref, "approve")).status).toBe(404)
    current = actor
    expect((await decision("review", ref, "view")).status).toBe(200)
    price = "15.00"
    expect((await decision("review", ref, "approve")).status).toBe(409)
    expect((await decision("review", ref, "decline")).ok).toBe(true)
    expect((await decision("review", ref, "approve")).ok).toBe(false)
    expect(writes).toHaveLength(0)
    const ref2 = await prepare()
    await decision("review", ref2, "view")
    const pair = await Promise.all([
      decision("review", ref2, "approve"),
      decision("review", ref2, "approve"),
    ])
    expect(pair.filter((x) => x.ok)).toHaveLength(1)
    expect(writes).toEqual([JSON.stringify({ lines })])
    const company = { type: "business", company_name: "Acme" }
    const ref4 = await prepare("prepare_customer_draft", company)
    expect(await (await decision("review", ref4, "view")).json()).toEqual({
      client: "Claude",
      kind: "customer",
      preview: company,
    })
    expect(await (await decision("review", ref4, "approve")).json()).toEqual({
      status: "saved",
      kind: "customer",
    })
    expect((await decision("review", ref4, "approve")).ok).toBe(false)
    const ref5 = await prepare("prepare_order_draft", {
      lines,
      customer_id: actor,
    })
    const named = await (await decision("review", ref5, "view")).json()
    expect(named).toMatchObject({
      kind: "order",
      customer: { customer_id: actor, name: "Acme" },
    })
    expect(JSON.stringify(named)).not.toContain("private@acme.test")
    expect((await decision("review", ref5, "approve")).ok).toBe(true)
    expect(writes.slice(1)).toEqual([
      JSON.stringify(company),
      JSON.stringify({ lines, relation_id: actor }),
    ])
    const root = "/v1/workspace/" + workspaceId
    expect(targets).toEqual([
      root + "/orders",
      root + "/relations",
      root + "/orders",
    ])
    const ref3 = await prepare()
    profilesDown = true
    expect((await call(access_token)).ok).toBe(false)
    profilesDown = false
    expect((await call(access_token)).status).toBe(200)
    expect((await decision("review", ref3, "view", replacement)).status).toBe(
      200
    )
    originalRevoked = true
    expect(
      (await decision("review", ref3, "approve", replacement)).status
    ).toBe(401)
    expect(writes).toHaveLength(3)
    originalRevoked = false
    expect((await request({ token: access_token }, true)).status).toBe(200)
    expect((await decision("review", ref3, "approve")).ok).toBe(false)
    expect((await call(access_token)).status).toBe(401)
    expect((await decision("manage", "", "disconnect")).ok).toBe(true)
    expect((await call(chatTokens.access_token)).status).toBe(401)
    expect(writes).toHaveLength(3)
  }
)
