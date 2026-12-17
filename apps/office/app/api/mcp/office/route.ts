import { authorizeVoice } from "@/lib/voice/server"
import { readBounded } from "@/lib/voice/bridge"
import { requireAssistantAdmission } from "@/lib/voice/admission"
import { headers } from "@/lib/mcp/auth"
import { configured, consent, failure } from "@/lib/mcp/oauth"
import { review } from "@/lib/mcp/review"
import { McpToolError } from "@/lib/mcp/tools"

// Deliberately disjoint from MCP bearer authentication and the tool registry.
export function POST(req: Request) {
  return configured(async (c) => {
    if (
      req.headers.get("origin") !== c.origin ||
      !/^Bearer browser\.office\.[a-f0-9]{64}$/.test(
        req.headers.get("authorization") ?? ""
      ) ||
      req.headers.get("content-type") !== "application/json"
    )
      return failure("access_denied", 403)
    let input
    try {
      input = JSON.parse(
        new TextDecoder().decode(await readBounded(req.body, 16384, 5000))
      )
    } catch {
      return failure()
    }
    if (
      !input ||
      typeof input.workspaceId !== "string" ||
      typeof input.command !== "string" ||
      typeof input.ticket !== "string"
    )
      return failure()
    const { workspaceId, command, ticket, mode } = input
    await requireAssistantAdmission(workspaceId)
    const ctx = await authorizeVoice(req, workspaceId)
    if (!ctx.userId) return failure("access_denied", 403)
    if (mode === "connect") return consent(c, ctx, ticket, command)
    if (mode === "review") {
      try {
        return await review(c, ctx, ticket, command)
      } catch (e) {
        if (e instanceof McpToolError) return failure("unavailable", 403)
        throw e
      }
    }
    if (mode === "manage") {
      const params = [ctx.userId, workspaceId, c.resource]
      if (command === "disconnect") {
        await c.db.query(
          "DELETE FROM sayla_mcp.grants WHERE actor=$1 AND workspace=$2 AND resource=$3",
          params
        )
        return Response.json({ status: "disconnected" }, { headers })
      }
      if (command === "view") {
        const { rows } = await c.db.query<{ client: string }>(
          "SELECT DISTINCT client FROM sayla_mcp.grants WHERE actor=$1 AND workspace=$2 AND resource=$3 AND expires_at>now() AND access_hash IS NOT NULL",
          params
        )
        return Response.json(
          {
            clients: rows
              .map((r) => c.clients.get(r.client)?.label)
              .filter(Boolean),
          },
          { headers }
        )
      }
    }
    return failure()
  })
}
