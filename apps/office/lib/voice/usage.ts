import "server-only"
import { createHash } from "node:crypto"
import { checkpointPool } from "./checkpoint"
import { VoiceError, type VoiceContext } from "./server"
import { voiceSetting } from "./settings"

async function limit(name: string, fallback: number) {
  const raw = await voiceSetting(name)
  if (!raw) return fallback
  if (!/^[1-9][0-9]{0,8}$/.test(raw))
    throw new VoiceError("Assistant usage limits are misconfigured.", 503)
  return Number(raw)
}

const subject = (...parts: string[]) =>
  createHash("sha256").update(JSON.stringify(parts)).digest("hex")

/** Count verified actors, never browser-supplied identities, login tokens or transcript data. */
export async function reserveUsage(
  {
    workspaceId,
    userId,
    language,
  }: Pick<VoiceContext, "workspaceId" | "userId" | "language">,
  kind: "session" | "tool" | "write"
) {
  if (!userId)
    throw new VoiceError("Assistant membership could not be verified.", 503)
  const limits = await Promise.all([
    limit("ASSISTANT_MEMBER_PER_MINUTE", 30),
    limit("ASSISTANT_WORKSPACE_PER_MINUTE", 300),
    limit("ASSISTANT_WRITES_PER_MINUTE", 20),
    limit("ASSISTANT_DAILY_SESSIONS", 100),
    limit("ASSISTANT_MONTHLY_SESSIONS", 1500),
  ])
  const db = await checkpointPool()
  const result = await db.query<{ retry: number }>(
    "SELECT assistant_checkpoint.reserve_usage($1,$2,$3,$4,$5,$6,$7,$8) AS retry",
    [subject(workspaceId), subject(workspaceId, userId), kind, ...limits]
  )
  const retry = result.rows[0]?.retry
  if (retry === undefined || !Number.isInteger(retry) || retry < 0)
    throw new VoiceError("Assistant usage could not be verified.", 503)
  if (retry) {
    const message =
      language === "nl"
        ? `Gebruikslimiet bereikt. Probeer het over ${retry} seconden opnieuw.`
        : language === "sw"
          ? `Umefikia kikomo cha matumizi. Jaribu tena baada ya sekunde ${retry}.`
          : `Assistant usage limit reached. Try again in ${retry} seconds.`
    throw new VoiceError(message, 429, retry)
  }
}
