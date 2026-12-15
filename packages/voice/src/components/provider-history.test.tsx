// @vitest-environment jsdom
import { act, useEffect, type ReactNode } from "react"
import type { useConversation } from "@elevenlabs/react"
import type { HistoryEvent } from "../lib/history"
import { createRoot, type Root } from "react-dom/client"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import {
  SaylaVoiceProvider,
  useVoice,
  type VoiceContextValue,
} from "./provider"

type SdkOptions = NonNullable<Parameters<typeof useConversation>[0]>
type WireBody = {
  operationId?: string
  history?: boolean
  logicalConversationId?: string
  command?: string
  events: HistoryEvent[]
}

const login = vi.hoisted(() => ({
  workspaceId: "w1" as string | null,
  token: "t1" as string | null,
  signOut: vi.fn(),
}))

const sdk = vi.hoisted(() => ({
  sessions: [] as SdkOptions[],
  hook: {} as SdkOptions,
  startSession: vi.fn(),
  endSession: vi.fn(),
  sendUserMessage: vi.fn(),
  setMuted: vi.fn(),
  changeInputDevice: vi.fn(async () => {}),
  sendContextualUpdate: vi.fn(),
  sendUserActivity: vi.fn(),
}))
vi.mock("@elevenlabs/react", () => ({
  ConversationProvider: ({ children }: { children: ReactNode }) => children,
  useRawConversation: () => ({ endSession: async () => {} }),
  useConversation: (options: SdkOptions) => {
    sdk.hook = options
    return {
      ...sdk,
      status: "connected",
      isSpeaking: false,
      isMuted: false,
      getInputVolume: () => 0,
      getOutputVolume: () => 0,
    }
  },
}))
vi.mock("next-intl", () => ({
  useLocale: () => "en",
  useTranslations: () =>
    Object.assign((key: string) => key, { has: () => false }),
}))
vi.mock("@tanstack/react-query", () => ({
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}))
vi.mock("@sayla/api-client/auth", () => ({
  useSession: (pick: (s: typeof login) => unknown) => pick(login),
}))
vi.mock("@sayla/api-client/session", () => ({
  sessionStore: { getState: () => login },
}))

let voice: VoiceContextValue
let root: Root
let host: HTMLDivElement
let calls: { path: string; body: WireBody }[]
let failEvents = false
let failDelete = false
let issueReview = false
let queuedWrite: Promise<void> | null = null
let sessionNumber = 0
let historyReply: Promise<Response> | null = null
let attachmentReply: Promise<Response> | null = null
function Probe() {
  const value = useVoice()
  useEffect(() => {
    voice = value
  }, [value])
  return null
}
async function mount(historyEnabled = true, onUnauthorized?: () => void) {
  host = document.createElement("div")
  document.body.append(host)
  root = createRoot(host)
  await act(async () =>
    root.render(
      <SaylaVoiceProvider
        historyEnabled={historyEnabled}
        onUnauthorized={onUnauthorized}
      >
        <Probe />
      </SaylaVoiceProvider>
    )
  )
}
async function start(onlyText = true) {
  await act(async () => voice.start(onlyText))
  const options = { ...sdk.hook, ...sdk.sessions.at(-1)! }
  await act(async () => options.onConnect!({ conversationId: "transport-1" }))
  return options
}
let denyHeartbeat = false
beforeEach(() => {
  denyHeartbeat = false
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true)
  calls = []
  failEvents = false
  failDelete = false
  issueReview = false
  queuedWrite = null
  sessionNumber = 0
  historyReply = null
  attachmentReply = null
  login.token = "t1"
  login.workspaceId = "w1"
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: undefined,
  })
  sdk.sessions = []
  vi.clearAllMocks()
  sdk.endSession.mockImplementation(() =>
    sdk.sessions.at(-1)?.onStatusChange?.({ status: "disconnected" })
  )
  sdk.startSession.mockImplementation((options: SdkOptions) => {
    const hook = sdk.hook
    // ElevenLabs composes hook callbacks with per-start callbacks.
    sdk.sessions.push({
      ...options,
      onConnect: (event) => {
        hook.onConnect?.(event)
        options.onConnect?.(event)
      },
      onMessage: (event) => {
        hook.onMessage?.(event)
        options.onMessage?.(event)
      },
      onAgentResponseCorrection: (event) => {
        hook.onAgentResponseCorrection?.(event)
        options.onAgentResponseCorrection?.(event)
      },
    })
  })
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init: RequestInit) => {
      const body: WireBody =
        typeof init.body === "string" ? JSON.parse(init.body) : {}
      const path = String(url).split("/").at(-1)!
      calls.push({ path, body })
      if (denyHeartbeat && body.command === "heartbeat")
        return Response.json({ message: "Unavailable" }, { status: 404 })
      if (path === "session" && init.method !== "DELETE" && !body.command) {
        sessionNumber++
        return Response.json({
          signedUrl: "wss://test",
          sessionId: `execution-${sessionNumber}`,
          conversationId: "transport-1",
          ...(body.history
            ? {
                history: {
                  conversationId: body.logicalConversationId ?? "logical-1",
                  sourceId: `source-${sessionNumber}`,
                  userId: "user-1",
                  context: '{"summary":"previous"}',
                  revision: 3,
                  coverage: "provisional",
                },
              }
            : {}),
        })
      }
      if (path === "attachments" && attachmentReply) return attachmentReply
      if (path === "history" && body.command === "delete")
        return Response.json(
          { status: failDelete ? "failed" : "deleted" },
          { status: failDelete ? 503 : 200 }
        )
      if (path === "history" && body.command === "events") {
        if (historyReply) return historyReply
        if (body.events[0]?.status === "queued" && queuedWrite)
          await queuedWrite
        return Response.json(
          { status: failEvents ? "failed" : "saved" },
          { status: failEvents ? 503 : 200 }
        )
      }
      if (path === "tools" && body.operationId === "orders_sales_summary")
        return Response.json({ status: "completed" })
      if (path === "tools" && body.command === "execute" && issueReview)
        return Response.json({
          status: "requires_confirmation",
          data: { actionId: "action-1" },
          review: {
            ticket: "ticket-1",
            summary: "Create order",
            confirmationCode: "123456",
            confirmationPhrase: "Approve 123456",
            details: {},
            expiresAt: new Date(Date.now() + 600000).toISOString(),
          },
        })
      if (path === "history" && body.command === "get")
        return Response.json({
          conversation: {
            id: body.logicalConversationId,
            state: "active",
            revision: 3,
          },
          sources: [],
        })
      if (path === "history" && body.command === "messages")
        return Response.json({
          messages: [
            {
              id: "archived",
              source_id: "old",
              key: "old:user:1",
              ordinal: 1,
              role: "user",
              text: "Approve 123456",
              status: "queued",
              modality: "text",
              provenance: "client",
            },
          ],
          revision: 3,
          cursor: null,
          has_more: false,
          through_sequence: 1,
          gaps: [],
        })
      return Response.json({ status: "saved", data: [] })
    })
  )
})
afterEach(async () => {
  if (root) await act(async () => root.unmount())
  host?.remove()
  vi.unstubAllGlobals()
  sessionStorage.clear()
  vi.useRealTimers()
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    value: "visible",
  })
})

