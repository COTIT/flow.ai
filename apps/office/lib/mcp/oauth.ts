import "server-only"
import { readBounded } from "@/lib/voice/bridge"
import { VoiceError, type VoiceContext } from "@/lib/voice/server"
import {
  binding,
  hash,
  headers,
  live,
  mcpConfig,
  opaque,
  same,
  scope,
  seal,
  unseal,
  type Grant,
  type McpConfig,
} from "./auth"

export function failure(error = "invalid_request", status = 400) {
  return Response.json(
    { error },
    {
      status,
      headers: {
        ...headers,
        ...(status === 401
          ? { "WWW-Authenticate": 'Basic realm="Sayla"' }
          : {}),
      },
    }
  )
}
export async function configured(
  fn: (config: McpConfig) => Promise<Response> | Response
) {
  try {
    const config = await mcpConfig()
    return config ? await fn(config) : failure("not_found", 404)
  } catch (e) {
    if (e instanceof VoiceError && e.status < 500)
      return failure("access_denied", e.status)
    return failure("temporarily_unavailable", 503)
  }
}
export const resourceInfo = () =>
  configured((c) =>
    Response.json(
      {
        resource: c.resource,
        authorization_servers: [c.origin],
        bearer_methods_supported: ["header"],
        scopes_supported: [scope],
        resource_name: "Sayla Office",
      },
      { headers }
    )
  )
export const issuerInfo = () =>
  configured((c) =>
    Response.json(
      {
        issuer: c.origin,
        authorization_endpoint: c.resource + "/authorize",
        token_endpoint: c.resource + "/token",
        revocation_endpoint: c.resource + "/revoke",
        authorization_response_iss_parameter_supported: true,
        response_types_supported: ["code"],
        grant_types_supported: ["authorization_code", "refresh_token"],
        scopes_supported: [scope, "offline_access"],
        code_challenge_methods_supported: ["S256"],
        token_endpoint_auth_methods_supported: [
          "client_secret_basic",
          "client_secret_post",
        ],
        revocation_endpoint_auth_methods_supported: [
          "client_secret_basic",
          "client_secret_post",
        ],
      },
      { headers }
    )
  )
