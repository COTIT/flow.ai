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
import {
  callMcpTool,
  isOrderDraft,
  type OrderDraft,
  McpToolError,
} from "./tools"

type Proposal = { draft: OrderDraft; preview: unknown }
export async function callWithReview(
  ctx: VoiceContext,
  name: string,
  args: unknown,
  c: McpConfig
) {
  const result = await callMcpTool(ctx, name, args)
  if (name !== "prepare_order_draft") return result
  if (
    !("grantId" in ctx) ||
    typeof ctx.grantId !== "string" ||
    !isOrderDraft(result.draft) ||
    !Array.isArray(result.preview)
  )
    throw new McpToolError("Cannot prepare a review.")
  const ticket = opaque(),
    id = hash(ticket)
  const payload = seal(c, "review:" + ctx.grantId + ":" + id, {
    draft: result.draft,
    preview: result.preview,
  })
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
      "Ask the signed-in employee to review in Sayla Office within 10 minutes. No order has been saved.",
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
  if (!isOrderDraft(data.draft)) return failure()
  if (command !== "decline") {
    await live(c, row)
    // Recheck permission and the exact names, quantities and indicative prices shown to the human.
    const current = await callMcpTool(ctx, "prepare_order_draft", data.draft)
    if (JSON.stringify(data.preview) !== JSON.stringify(current.preview))
      return failure("changed", 409)
    if (command === "view")
      return Response.json(
        { client: c.clients.get(row.client)!.label, preview: data.preview },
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
    return Response.json({ status: "declined" }, { headers })
  // Only the human's Office session can reach this fixed draft operation. Never retry an uncertain write.
  let status = "uncertain"
  try {
    const response = await fetch(
      ctx.apiUrl + "/workspace/" + ctx.workspaceId + "/orders",
      {
        method: "POST",
        headers: {
          Authorization: "Bearer " + ctx.token,
          "Content-Type": "application/json",
          "Idempotency-Key": "mcp-" + id,
        },
        body: JSON.stringify(data.draft),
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
  return Response.json({ status }, { headers })
}