async function pendingUnauthorized(
  kind: "history" | "attachments",
  onUnauthorized?: () => void
) {
  let resolve!: (response: Response) => void
  const reply = new Promise<Response>((done) => {
    resolve = done
  })
  if (kind === "history") historyReply = reply
  else attachmentReply = reply
  await mount(true, onUnauthorized)
  const options = await start()
  let sent = Promise.resolve(true)
  await act(async () => {
    if (kind === "history")
      options.onMessage!({
        source: "user",
        role: "user",
        message: "pending history",
        event_id: 1,
      })
    else {
      vi.stubGlobal(
        "URL",
        class extends URL {
          static createObjectURL() {
            return "blob:attachment"
          }
          static revokeObjectURL() {}
        }
      )
      voice.choose([new File(["photo"], "photo.png", { type: "image/png" })])
      sent = voice.send("pending upload")
    }
    await Promise.resolve()
  })
  expect(calls.some((call) => call.path === kind)).toBe(true)
  return async () => {
    await act(async () => {
      resolve(Response.json({ message: "expired" }, { status: 401 }))
      await sent
      await new Promise((done) => setTimeout(done, 0))
    })
  }
}

describe("provider unauthorized identity ownership", () => {
  it.each([
    ["history", "token"],
    ["attachments", "token"],
    ["history", "workspaceId"],
    ["attachments", "workspaceId"],
  ] as const)(
    "ignores stale %s 401 after %s changes before React teardown",
    async (kind, field) => {
      const unauthorized = vi.fn()
      const finish = await pendingUnauthorized(kind, unauthorized)
      login[field] = "fresh-identity"
      await finish()
      expect(unauthorized).not.toHaveBeenCalled()
      expect(login[field]).toBe("fresh-identity")
    }
  )
  it.each(["history", "attachments"] as const)(
    "ignores unmounted %s 401 after fresh provider mounts",
    async (kind) => {
      const unauthorized = vi.fn()
      const finish = await pendingUnauthorized(kind, unauthorized)
      await act(async () => root.unmount())
      host.remove()
      login.token = "fresh-token"
      login.workspaceId = "fresh-workspace"
      await mount(true, unauthorized)
      await finish()
      expect(unauthorized).not.toHaveBeenCalled()
      expect(login.token).toBe("fresh-token")
    }
  )
  it.each(["history", "attachments"] as const)(
    "ignores unmounted %s 401 even if replacement keeps same identity",
    async (kind) => {
      const unauthorized = vi.fn()
      const finish = await pendingUnauthorized(kind, unauthorized)
      await act(async () => root.unmount())
      host.remove()
      await mount(true, unauthorized)
      await finish()
      expect(unauthorized).not.toHaveBeenCalled()
    }
  )
  it.each(["history", "attachments"] as const)(
    "expires current identity for live %s 401 through injected host callback",
    async (kind) => {
      const unauthorized = vi.fn()
      const finish = await pendingUnauthorized(kind, unauthorized)
      await finish()
      expect(unauthorized).toHaveBeenCalledOnce()
    }
  )
  it("uses default expiry handler for current session", async () => {
    const finish = await pendingUnauthorized("history")
    await finish()
    expect(login.signOut).toHaveBeenCalledWith("expired")
  })
})

