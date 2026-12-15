import { reserveUsage } from "@/lib/voice/usage"
import {
  requireRecentLogin,
  VoiceError,
  voiceFailure,
  voiceResponse,
} from "@/lib/voice/server"
import { assistantRequest } from "@/lib/voice/bridge"
import { authorizeVoiceSession } from "@/lib/voice/identity"
import {
  actionStatus,
  actionTransport,
  type StoredAction,
} from "@/lib/voice/actions"
import {
  canApproveByVoice,
  getOperation,
  isToolAllowed,
} from "@/lib/voice/catalog"
import { cancelReview, executeAction, verifyReview } from "@/lib/voice/workflow"
import { voiceSetting } from "@/lib/voice/settings"
import { takeFilePermit, voiceInput } from "@/lib/voice/input"
import { createHash } from "node:crypto"
import { matchesSpokenConfirmation } from "@sayla/voice/lib/confirmation"
import { requireAssistantAdmission } from "@/lib/voice/admission"
import {
  batchFailure,
  confirmBatch,
  BATCH_PREPARE_OPERATION,
} from "@/lib/voice/batches"
import { withVoiceTracing } from "@/lib/voice/tracing"
import { narrate } from "@/lib/voice/narration"
import { trackGap, type GapScope } from "@/lib/voice/gaps"
export const runtime = "nodejs"

/** Trusted UI boundary; never registered as an ElevenLabs client tool. */
export function POST(request: Request) {
  const scope: GapScope = {}
  return withVoiceTracing("genesy_assistant_confirm", () =>
    handle(request, scope).then((response) => trackGap(scope, response))
  )
}
async function handle(request: Request, scope: GapScope) {
  let releaseFile: (() => void) | undefined
  let language = "en"
  let isBatch = false
  try {
    releaseFile = takeFilePermit(request)
    const { input, files } = await voiceInput(request)
    if (input.decision !== "cancel") await requireAssistantAdmission()
    const { context, session } = await authorizeVoiceSession(
      request,
      input.workspaceId,
      input.sessionId,
      "live"
    )
    if (input.decision !== "cancel") {
      await requireAssistantAdmission(context.workspaceId)
      await reserveUsage(context, "write")
    }
    language = context.language ?? "en"
    const secret = await voiceSetting("ASSISTANT_BRIDGE_SECRET")
    if (secret.length < 32)
      throw new VoiceError("Assistant confirmation is not configured.", 503)
    const review = verifyReview(String(input.ticket ?? ""), context, secret)
    Object.assign(scope, {
      context,
      operationId: review.action.operationId,
      cancelled: input.decision === "cancel",
    })
    if (review.action.operationId === BATCH_PREPARE_OPERATION) {
      isBatch = true
      return voiceResponse(
        await confirmBatch(
          review,
          input,
          context,
          files,
          request.signal,
          async () => {
            const { context: fresh } = await authorizeVoiceSession(
              request,
              input.workspaceId,
              session.id,
              "live"
            )
            await requireAssistantAdmission(fresh.workspaceId)
            return fresh
          }
        )
      )
    }
    const stored = await assistantRequest<StoredAction>(
      context,
      "/actions/" + review.id
    )
    if (
      stored.session_id !== session.id ||
      stored.operation_id !== review.action.operationId
    )
      throw new VoiceError("Review does not match this task.", 403)
    if (!["proposed", "approved"].includes(stored.state))
      return voiceResponse(actionStatus(stored))
    if (input.decision === "cancel") {
      await assistantRequest(
        context,
        "/actions/" + review.id + "/cancel",
        "POST",
        { session_id: session.id }
      )
      await cancelReview(context, review.id)
      return voiceResponse({ status: "cancelled", actionId: review.id })
    }
    if (
      input.decision !== "approve" ||
      (input.method !== "click" && input.method !== "speech")
    )
      throw new VoiceError("Confirm the exact proposal in Office.")
    let approvalEvent: string | undefined
    if (input.method === "speech") {
      if (!canApproveByVoice(review.action))
        throw new VoiceError("Use the on-screen approval for this action.", 403)
      if (
        typeof input.eventId !== "string" ||
        !/^\d{1,20}$/.test(input.eventId) ||
        typeof input.utterance !== "string" ||
        input.locale !== context.language ||
        input.confirmationCode !== review.confirmationCode ||
        !matchesSpokenConfirmation(
          input.utterance,
          review.confirmationCode,
          language
        )
      )
        throw new VoiceError(
          "Say the exact confirmation phrase for this proposal, or use its button."
        )
      approvalEvent = createHash("sha256")
        .update(session.id + ":" + input.eventId)
        .digest("hex")
    }
    requireRecentLogin(context, review.action)
    const operation = getOperation(review.action.operationId)
    if (
      !operation ||
      operation.disposition !== "execute" ||
      !isToolAllowed(operation, context.permissions)
    )
      throw new VoiceError("This action is no longer permitted.", 403)
    const transport = await actionTransport(
      review.action,
      context,
      files,
      review.multipart?.boundary
    )
    if (
      (review.multipart || transport) &&
      JSON.stringify(transport?.reviewMetadata) !==
        JSON.stringify(review.multipart)
    )
      throw new VoiceError(
        "Attachment content changed. Prepare a new review.",
        409
      )
    if (transport)
      context.transport = {
        bytes: transport.bytes,
        contentType: transport.contentType,
      }
    await withVoiceTracing("approve", () =>
      assistantRequest(
        context,
        "/actions/" + review.id + "/approve",
        "POST",
        {
          session_id: session.id,
          ...(approvalEvent ? { approval_event_sha256: approvalEvent } : {}),
        },
        true
      )
    )
    return voiceResponse(
      narrate(
        await executeAction(review.action, context, review.id),
        "execute",
        language
      )
    )
  } catch (error) {
    return isBatch ? batchFailure(error, language) : voiceFailure(error)
  } finally {
    releaseFile?.()
  }
}