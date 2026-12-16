import { randomUUID } from "node:crypto"

// Fake Office voice server for Flow's conversation specs (tests/flow/chat-*.spec.ts). Flow's
// built proxy forwards /api/voice/* here (VOICE_UPSTREAM_URL is the mock origin), so these
// answers prove the real browser -> Flow -> "Office" path. Specs override single answers with
// page.route when a scenario needs it. Everything here is simulated: no ElevenLabs, no Office.

export const FLOW_SIGNED_URL =
  "wss://api.elevenlabs.io/v1/convai/conversation?conversation_signature=flow-e2e"
export const FLOW_ORDER = "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b"

const orders = {
  status: "completed",
  data: {},
  view: {
    kind: "records",
    resource: "orders",
    total: 7,
    href: "/orders",
    rows: [
      {
        id: FLOW_ORDER,
        label: "ORD-0042",
        detail: "Neema Shop",
        status: "open",
        money: { minor: 125050, decimals: 2, currency: "USD" },
        stock: null,
        href: `/orders/${FLOW_ORDER}`,
      },
    ],
  },
}

const sales = {
  status: "completed",
  data: {},
  view: {
    kind: "sales",
    from: "2026-11-09T00:00:00+03:00",
    to: "2026-11-10T00:00:00+03:00",
    source: "till",
    rows: [
      {
        currency: "TZS",
        decimals: 0,
        gross: 1250000,
        net: null,
        vat: null,
        refunded: 0,
        orders: 42,
      },
    ],
  },
}

const review = () => ({
  status: "requires_confirmation",
  data: { actionId: "0193f6b0-1c2d-7e3f-8a9b-aaaaaaaaaaaa" },
  review: {
    ticket: "flow-review-ticket",
    summary: "Create order for Neema Shop",
    confirmationCode: "135790",
    confirmationPhrase: "Confirm action 135790",
    target: "Current workspace",
    details: { reference: "Flow e2e order", customer: "Neema Shop" },
    expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
  },
})

/**
 * A storefront design review as Office proposes it: Rust's facts (field before → after) under
 * `current`, the exact request body under `changes`. A heading "Raced" makes the approval meet a
 * draft that moved (409 at dispatch).
 */
const designReview = (operationId, body) => {
  const heading = body?.changes?.find((change) => change.heading)?.heading
  const kind = operationId.replace("storefront_design_", "")
  const rows =
    kind === "restore"
      ? [{ field: "theme", label: null, before: "neutral", after: "forest" }]
      : [
          { field: "theme", label: null, before: "forest", after: "neutral" },
          {
            field: "heading",
            label: "Fresh from our growers",
            before: "Fresh from our growers",
            after: heading ?? "Fresh this week",
          },
        ]
  return {
    status: "requires_confirmation",
    data: { actionId: "0193f6b0-1c2d-7e3f-8a9b-bbbbbbbbbbbb" },
    review: {
      ticket: heading === "Raced" ? "flow-design-raced" : `flow-design-${kind}`,
      // As Office builds it (apps/office/lib/voice/actions.ts): the operation travels with the review.
      operationId,
      method: "POST",
      summary: `Storefront design ${kind}`,
      confirmationCode: "246802",
      confirmationPhrase: "Confirm action 246802",
      target: "Current workspace",
      details: {
        ...(kind === "publish"
          ? { warnings: ["This replaces the design customers see."] }
          : {}),
        current: { changes: rows },
        changes: body,
      },
      expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
    },
  }
}

const page = (name, href) => ({
  status: "completed",
  data: { page: name },
  links: [{ label: name, href }],
  narration: name,
})

const secure = {
  status: "handoff",
  message: "This needs the secure form.",
  handoff: {
    route: "/voice/secure?operation=app_keys_create",
    operationId: "app_keys_create",
  },
}