describe("opt-in provider continuity", () => {
  it("leaves Office history disabled while supplying published prompt placeholder", async () => {
    await mount(false)
    await act(async () => voice.start(true))
    expect(calls.find((c) => c.path === "session")?.body).not.toHaveProperty(
      "history"
    )
    expect(sdk.sessions[0]?.dynamicVariables).toEqual({
      flow_history_context: "{}",
    })
    expect(calls.some((c) => c.path === "history")).toBe(false)
  })
  it("gates input until issued identity and initial context are installed", async () => {
    await mount()
    await act(async () => voice.start(true))
    expect(voice.connected).toBe(false)
    expect(await voice.send("early")).toBe(false)
    expect(sdk.sessions[0]?.dynamicVariables).toEqual({
      flow_history_context: '{"summary":"previous"}',
    })
    await act(async () =>
      sdk.sessions[0]!.onConnect!({ conversationId: "transport-1" })
    )
    expect(voice.connected).toBe(true)
    expect(voice.logicalConversationId).toBe("logical-1")
  })
  it("keeps draft on durable save failure and records sent uncertainty before clearing", async () => {
    await mount()
    await start()
    failEvents = true
    let sent = false
    await act(async () => {
      sent = await voice.send("first")
    })
    expect(sent).toBe(false)
    expect(sdk.sendUserMessage).not.toHaveBeenCalled()
    failEvents = false
    await act(async () => {
      sent = await voice.send("first")
    })
    expect(sent).toBe(true)
    expect(sdk.sendUserMessage).toHaveBeenCalledWith("first")
    expect(
      calls
        .filter((c) => c.path === "history" && c.body.command === "events")
        .at(-1)?.body.events[0]
    ).toMatchObject({
      text: "first",
      status: "sent_unconfirmed",
      modality: "text",
    })
  })
  it("shows a failed send and keeps the draft retryable if the transport rejects it", async () => {
    await mount()
    await start()
    sdk.sendUserMessage.mockImplementationOnce(() => { throw new Error("Disconnected") })
    await act(async () => { expect(await voice.send("Sales")).toBe(false) })
    expect(voice.messages.find((row) => row.text === "Sales")?.delivery).toBe("failed")
    expect(calls.filter((c) => c.body.command === "events").at(-1)?.body.events[0]?.status).toBe("failed")
  })
  it("timestamps sends and associates a provider echo with the original message only", async () => {
    await mount()
    const options = await start()
    await act(async () => { await voice.send("Sales") })
    const sent = voice.messages.find((row) => row.text === "Sales")!
    expect(sent.createdAt).toBeTruthy()
    expect(sent.delivery).toBe("sent_unconfirmed")
    await act(async () => options.onMessage!({
      role: "agent", source: "ai", event_id: 21, message: "Welcome",
    }))
    expect(voice.messages.find((row) => row.id === sent.id)?.delivery).toBe("sent_unconfirmed")
    await act(async () => options.onMessage!({
      role: "user", source: "user", event_id: 22, message: "Sales",
    }))
    expect(voice.messages.filter((row) => row.text === "Sales")).toEqual([
      expect.objectContaining({ id: sent.id, delivery: "read", createdAt: sent.createdAt }),
    ])
  })
  it("hydrates archived approval text without starting SDK or replaying input", async () => {
    await mount()
    await act(async () => voice.restoreConversation("logical-older"))
    expect(voice.logicalConversationId).toBe("logical-older")
    expect(voice.messages[0]).toMatchObject({
      text: "Approve 123456",
      historical: true,
      delivery: "queued",
    })
    expect(sdk.startSession).not.toHaveBeenCalled()
    expect(sdk.sendUserMessage).not.toHaveBeenCalled()
  })
  it("continues same logical conversation with an empty greeting and ignores stale events", async () => {
    await mount()
    const old = await start()
    await act(async () =>
      old.onMessage!({
        source: "user",
        role: "user",
        message: "live",
        event_id: 1,
      })
    )
    await act(async () => voice.end())
    expect(voice.logicalConversationId).toBe("logical-1")
    expect(voice.messages.some((m) => m.text === "live")).toBe(true)
    await act(async () => voice.continueConversation("logical-1", true))
    expect(sdk.sessions.at(-1)?.overrides?.agent?.firstMessage).toBe("")
    await act(async () =>
      sdk.sessions.at(-1)!.onConnect!({ conversationId: "transport-1" })
    )
    await act(async () =>
      old.onMessage!({
        source: "user",
        role: "user",
        message: "stale",
        event_id: 2,
      })
    )
    expect(voice.messages.some((m) => m.text === "stale")).toBe(false)
    expect(sdk.sendUserMessage).not.toHaveBeenCalled()
  })
  it("keeps healthy capture resume on same SDK session and serializes microphone ownership", async () => {
    await mount()
    const held = new Set<string>()
    const request = vi.fn(
      async (
        key: string,
        _options: unknown,
        receive: (lock: object | null) => Promise<void>
      ) => {
        if (held.has(key)) return receive(null)
        held.add(key)
        try {
          await receive({})
        } finally {
          held.delete(key)
        }
      }
    )
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: { request },
    })
    const options = await start(false)
    issueReview = true
    await act(async () => {
      await options.clientTools!.execute_genesy_tool!({
        operation_id: "orders_create",
        arguments_json: "{}",
      })
    })
    expect(voice.review?.ticket).toBe("ticket-1")
    await act(async () => voice.pauseCapture())
    expect(voice.capturePaused).toBe(true)
    await act(async () => voice.toggleMute())
    expect(voice.capturePaused).toBe(false)
    expect(voice.review?.ticket).toBe("ticket-1")
    expect(calls.some((c) => c.path === "confirm")).toBe(false)
    expect(sdk.startSession).toHaveBeenCalledTimes(1)
    expect(request).toHaveBeenCalledTimes(1)
    await act(async () => voice.end())
    expect(held.size).toBe(0)
  })
  it("keeps the agent hint local to a successful Flow read", async () => {
    await mount()
    const options = await start()
    await act(async () => { await voice.send("This week's sales") })
    await act(async () => {
      await options.clientTools!.execute_genesy_tool!({
        operation_id: "orders_sales_summary",
        arguments_json: "{}",
        next_action: "sales_trend_followup",
      })
    })
    expect(voice.outcome?.nextAction).toBe("sales_trend_followup")
    expect(JSON.stringify(calls)).not.toContain("sales_trend_followup")
  })
  it("does not request mic permission while another tab owns capture", async () => {
    await mount()
    await start()
    const getUserMedia = vi.fn(async () => ({ getTracks: () => [] }))
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: { getUserMedia },
    })
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          _name: string,
          _options: unknown,
          receive: (lock: null) => Promise<void>
        ) => receive(null),
      },
    })
    await act(async () => voice.upgrade())
    expect(getUserMedia).not.toHaveBeenCalled()
    expect(voice.connected).toBe(true)
    expect(sdk.startSession).toHaveBeenCalledTimes(1)
  })
  it("repairs lost capture on same SDK session before unmuting", async () => {
    const track = Object.assign(new EventTarget(), {
      readyState: "live",
      getSettings: () => ({ deviceId: "mic-1" }),
    })
    const media = Object.assign(new EventTarget(), {
      getUserMedia: async () => ({ getAudioTracks: () => [track] }),
    })
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: media,
    })
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          _name: string,
          _options: unknown,
          receive: (lock: object) => Promise<void>
        ) => receive({}),
      },
    })
    await mount()
    await start(false)
    await media.getUserMedia()
    await act(async () => {
      track.readyState = "ended"
      track.dispatchEvent(new Event("ended"))
    })
    expect(voice.capturePaused).toBe(true)
    await act(async () => voice.toggleMute())
    expect(sdk.changeInputDevice).toHaveBeenCalledWith({})
    expect(voice.capturePaused).toBe(false)
    expect(sdk.startSession).toHaveBeenCalledTimes(1)
  })
  it("a second mic tap while resume runs is ignored, not reported as a refusal", async () => {
    const track = Object.assign(new EventTarget(), {
      readyState: "live",
      getSettings: () => ({ deviceId: "mic-1" }),
    })
    const media = Object.assign(new EventTarget(), {
      getUserMedia: async () => ({ getAudioTracks: () => [track] }),
    })
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: media,
    })
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          _name: string,
          _options: unknown,
          receive: (lock: object) => Promise<void>
        ) => receive({}),
      },
    })
    await mount()
    await start(false)
    await media.getUserMedia()
    await act(async () => {
      track.readyState = "ended"
      track.dispatchEvent(new Event("ended"))
    })
    let finish!: () => void
    // The SDK refuses an overlapping switch, as the real one does.
    sdk.changeInputDevice
      .mockImplementationOnce(() => new Promise<void>((r) => (finish = r)))
      .mockImplementationOnce(async () => {
        throw new Error("Input device is already being set")
      })
    await act(async () => {
      voice.toggleMute()
      voice.toggleMute()
    })
    await act(async () => finish())
    expect(sdk.changeInputDevice).toHaveBeenCalledTimes(1)
    expect(voice.error).toBe("")
    expect(voice.capturePaused).toBe(false)
  })
  it("retains mic lease until SDK confirms capture teardown", async () => {
    await mount()
    let locked = false
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          _name: string,
          _options: unknown,
          receive: (lock: object | null) => Promise<void>
        ) => {
          locked = true
          try {
            await receive({})
          } finally {
            locked = false
          }
        },
      },
    })
    const options = await start(false)
    sdk.endSession.mockImplementation(() => {})
    let stopped!: Promise<void>
    await act(async () => {
      stopped = voice.end()
      await Promise.resolve()
    })
    expect(locked).toBe(true)
    await act(async () => {
      options.onStatusChange!({ status: "disconnected" })
      await stopped
    })
    expect(locked).toBe(false)
  })
  it("ends logical conversation as read-only and New creates a fresh identity", async () => {
    await mount()
    await start()
    await act(async () => voice.endConversation())
    expect(
      calls.some(
        (c) =>
          c.path === "history" &&
          c.body.command === "end" &&
          c.body.logicalConversationId === "logical-1"
      )
    ).toBe(true)
    await act(async () => voice.start(true))
    expect(sdk.startSession).toHaveBeenCalledTimes(1)
    await act(async () => voice.startNewConversation())
    expect(sdk.startSession).toHaveBeenCalledTimes(2)
    expect(
      calls.filter((c) => c.path === "session" && c.body.history).at(-1)?.body
    ).not.toHaveProperty("logicalConversationId")
  })
  it("stops active voice before deleting history and rejects old callbacks afterward", async () => {
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          _name: string,
          _options: unknown,
          receive: (lock: object) => Promise<void>
        ) => receive({}),
      },
    })
    await mount()
    const options = await start(false)
    await act(async () =>
      options.onMessage!({
        source: "user",
        role: "user",
        message: "keep until deletion",
        event_id: 1,
      })
    )
    expect(voice.messages).toHaveLength(1)
    sdk.endSession.mockImplementation(() => {})
    let deleting!: Promise<void>
    await act(async () => {
      deleting = voice.deleteConversation("logical-1")
      await Promise.resolve()
    })
    expect(
      calls.some((c) => c.path === "history" && c.body.command === "delete")
    ).toBe(false)
    expect(voice.messages).toHaveLength(1)
    await act(async () => {
      options.onStatusChange!({ status: "disconnected" })
      await deleting
    })
    expect(
      calls.filter((c) => c.path === "history" && c.body.command === "delete")
    ).toHaveLength(1)
    expect(voice.logicalConversationId).toBe(null)
    expect(voice.messages).toEqual([])
    expect(voice.connected).toBe(false)
    await act(async () => {
      options.onConnect!({ conversationId: "transport-1" })
      options.onMessage!({
        source: "user",
        role: "user",
        message: "stale after deletion",
        event_id: 2,
      })
    })
    expect(voice.messages).toEqual([])
    expect(voice.connected).toBe(false)
  })
  it("deletes another archived conversation while leaving current live session intact", async () => {
    await mount()
    await start()
    await act(async () => {
      await voice.send("live text")
    })
    const messages = voice.messages
    await act(async () => voice.deleteConversation("logical-other"))
    expect(voice.logicalConversationId).toBe("logical-1")
    expect(voice.connected).toBe(true)
    expect(voice.messages).toEqual(messages)
    expect(sdk.endSession).not.toHaveBeenCalled()
    expect(
      calls.find((c) => c.path === "history" && c.body.command === "delete")
        ?.body.logicalConversationId
    ).toBe("logical-other")
  })
  it("keeps deleted-call history and reports failure for retry after recording stops", async () => {
    await mount()
    const options = await start()
    await act(async () =>
      options.onMessage!({
        source: "user",
        role: "user",
        message: "keep on failure",
        event_id: 1,
      })
    )
    failDelete = true
    await act(async () => {
      await expect(voice.deleteConversation("logical-1")).rejects.toThrow()
    })
    expect(voice.connected).toBe(false)
    expect(voice.logicalConversationId).toBe("logical-1")
    expect(voice.messages.map((row) => row.text)).toEqual(["keep on failure"])
    expect(voice.error).not.toBe("")
    failDelete = false
    await act(async () => voice.deleteConversation("logical-1"))
    expect(voice.logicalConversationId).toBe(null)
    expect(voice.messages).toEqual([])
  })
  it("persists queued text then sends same row once after live reply", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "checking",
        event_id: 5,
      })
    )
    await act(async () => {
      expect(await voice.send("second")).toBe(true)
    })
    const queued = calls
      .filter((c) => c.path === "history" && c.body.command === "events")
      .at(-1)!
    expect(queued.body.events[0]).toMatchObject({
      text: "second",
      status: "queued",
    })
    expect(sdk.sendUserMessage).toHaveBeenCalledTimes(1)
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    expect(sdk.sendUserMessage).toHaveBeenNthCalledWith(2, "second")
    const sent = calls
      .filter((c) => c.path === "history" && c.body.command === "events")
      .at(-1)!
    expect(sent.body.events[0]).toMatchObject({
      key: queued.body.events[0]!.key,
      ordinal: queued.body.events[0]!.ordinal,
      status: "sent_unconfirmed",
    })
    expect(voice.messages.filter((m) => m.text === "second")).toHaveLength(1)
    expect(voice.messages.find((m) => m.text === "second")?.delivery).toBe(
      "sent_unconfirmed"
    )
  })
  it("drains acknowledged input even when its prior turn already ended", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "first answer",
        event_id: 1,
      })
    )
    let release!: () => void
    queuedWrite = new Promise<void>((resolve) => {
      release = resolve
    })
    let pending!: Promise<boolean>
    await act(async () => {
      pending = voice.send("second")
      await Promise.resolve()
    })
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    await act(async () => {
      release()
      expect(await pending).toBe(true)
    })
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "second",
    ])
    expect(voice.messages.find((row) => row.text === "second")?.delivery).toBe(
      "sent_unconfirmed"
    )
  })
  it("keeps newer input behind a queued save whose acknowledgement is delayed", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "first answer",
        event_id: 1,
      })
    )
    let release!: () => void
    queuedWrite = new Promise<void>((resolve) => {
      release = resolve
    })
    let second!: Promise<boolean>
    let third!: Promise<boolean>
    await act(async () => {
      second = voice.send("second")
      await Promise.resolve()
    })
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    await act(async () => {
      third = voice.send("third")
      await Promise.resolve()
    })
    await act(async () => {
      release()
      expect(await second).toBe(true)
      expect(await third).toBe(true)
    })
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "second",
    ])
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "second answer",
        event_id: 2,
      })
    )
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "second",
      "third",
    ])
    const events = calls
      .filter((c) => c.path === "history" && c.body.command === "events")
      .flatMap((c) => c.body.events)
    for (const text of ["second", "third"]) {
      const queued = events.find(
        (event) => event.text === text && event.status === "queued"
      )!
      const sent = events.find(
        (event) => event.text === text && event.status === "sent_unconfirmed"
      )!
      expect(sent.key).toBe(queued.key)
      expect(sent.ordinal).toBe(queued.ordinal)
    }
  })
  it("stops thinking when text arrives while retaining the tool-settle window", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    expect(voice.thinking).toBe(true)
    await act(async () => vi.advanceTimersByTimeAsync(1000))
    expect(voice.thinking).toBe(true)
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "first answer",
        event_id: 1,
      })
    )
    expect(voice.thinking).toBe(false)
    expect(voice.completedRequestId).toBe(null)
    await act(async () => {
      expect(await voice.send("second")).toBe(true)
    })
    expect(sdk.sendUserMessage).toHaveBeenCalledTimes(1)
    await act(async () => vi.advanceTimersByTimeAsync(1499))
    expect(sdk.sendUserMessage).toHaveBeenCalledTimes(1)
    await act(async () => vi.advanceTimersByTimeAsync(1))
    expect(sdk.sendUserMessage).toHaveBeenNthCalledWith(2, "second")
    expect(voice.thinking).toBe(true)
  })
  it.each(["end", "interrupt"])(
    "never replays accepted queued text after %s",
    async (stop) => {
      vi.useFakeTimers()
      await mount()
      const options = await start()
      await act(async () => {
        await voice.send("first")
      })
      await act(async () =>
        options.onMessage!({
          source: "ai",
          role: "agent",
          message: "first answer",
          event_id: 1,
        })
      )
      await act(async () => {
        expect(await voice.send("pending")).toBe(true)
      })
      if (stop === "end") {
        await act(async () => voice.end())
        await act(async () => voice.continueConversation("logical-1", true))
        await act(async () =>
          sdk.sessions.at(-1)!.onConnect!({ conversationId: "transport-1" })
        )
      } else await act(async () => options.onInterruption!({ event_id: 1 }))
      await act(async () => vi.advanceTimersByTimeAsync(5000))
      expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
        "first",
      ])
      expect(
        calls
          .filter((c) => c.path === "history" && c.body.command === "events")
          .flatMap((c) => c.body.events)
          .some(
            (event) => event.text === "pending" && event.status === "queued"
          )
      ).toBe(true)
    }
  )
  it.each(["end", "interrupt"])(
    "invalidates a queued acknowledgement pending during %s",
    async (stop) => {
      vi.useFakeTimers()
      await mount()
      const options = await start()
      await act(async () => {
        await voice.send("first")
      })
      await act(async () =>
        options.onMessage!({
          source: "ai",
          role: "agent",
          message: "first answer",
          event_id: 1,
        })
      )
      let release!: () => void
      queuedWrite = new Promise<void>((resolve) => {
        release = resolve
      })
      let pending!: Promise<boolean>
      await act(async () => {
        pending = voice.send("interrupted pending")
        await Promise.resolve()
      })
      let ended: Promise<void> | undefined
      if (stop === "end")
        await act(async () => {
          ended = voice.end()
        })
      else await act(async () => options.onInterruption!({ event_id: 1 }))
      await act(async () => {
        release()
        expect(await pending).toBe(false)
        await ended
      })
      await act(async () => vi.advanceTimersByTimeAsync(1500))
      expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
        "first",
      ])
      if (stop === "end") {
        await act(async () => voice.continueConversation("logical-1", true))
        await act(async () =>
          sdk.sessions.at(-1)!.onConnect!({ conversationId: "transport-1" })
        )
      }
      await act(async () => {
        expect(await voice.send("new live input")).toBe(true)
      })
      expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
        "first",
        "new live input",
      ])
    }
  )
  it("removes a failed queue save and sends the later accepted entry once", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "first answer",
        event_id: 1,
      })
    )
    let reject!: (reason: Error) => void
    queuedWrite = new Promise<void>((_, fail) => {
      reject = fail
    })
    let failed!: Promise<boolean>
    let accepted!: Promise<boolean>
    await act(async () => {
      failed = voice.send("failed save")
      await Promise.resolve()
    })
    await act(async () => {
      accepted = voice.send("accepted later")
      await Promise.resolve()
    })
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    await act(async () => {
      queuedWrite = null
      reject(new Error("save unavailable"))
      expect(await failed).toBe(false)
      expect(await accepted).toBe(true)
    })
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "accepted later",
    ])
    expect(voice.messages.some((row) => row.text === "failed save")).toBe(false)
    await act(async () => vi.advanceTimersByTimeAsync(5000))
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "accepted later",
    ])
  })
  it("defers queue draining until an in-flight send releases its guard", async () => {
    vi.useFakeTimers()
    await mount()
    const options = await start()
    await act(async () => {
      await voice.send("first")
    })
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "first answer",
        event_id: 1,
      })
    )
    await act(async () => {
      await voice.send("second")
      await voice.send("third")
    })
    sdk.sendUserMessage.mockImplementationOnce(() => {
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "second answer",
        event_id: 2,
      })
      vi.advanceTimersByTime(1500)
    })
    await act(async () => vi.advanceTimersByTimeAsync(1500))
    expect(sdk.sendUserMessage.mock.calls.map(([text]) => text)).toEqual([
      "first",
      "second",
      "third",
    ])
  })
  it("never moves a pending old-source text write into a resumed source", async () => {
    await mount()
    const options = await start()
    await act(async () =>
      options.onMessage!({
        source: "user",
        role: "user",
        message: "start",
        event_id: 1,
      })
    )
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "checking",
        event_id: 2,
      })
    )
    let release!: () => void
    queuedWrite = new Promise<void>((resolve) => {
      release = resolve
    })
    let sent!: Promise<boolean>
    await act(async () => {
      sent = voice.send("old pending")
      await Promise.resolve()
    })
    await act(async () => options.onDisconnect!({ reason: "agent" }))
    await act(async () => voice.resume())
    await act(async () =>
      sdk.sessions.at(-1)!.onConnect!({ conversationId: "transport-1" })
    )
    await act(async () => {
      release()
      await sent
    })
    expect(await sent).toBe(false)
    expect(voice.messages.some((m) => m.text === "old pending")).toBe(false)
    expect(sdk.sendUserMessage).not.toHaveBeenCalled()
  })
  it.each([true, false])(
    "keeps hidden-page review cancellation in both hosts (history=%s)",
    async (historyEnabled) => {
      await mount(historyEnabled)
      const options = await start()
      issueReview = true
      await act(async () => {
        await options.clientTools!.execute_genesy_tool!({
          operation_id: "orders_create",
          arguments_json: "{}",
        })
      })
      expect(voice.review?.ticket).toBe("ticket-1")
      await act(async () => {
        Object.defineProperty(document, "visibilityState", {
          configurable: true,
          value: "hidden",
        })
        document.dispatchEvent(new Event("visibilitychange"))
      })
      expect(voice.review).toBe(null)
      expect(
        calls.some((c) => c.path === "confirm" && c.body.command === undefined)
      ).toBe(true)
    }
  )
  it("deduplicates response resends and corrects first event under stable source response key", async () => {
    await mount()
    const options = await start()
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "before",
        event_id: 4,
        response_id: "response-4",
      })
    )
    await act(async () =>
      options.onMessage!({
        source: "ai",
        role: "agent",
        message: "before, updated",
        event_id: 5,
        response_id: "response-4",
      })
    )
    await act(async () =>
      options.onAgentResponseCorrection!({
        event_id: 4,
        original_agent_response: "before",
        corrected_agent_response: "after",
      })
    )
    const events = calls
      .filter((c) => c.path === "history" && c.body.command === "events")
      .map((c) => c.body.events[0])
    expect(events).toHaveLength(3)
    expect(new Set(events.map((event) => event?.key))).toEqual(
      new Set(["source-1:agent:response-4"])
    )
    expect(new Set(events.map((event) => event?.ordinal)).size).toBe(1)
    expect(events.at(-1)).toMatchObject({
      key: "source-1:agent:response-4",
      text: "after",
    })
    expect(events.at(-1)?.ordinal).toBe(events.at(-2)?.ordinal)
    await act(async () => options.onInterruption!({ event_id: 4 }))
    expect(
      calls
        .filter((c) => c.path === "history" && c.body.command === "events")
        .at(-1)?.body.events[0]
    ).toMatchObject({
      key: "source-1:agent:response-4",
      interrupted: true,
      text: "after",
    })
    expect(
      voice.messages.filter((m) => m.role === "agent").map((m) => m.text)
    ).toEqual(["after"])
  })
})

