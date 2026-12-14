import { renderToStaticMarkup } from "react-dom/server"
import { beforeEach, describe, expect, it, vi } from "vitest"

import { SaylaVoiceProvider } from "./provider"

const seen = vi.hoisted(() => ({ options: undefined as Record<string, unknown> | undefined }))

vi.mock("@elevenlabs/react", () => ({
  ConversationProvider: ({ children }: { children: React.ReactNode }) => children,
  useRawConversation: () => null,
  useConversation: (options: Record<string, unknown>) => {
    seen.options = options
    return { status: "disconnected", isSpeaking: false, getInputVolume: () => 0, getOutputVolume: () => 0 }
  },
}))
vi.mock("next-intl", () => ({
  useTranslations: () => Object.assign((key: string) => key, { has: () => false }),
  useLocale: () => "en",
}))
vi.mock("@tanstack/react-query", () => ({ useQueryClient: () => ({}) }))
vi.mock("@sayla/api-client/auth", () => ({
  useSession: (pick: (s: { workspaceId: string; token: string }) => unknown) =>
    pick({ workspaceId: "w1", token: "t1" }),
}))

beforeEach(() => {
  seen.options = undefined
})

describe("SaylaVoiceProvider audio worklets", () => {
  it("registers a report picker tool that is unavailable without a verified session", () => {
    renderToStaticMarkup(<SaylaVoiceProvider>x</SaylaVoiceProvider>)
    const clientTools = seen.options?.clientTools as Record<string, () => string>
    expect(JSON.parse(clientTools.open_conversation_report!())).toEqual({ status: "unavailable" })
  })
  it("loads them from Office's /voice-audio by default", () => {
    renderToStaticMarkup(<SaylaVoiceProvider>x</SaylaVoiceProvider>)
    expect(seen.options).toMatchObject({
      workletPaths: {
        rawAudioProcessor: "/voice-audio/rawAudioProcessor.js",
        audioConcatProcessor: "/voice-audio/audioConcatProcessor.js",
      },
      libsampleratePath: "/voice-audio/libsamplerate.worklet.js",
    })
  })

  it("loads them from the host's audioBase when given", () => {
    renderToStaticMarkup(<SaylaVoiceProvider audioBase="/assets/voice">x</SaylaVoiceProvider>)
    expect(seen.options).toMatchObject({
      workletPaths: {
        rawAudioProcessor: "/assets/voice/rawAudioProcessor.js",
        audioConcatProcessor: "/assets/voice/audioConcatProcessor.js",
      },
      libsampleratePath: "/assets/voice/libsamplerate.worklet.js",
    })
  })
})