/** Answers one Flow voice request, or returns false so the caller carries on. */
export async function flowVoice(req, res, path, send, readJson) {
  if (!path.startsWith("/api/voice/")) return false
  const route = path.slice("/api/voice/".length)
  if (route === "session" && req.method === "POST") {
    const body = await readJson(req)
    if (body.command === "dropped")
      return (send(res, 200, { status: "recorded" }), true)
    if (body.command === "heartbeat")
      return (send(res, 200, { status: "active" }), true)
    return (
      send(res, 200, {
        sessionId: "flow-session",
        conversationId: "flow-conversation",
        signedUrl: FLOW_SIGNED_URL,
        ...(body.history === true
          ? {
              history: {
                conversationId: body.logicalConversationId ?? randomUUID(),
                sourceId: randomUUID(),
                userId: "u1",
                context: "{}",
                revision: 0,
                coverage: "provisional",
              },
            }
          : {}),
      }),
      true
    )
  }
  // Generic call specs need transport acknowledgements; history.spec.ts owns archive scenarios.
  if (route === "history" && req.method === "POST") {
    const body = await readJson(req)
    const empty = { cursor: null, has_more: false }
    if (body.command === "events")
      return (send(res, 200, { status: "saved" }), true)
    if (body.command === "list")
      return (send(res, 200, { conversations: [], ...empty }), true)
    if (body.command === "messages")
      return (
        send(res, 200, {
          messages: [],
          revision: body.revision ?? 0,
          ...empty,
          through_sequence: 0,
          gaps: [],
        }),
        true
      )
    if (body.command === "get" || body.command === "new")
      return (
        send(res, 200, {
          conversation: {
            id: body.logicalConversationId ?? randomUUID(),
            title: "",
            state: "active",
            revision: 0,
            coverage: "provisional",
            last_activity_at: "2026-11-13T08:00:00Z",
            expires_at: "2027-01-01T08:00:00Z",
          },
          sources: [],
        }),
        true
      )
    if (body.command === "end" || body.command === "delete")
      return (
        send(res, 200, {
          status: body.command === "end" ? "ended" : "deleted",
        }),
        true
      )
    return (send(res, 400, { message: "Unknown e2e history command." }), true)
  }
  if (route === "tools" && req.method === "POST") {
    const body = await readJson(req).catch(() => ({}))
    if (body.command !== "execute")
      return (send(res, 200, { status: "completed", data: [] }), true)
    const answer =
      body.operationId === "tax_profiles_create"
        ? {status:"handoff", handoff:{route:"/settings/taxes",operationId:"tax_profiles_create"}}
        : body.operationId === "orders_list"
        ? orders
        : body.operationId === "orders_sales_summary"
          ? sales
          : body.operationId === "orders_create"
            ? review()
            : body.operationId === "office_page_open"
              ? body.arguments?.page === "storefront"
                ? page("Storefront design", "/settings/storefront")
                : body.arguments?.page === "overview"
                  ? page("Overview", "/")
                  : page("Orders", "/orders")
              : body.operationId === "app_keys_create"
                ? secure
                : /^storefront_design_(edit|restore|publish)$/.test(
                      body.operationId
                    )
                  ? designReview(body.operationId, body.arguments?.body)
                  : { status: "failed", message: "Unknown e2e operation." }
    return (send(res, 200, answer), true)
  }
  if (route === "confirm" && req.method === "POST") {
    const body = await readJson(req)
    return (
      send(
        res,
        200,
        body.decision === "approve" && body.ticket === "flow-design-raced"
          ? {
              status: "failed",
              message:
                "The design changed. Reload before saving or publishing.",
            }
          : body.decision === "approve" &&
              String(body.ticket).startsWith("flow-design-")
            ? {
                status: "completed",
                // As Office answers: the assistant action id is the audit reference.
                actionId: "0193f6b0-1c2d-7e3f-8a9b-bbbbbbbbbbbb",
                message: "Saved as a new draft.",
                links: [
                  { label: "Storefront design", href: "/settings/storefront" },
                ],
              }
            : body.decision === "approve"
              ? {
                  status: "completed",
                  // As Office's confirm answers (actions.ts): the operation that ran.
                  operationId: "orders_create",
                  actionId: "0193f6b0-1c2d-7e3f-8a9b-aaaaaaaaaaaa",
                  message: "Order created.",
                  links: [{ label: "ORD-0043", href: `/orders/${FLOW_ORDER}` }],
                }
              : {
                  status: "cancelled",
                  actionId: "0193f6b0-1c2d-7e3f-8a9b-aaaaaaaaaaaa",
                  message: "Nothing was changed.",
                }
      ),
      true
    )
  }
  if (route === "attachments" && req.method === "POST") {
    req.resume()
    return (
      send(res, 200, {
        id: "flow-file-1",
        fileId: "provider-file-1",
        status: "uploaded",
      }),
      true
    )
  }
  if (route === "attachments" && req.method === "DELETE")
    return (send(res, 200, { status: "deleted" }), true)
  return false
}