describe("SDK startup error context", () => {
  it("maps microphone denial from the SDK callback without exposing its raw message", async () => {
    await mount()
    await act(async () => voice.start(true))
    const options = sdk.sessions.at(-1)!
    await act(async () =>
      options.onError?.(
        "raw browser permission failure",
        new DOMException("Permission denied", "NotAllowedError")
      )
    )
    expect(voice.error).toBe("microphoneDenied")
    expect(voice.error).not.toContain("Permission denied")
  })
})

it("drops the transcript and closes a live connection on a revoked session", async () => {
  vi.useFakeTimers()
  await mount()
  await start()
  await act(async () => { await voice.send("Confidential report") })
  expect(voice.messages.length).toBeGreaterThan(0)
  denyHeartbeat = true
  await act(async () => { await vi.advanceTimersByTimeAsync(30001) })
  expect(voice.connected).toBe(false)
  expect(voice.messages).toEqual([])
  expect(voice.logicalConversationId).toBeNull()
  expect(sdk.endSession).toHaveBeenCalled()
})

describe("Flow questions", () => {
  it("only opens once for a live request and clears on spoken or typed input", async () => {
    await mount()
    const options = await start()
    const ask = () => options.clientTools!.ask_flow_questions!({
      questions_json: JSON.stringify([{ question: "Which warehouse?", resource: "warehouses" }]),
    })
    await act(async () => {
      expect(await ask()).toContain("unavailable")
      await voice.send("Review stock")
      expect(await ask()).toContain("waiting_input")
      expect(await ask()).toContain("unavailable")
    })
    expect(voice.questions?.items[0]?.question).toBe("Which warehouse?")
    await act(async () => options.onMessage!({
      role: "user", source: "user", message: "Main", event_id: 999,
    }))
    expect(voice.questions).toBeNull()
    await act(async () => {
      expect(await ask()).toContain("waiting_input")
    })
    await act(async () => { await voice.send("South") })
    expect(voice.questions).toBeNull()
    expect(sdk.sendUserMessage).toHaveBeenLastCalledWith("South")
    expect(calls.filter(({ path }) => path === "confirm")).toHaveLength(0)
  })

  it("cannot replace an approval or issue a decision", async () => {
    await mount()
    const options = await start()
    issueReview = true
    await act(async () => {
      await voice.send("Prepare a review")
      await options.clientTools!.execute_genesy_tool!({ operation_id: "orders_create", arguments_json: "{}" })
      const reply = await options.clientTools!.ask_flow_questions!({
        questions_json: JSON.stringify([{ question: "Confirm?" }]),
      })
      expect(reply).toContain("unavailable")
    })
    expect(voice.review?.ticket).toBe("ticket-1")
    expect(voice.questions).toBeNull()
    expect(calls.filter(({ path }) => path === "confirm")).toHaveLength(0)
  })
})
