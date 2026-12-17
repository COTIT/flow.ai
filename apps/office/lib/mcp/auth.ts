import "server-only"
import {
  createCipheriv,
  createDecipheriv,
  createHash,
  randomBytes,
  timingSafeEqual,
} from "node:crypto"
import pg from "pg"
import { requireAssistantAdmission } from "@/lib/voice/admission"
import { verifyLogin, VoiceError, type VoiceContext } from "@/lib/voice/server"
import { voiceSetting } from "@/lib/voice/settings"

export const scope = "sayla:assist"
export const headers = {
  "Cache-Control": "no-store",
  "Referrer-Policy": "no-referrer",
  "X-Content-Type-Options": "nosniff",
}
export const opaque = () => randomBytes(32).toString("base64url")
export const hash = (s: string) =>
  createHash("sha256").update(s).digest("base64url")
export const same = (a: string, b: string) =>
  timingSafeEqual(Buffer.from(hash(a)), Buffer.from(hash(b)))
export type McpConfig = {
  origin: string
  resource: string
  apiUrl: string
  key: Buffer
  db: pg.Pool
  clients: Map<string, { secret: string; redirect: string; label: string }>
}
export type Delegation = VoiceContext & { grantId: string; userId: string }
const runtime = globalThis as typeof globalThis & { saylaMcpPool?: pg.Pool }
const callbacks = {
  chatgpt: "https://chatgpt.com/connector_platform_oauth_redirect",
  claude: "https://claude.ai/api/mcp/auth_callback",
}
export async function mcpConfig(): Promise<McpConfig | null> {
  if (process.env.MCP_ENABLED !== "true") return null
  const origin = process.env.MCP_ORIGIN ?? ""
  const [key, url, apiUrl] = (await Promise.all(
    ["MCP_ENCRYPTION_KEY", "MCP_DATABASE_URL", "API_URL"].map(voiceSetting)
  )) as [string, string, string]
  if (
    !/^https:\/\//.test(origin) ||
    new URL(origin).origin !== origin ||
    !url ||
    !apiUrl ||
    !/^[a-f0-9]{64}$/.test(key)
  )
    throw new Error("Invalid MCP configuration")
  const clients: McpConfig["clients"] = new Map()
  for (const name of ["chatgpt", "claude"] as const) {
    const secret = await voiceSetting("MCP_" + name.toUpperCase() + "_SECRET")
    if (!secret) continue
    if (!/^[a-zA-Z0-9_-]{43,128}$/.test(secret) || same(key, secret))
      throw new Error("Invalid MCP client configuration")
    clients.set("sayla-" + name, {
      secret,
      redirect: callbacks[name],
      label: name === "claude" ? "Claude" : "ChatGPT",
    })
  }
  if (
    !clients.size ||
    (clients.size === 2 &&
      same(
        clients.get("sayla-chatgpt")!.secret,
        clients.get("sayla-claude")!.secret
      ))
  )
    throw new Error("Invalid MCP clients")
  const db = (runtime.saylaMcpPool ??= new pg.Pool({
    connectionString: url,
    max: 4,
    connectionTimeoutMillis: 4000,
    statement_timeout: 5000,
    idleTimeoutMillis: 20000,
    allowExitOnIdle: true,
  }).on("error", () => console.error("MCP storage unavailable")))
  return {
    origin,
    resource: origin + "/api/mcp",
    apiUrl,
    key: Buffer.from(key, "hex"),
    db,
    clients,
  }
}

// Domain separation prevents a consent ticket being used as a credential or proposal.
export function seal(c: McpConfig, purpose: string, value: unknown) {
  const nonce = randomBytes(12)
  const cipher = createCipheriv("aes-256-gcm", c.key, nonce)
  cipher.setAAD(Buffer.from(c.resource + "|" + purpose))
  const bytes = Buffer.concat([
    cipher.update(JSON.stringify(value)),
    cipher.final(),
  ])
  return Buffer.concat([nonce, cipher.getAuthTag(), bytes]).toString(
    "base64url"
  )
}
export function unseal<T>(c: McpConfig, purpose: string, text: string): T {
  const data = Buffer.from(text, "base64url")
  if (data.toString("base64url") !== text) throw new Error("Invalid envelope")
  const decipher = createDecipheriv("aes-256-gcm", c.key, data.subarray(0, 12))
  decipher.setAAD(Buffer.from(c.resource + "|" + purpose))
  decipher.setAuthTag(data.subarray(12, 28))
  return JSON.parse(
    Buffer.concat([
      decipher.update(data.subarray(28)),
      decipher.final(),
    ]).toString()
  )
}
export function challenge(c: McpConfig) {
  return Response.json(
    { error: "invalid_token" },
    {
      status: 401,
      headers: {
        ...headers,
        "WWW-Authenticate": `Bearer resource_metadata="${c.origin}/.well-known/oauth-protected-resource/api/mcp", scope="${scope}"`,
      },
    }
  )
}
export type Grant = {
  id: string
  client: string
  actor: string
  workspace: string
  credential: string
  offline: boolean
}
export function binding(
  row: Pick<Grant, "id" | "client" | "actor" | "workspace">
) {
  return ["staff", row.id, row.client, row.actor, row.workspace].join(":")
}
export async function live(c: McpConfig, row: Grant): Promise<Delegation> {
  if (!c.clients.has(row.client)) throw new VoiceError("Access expired", 401)
  await requireAssistantAdmission(row.workspace)
  const token = unseal<string>(c, binding(row), row.credential)
  const staff = await verifyLogin({
    apiUrl: c.apiUrl,
    token,
    workspaceId: row.workspace,
    permissions: [],
  })
  if (!staff.userId || staff.userId !== row.actor)
    throw new VoiceError("Access expired", 401)
  return { ...staff, userId: staff.userId, grantId: row.id }
}
export async function authenticateMcp(
  request: Request,
  c: McpConfig
): Promise<Delegation | Response> {
  const raw = /^Bearer (sm_access_[A-Za-z0-9_-]{43})$/i.exec(
    request.headers.get("authorization") ?? ""
  )?.[1]
  if (!raw) return challenge(c)
  const {
    rows: [row],
  } = await c.db.query<Grant & { requests: number }>(
    `UPDATE sayla_mcp.grants SET
   requests=CASE WHEN window_start<=now()-interval '1 minute' THEN 1 ELSE requests+1 END,
   window_start=CASE WHEN window_start<=now()-interval '1 minute' THEN now() ELSE window_start END
   WHERE access_hash=$1 AND resource=$2 AND access_until>now() AND expires_at>now()
   RETURNING id,client,actor,workspace,credential,offline,requests`,
    [hash(raw), c.resource]
  )
  if (!row) return challenge(c)
  if (row.requests > 60)
    return Response.json(
      { error: "rate_limit" },
      { status: 429, headers: { ...headers, "Retry-After": "60" } }
    )
  try {
    return await live(c, row)
  } catch (error) {
    if (error instanceof VoiceError && [401, 403].includes(error.status)) {
      // verifyLogin also reports temporary upstream failures as 403. Deny without deleting pending work.
      if (error.status === 401)
        await c.db.query("DELETE FROM sayla_mcp.grants WHERE id=$1", [row.id])
      return challenge(c)
    }
    throw error
  }
}