type Ticket = {
  client: string
  challenge: string
  state: string
  offline: boolean
  expires: number
}
function unique(q: URLSearchParams) {
  return new Set(q.keys()).size === q.size
}
function callback(
  c: McpConfig,
  client: string,
  state: string,
  answer: { code: string } | { error: string }
) {
  const url = new URL(c.clients.get(client)!.redirect)
  url.search = new URLSearchParams({
    ...answer,
    state,
    iss: c.origin,
  }).toString()
  return url.href
}
export function authorize(request: Request) {
  return configured((c) => {
    if (request.url.length > 8192) return failure()
    const q = new URL(request.url).searchParams
    const client = q.get("client_id") ?? "",
      match = c.clients.get(client)
    const state = q.get("state") ?? "",
      challenge = q.get("code_challenge") ?? ""
    if (
      !unique(q) ||
      !match ||
      q.get("redirect_uri") !== match.redirect ||
      !state ||
      state.length > 2048
    )
      return failure()
    const scopes = (q.get("scope") ?? scope).split(" ")
    const invalid =
      q.get("response_type") !== "code" ||
      q.get("code_challenge_method") !== "S256" ||
      !/^[A-Za-z0-9_-]{43}$/.test(challenge)
        ? "invalid_request"
        : q.get("resource") !== c.resource
          ? "invalid_target"
          : !scopes.includes(scope) ||
              scopes.some((s) => s !== scope && s !== "offline_access")
            ? "invalid_scope"
            : null
    const ticket: Ticket = {
      client,
      state,
      challenge,
      offline: scopes.includes("offline_access"),
      expires: Date.now() + 600000,
    }
    const location = invalid
      ? callback(c, client, state, { error: invalid })
      : c.origin + "/mcp?connect=" + seal(c, "connect", ticket)
    return new Response(null, {
      status: 303,
      headers: { ...headers, Location: location },
    })
  })
}
export async function consent(
  c: McpConfig,
  ctx: VoiceContext,
  ticket: string,
  command: string
) {
  let t: Ticket
  try {
    t = unseal<Ticket>(c, "connect", ticket)
  } catch {
    return failure()
  }
  const match = c.clients.get(t.client)
  if (!match || t.expires < Date.now() || !ctx.userId) return failure()
  if (command === "view")
    return Response.json(
      { client: match.label, offline: t.offline },
      { headers }
    )
  if (command === "deny")
    return Response.json(
      { location: callback(c, t.client, t.state, { error: "access_denied" }) },
      { headers }
    )
  if (command !== "allow") return failure()
  const id = hash(ticket),
    code = opaque()
  const credential = seal(
    c,
    binding({
      id,
      actor: ctx.userId,
      workspace: ctx.workspaceId,
      client: t.client,
    }),
    ctx.token
  )
  await c.db.query(
    "DELETE FROM sayla_mcp.grants WHERE expires_at<now()-interval '10 minutes'"
  )
  const inserted = await c.db.query(
    `INSERT INTO sayla_mcp.grants
 (id,client,resource,actor,workspace,credential,challenge,offline,code_hash)
 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT DO NOTHING`,
    [
      id,
      t.client,
      c.resource,
      ctx.userId,
      ctx.workspaceId,
      credential,
      t.challenge,
      t.offline,
      hash(code),
    ]
  )
  if (!inserted.rowCount) return failure("invalid_grant")
  return Response.json(
    { location: callback(c, t.client, t.state, { code }) },
    { headers }
  )
}
function credentials(req: Request, q: URLSearchParams) {
  const auth = req.headers.get("authorization")
  if (!auth) return [q.get("client_id") ?? "", q.get("client_secret") ?? ""]
  if (!/^Basic [A-Za-z0-9+/]+=*$/i.test(auth) || q.has("client_secret"))
    return ["", ""]
  const pair = Buffer.from(auth.slice(6), "base64").toString().split(":")
  if (
    pair.length !== 2 ||
    (q.has("client_id") && q.get("client_id") !== pair[0])
  )
    return ["", ""]
  return pair
}
export function exchange(req: Request, revoke = false) {
  return configured(async (c) => {
    if (
      !/^application\/x-www-form-urlencoded(?:;|$)/i.test(
        req.headers.get("content-type") ?? ""
      )
    )
      return failure()
    const q = new URLSearchParams(
      new TextDecoder().decode(await readBounded(req.body, 16384, 5000))
    )
    if (!unique(q)) return failure()
    const [client = "", secret = ""] = credentials(req, q)
    const match = c.clients.get(client)
    if (!match || !same(match.secret, secret))
      return failure("invalid_client", 401)
    if (revoke) {
      const token = q.get("token")
      if (!token) return failure()
      await c.db.query(
        "DELETE FROM sayla_mcp.grants WHERE client=$1 AND resource=$2 AND (access_hash=$3 OR refresh_hash=$3)",
        [client, c.resource, hash(token)]
      )
      return new Response(null, { headers })
    }
    const refresh = q.get("grant_type") === "refresh_token"
    if (!refresh && q.get("grant_type") !== "authorization_code")
      return failure("unsupported_grant_type")
    if (q.get("resource") !== c.resource && !(refresh && !q.has("resource")))
      return failure("invalid_target")
    const verifier = q.get("code_verifier") ?? ""
    const grant = refresh ? q.get("refresh_token") : q.get("code")
    if (
      !grant ||
      (!refresh &&
        (q.get("redirect_uri") !== match.redirect ||
          !/^[\w.~-]{43,128}$/.test(verifier)))
    )
      return failure("invalid_grant")
    const column = refresh ? "refresh_hash" : "code_hash"
    const {
      rows: [row],
    } = await c.db.query<Grant & { challenge: string }>(
      `SELECT * FROM sayla_mcp.grants WHERE ${column}=$1 AND client=$2 AND resource=$3 AND expires_at>now()`,
      [hash(grant), client, c.resource]
    )
    if (!row || (!refresh && !same(row.challenge, hash(verifier))))
      return failure("invalid_grant")
    try {
      await live(c, row)
    } catch (e) {
      if (e instanceof VoiceError && [401, 403].includes(e.status))
        return failure("invalid_grant")
      throw e
    }
    const access = "sm_access_" + opaque(),
      next = row.offline ? "sm_refresh_" + opaque() : null
    const ttl = row.offline ? 900 : 3600
    // Compare-and-swap consumes each authorization code or refresh token at most once.
    const result = await c.db.query(
      `UPDATE sayla_mcp.grants SET code_hash=NULL,access_hash=$1,refresh_hash=$2,
 expires_at=CASE WHEN code_hash IS NULL THEN expires_at WHEN offline THEN now()+interval '7 days' ELSE now()+interval '1 hour' END,
 access_until=now()+$3 * interval '1 second' WHERE id=$4 AND ${column}=$5 AND expires_at>now()
 RETURNING least($3::integer, floor(extract(epoch FROM expires_at-now()))::integer) AS ttl`,
      [hash(access), next && hash(next), ttl, row.id, hash(grant)]
    )
    if (!result.rowCount) return failure("invalid_grant")
    return Response.json(
      {
        access_token: access,
        token_type: "Bearer",
        expires_in: result.rows[0].ttl,
        scope: scope + (next ? " offline_access" : ""),
        ...(next ? { refresh_token: next } : {}),
      },
      { headers }
    )
  })
}
