"use client"

import { useCallView } from "./use-call-view"

import { useEffect, useSyncExternalStore } from "react"
import { usePreference } from "./preferences"
import { InlineDock } from "./dock-layer"
import { useTranslations } from "next-intl"
import { Mic, MessageSquare } from "lucide-react"

import { useSession } from "@sayla/api-client/auth"
import { Button } from "@sayla/ui/components/button"
import { useVoice } from "@sayla/voice/components/provider"
import { DiscoveryHint } from "@/components/discovery/hint" // F3
import { flowStore, useFlow } from "@/lib/flow-store"
import { useReadiness } from "@/lib/use-readiness"
import { AdvisorCard } from "@/components/home/advisor"
import { Noticed } from "@/components/home/noticed" // F2
import { YourFlow } from "@/components/home/your-flow" // F2
import { StudioResume } from "@/components/studio/resume" // F5
import { EndCall } from "./conversation"
import { Immersive } from "./immersive"
import { OrbCaption } from "./orb-caption"
import { OrbSlot } from "./orb-layer"
import { ApprovalScene } from "@/components/task/approval-scene" // F4

const noChange = () => () => {}

/** Set once a conversation has started on this device: the microphone note has done its job. */
const STARTED = "genesy.flow.started"
const readStarted = () => {
  try {
    return localStorage.getItem(STARTED) === "1"
  } catch {
    return false
  }
}

/**
 * Home: welcome, the orb's reserved place and its caption, then (later PRs) the discovery hint,
 * Flow noticed and Your Flow. While talking it becomes the conversation; results open as a scene.
 */
export function Home() {
  const t = useTranslations()
  const voice = useVoice()
  const workspaceId = useSession((s) => s.workspaceId)
  const { calling: voiceMode } = useCallView()
  const immersive = useFlow((s) => s.immersive)
  const resultOpen = useFlow((s) => s.resultOpen)
  const live = voice.connected || voice.starting || voice.upgrading
  const { state } = useReadiness()
  const bar = usePreference("bar").value === "bar"
  // The server renders no note; the client shows it until the first conversation (P6).
  const started = useSyncExternalStore(noChange, readStarted, () => true)
  useEffect(() => {
    if (!voice.connected) return
    try {
      localStorage.setItem(STARTED, "1")
    } catch {
      // Blocked storage: the note simply keeps showing.
    }
  }, [voice.connected])
  if (resultOpen) return <ApprovalScene /> // F4
  if (live && immersive) return <Immersive />
  const last = [...voice.messages]
    .reverse()
    .find((row) => row.role !== "result" && row.text)
  // The orb, and the words under it, do one thing: start talking, or go back to the conversation.
  const orbLabel = t(
    voice.connected ? "shell.continueConversation" : "shell.tapToTalk"
  )
  const orbAction = () =>
    voice.connected
      ? flowStore.setState({ immersive: true, resultOpen: false })
      : void voice.start(false)
  return (
    <div className="sf-home" data-bar={bar}>
      {/* The keyboard's and screen reader's orb: its place in the page, first in the content. */}
      <button
        type="button"
        data-home-orb
        aria-label={orbLabel}
        onClick={orbAction}
        className="rounded-full focus-visible:ring-4 focus-visible:ring-(--gold) focus-visible:ring-offset-4 focus-visible:ring-offset-background focus-visible:outline-none"
      >
        <OrbSlot name="ambient" className="size-[108px] sm:size-[146px]" />
        {bar && <strong>Sayla AI</strong>}
      </button>
      <h1>{t("design.help")}</h1>
      {/* The orb is the one primary action; the words under it say what a tap does. */}
      {/* The words are a second, larger target for a pointer (the orb button above is the
          keyboard's and screen reader's one). */}
      {voice.connected ? (
        <div className="flex max-w-full items-center gap-3">
          <button
            type="button"
            tabIndex={-1}
            aria-hidden
            onClick={orbAction}
            className="min-h-11 min-w-0 rounded-xl px-2 py-1 hover:bg-accent"
          >
            <span className="block text-base font-medium">
              {t("shell.continueConversation")}
            </span>
            {last && !voiceMode ? (
              <span className="block max-w-xs truncate text-sm text-muted-foreground sm:max-w-md">
                {last.text}
              </span>
            ) : null}
          </button>
          <EndCall />
        </div>
      ) : live ? (
        <OrbCaption />
      ) : (
        <div className="flex items-center gap-1 text-muted-foreground">
          <Button
            variant="ghost"
            tabIndex={-1}
            aria-hidden
            className="min-h-11 text-base font-medium"
            onClick={orbAction}
          >
            <Mic aria-hidden />
            {t("shell.tapToTalk")}
          </Button>
          {state === "available" && (
            <Button
              variant="ghost"
              size="icon"
              className="size-11"
              title={t("shell.typeInstead")}
              aria-label={t("shell.typeInstead")}
              onClick={() =>
                void voice
                  .start(true)
                  .then(() =>
                    requestAnimationFrame(() =>
                      document
                        .querySelector<HTMLElement>("[data-flow-composer]")
                        ?.focus()
                    )
                  )
              }
            >
              <MessageSquare />
            </Button>
          )}
        </div>
      )}
      {!live && <InlineDock />}
      {!live && state === "available" && !started && (
        <p className="text-xs text-muted-foreground">{t("voice.micHint")}</p>
      )}
      <Noticed />
      <AdvisorCard key={workspaceId} />
      <YourFlow />
      <StudioResume /> {/* F5 */}
      <DiscoveryHint /> {/* F3 */}
    </div>
  )
}
