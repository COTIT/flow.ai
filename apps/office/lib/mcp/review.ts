import "server-only"
import type { VoiceContext } from "@/lib/voice/server"
import {
  hash,
  headers,
  live,
  type Grant,
  opaque,
  seal,
  unseal,
  type McpConfig,
} from "./auth"
import { failure } from "./oauth"
import { callMcpTool, draftKinds, McpToolError } from "./tools"

type Proposal = {
  /** Absent on proposals stored before kinds existed; those are orders. */
  kind?: string
  draft: unknown
  preview: unknown
  customer?: unknown
}
const kindOf = (name: string) =>
  Object.hasOwn(draftKinds, name) ? draftKinds[name] : undefined
// Everything the human is shown; any drift between proposal and approval blocks the write.
const shown = (value: { preview?: unknown; customer?: unknown }) =>
  JSON.stringify([value.preview, value.customer ?? null])
export async function callWithReview(
  ctx: VoiceContext,
  name: string,
  args: unknown,
  c: McpConfig
) {
  const result = await callMcpTool(ctx, name, args)
  const kind = Object.keys(draftKinds).find((k) => draftKinds[k]!.tool === name)
  if (!kind) return result
  if (
    !("grantId" in ctx) ||
    typeof ctx.grantId !== "string" ||
    result.kind !== kind ||
    !draftKinds[kind]!.valid(result.draft) ||
    !result.preview
  )
    throw new McpToolError("Cannot prepare a review.")
  const ticket = opaque(),
    id = hash(ticket)
  const payload = seal(c, "review:" + ctx.grantId + ":" + id, {
    kind,
    draft: result.draft,
    preview: result.preview,
    customer: result.customer,
  } satisfies Proposal)
  await c.db.query("DELETE FROM sayla_mcp.proposals WHERE expires_at<now()")
  const saved = await c.db.query(
    `INSERT INTO sayla_mcp.proposals(id,grant_id,payload)
 SELECT $1,id,$2 FROM sayla_mcp.grants WHERE id=$3 AND actor=$4 AND workspace=$5 AND resource=$6 AND expires_at>now()`,
    [id, payload, ctx.grantId, ctx.userId, ctx.workspaceId, c.resource]
  )
  if (!saved.rowCount) throw new McpToolError("Reconnect Sayla.")
  return {
    ...result,
    review_url: c.origin + "/mcp?review=" + ticket,
    expires_in: 600,
    instructions:
      "Ask the signed-in employee to open review_url in Sayla Office within 10 minutes. Nothing has been saved.",
  }
}

export async function review(
  c: McpConfig,
  ctx: VoiceContext,
  ticket: string,
  command: string
) {
  if (
    !/^[A-Za-z0-9_-]{43}$/.test(ticket) ||
    !["view", "approve", "decline"].includes(command)
  )
    return failure()
  const id = hash(ticket)
  const values = [id, ctx.userId, ctx.workspaceId, c.resource]
  const match = `p.grant_id=g.id AND p.id=$1 AND g.actor=$2 AND g.workspace=$3 AND g.resource=$4
 AND g.expires_at>now() AND p.expires_at>now() AND p.decided_at IS NULL`
  const {
    rows: [row],
  } = await c.db.query<Grant & { payload: string; grant_id: string }>(
    `SELECT p.payload,p.grant_id,g.client,g.id,g.actor,g.workspace,g.credential,g.offline FROM sayla_mcp.proposals p,sayla_mcp.grants g WHERE ${match}`,
    values
  )
  if (!row || !c.clients.has(row.client)) return failure("unavailable", 404)
  const data = unseal<Proposal>(
    c,
    "review:" + row.grant_id + ":" + id,
    row.payload
  )
  const kindName = data.kind ?? "order"
  const kind = kindOf(kindName)
  if (!kind?.valid(data.draft)) return failure()
  if (command !== "decline") {
    await live(c, row)
    // Recheck permission and the exact names, quantities and indicative prices shown to the human.
    const current = await callMcpTool(ctx, kind.tool, data.draft)
    if (shown(data) !== shown(current)) return failure("changed", 409)
    if (command === "view")
      return Response.json(
        {
          client: c.clients.get(row.client)!.label,
          kind: kindName,
          preview: data.preview,
          customer: data.customer,
        },
        { headers }
      )
  }
  const claim = await c.db.query(
    `UPDATE sayla_mcp.proposals p SET decided_at=now(),outcome=$5
 FROM sayla_mcp.grants g WHERE ${match} AND p.grant_id=$6`,
    [...values, command === "decline" ? "declined" : "submitted", row.grant_id]
  )
  if (!claim.rowCount) return failure("unavailable", 409)
  if (command === "decline")
    return Response.json({ status: "declined", kind: kindName }, { headers })
  // Only the human's Office session can reach the one fixed write of this kind. Never retry an uncertain write.
  let status = "uncertain"
  try {
    const response = await fetch(
      ctx.apiUrl + "/workspace/" + ctx.workspaceId + kind.path,
      {
        method: "POST",
        headers: {
          Authorization: "Bearer " + ctx.token,
          "Content-Type": "application/json",
          "Idempotency-Key": "mcp-" + id,
        },
        body: JSON.stringify(kind.body(data.draft)),
        cache: "no-store",
        redirect: "error",
        signal: AbortSignal.timeout(15000),
      }
    )
    if (response.status === 201) status = "saved"
    else if ([400, 401, 403, 404, 422].includes(response.status))
      status = "failed"
    await response.body?.cancel()
  } catch {
    /* Keep the claim even when the response is lost. */
  }
  await c.db.query("UPDATE sayla_mcp.proposals SET outcome=$2 WHERE id=$1", [
    id,
    status,
  ])
  return Response.json({ status, kind: kindName }, { headers })
}
