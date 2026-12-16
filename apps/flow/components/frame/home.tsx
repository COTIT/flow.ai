"use client"

import { useCallView } from "./use-call-view"

import { useEffect, useSyncExternalStore } from "react"
import { usePreference } from "./preferences"
import { Freshness } from "../registry/data-state"
import { TTL } from "@/lib/scene-data"
import { InlineDock } from "./dock-layer"
import { useTranslations } from "next-intl"
import { AudioLines, Keyboard, History } from "lucide-react"
import Link from "next/link"
import { useUsersMe } from "@sayla/api-client/endpoints/users"
import { usePriorities } from "@/lib/use-scene-data"
import { MicMode, VoiceWaves } from "./voice-first"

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
  const ended = useFlow((s) => s.endedByUser)
  const resultOpen = useFlow((s) => s.resultOpen)
  const live = voice.connected || voice.starting || voice.upgrading
  const { state } = useReadiness()
  const bar = usePreference("bar").value === "bar"
  // The server renders no note; the client shows it until the first conversation (P6).
  const hydrated = useSyncExternalStore(noChange, () => true, () => false)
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
      <div className="sf-voice-hero">
        {!bar && <VoiceWaves />}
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
      </div>
      <Greeting />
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
        </div>
      ) : live ? (
        <OrbCaption />
      ) : (
        <>
          <div className="sf-voice-primary">
            <button
              type="button"
              onClick={orbAction}
              disabled={state !== "available"}
            >
              <AudioLines aria-hidden />
              {t("shell.talkSayla")}
            </button>
          </div>
          {state === "available" && (
            <p className="relative min-h-4 text-xs text-muted-foreground">
              <span>
                {hydrated && t(voice.micMode === "open" ? "shell.startsOpen" : "shell.startsHeld")}
              </span>
              {ended && !voice.textOnly && (
                <span aria-hidden className="sf-mic-off">{t("shell.micOff")}</span>
              )}
            </p>
          )}
          <InlineDock />
          <div className="sf-voice-start">
            {state === "available" && (
              <Button
                type="button"
                variant="ghost"
                className="min-h-11"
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
                <Keyboard aria-hidden />
                {t("shell.type")}
              </Button>
            )}
            {voice.historyEnabled && (
              <Link href="/history" aria-label={t("history.title")}>
                <History aria-hidden />
                {t("history.title")}
              </Link>
            )}
            <MicMode />
            <Freshness staleAfter={TTL.series} />
          </div>
        </>
      )}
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

function Greeting() {
  const t = useTranslations()
  const name = useUsersMe().data?.data.user.name?.trim().split(/\s+/)[0]
  const group = usePriorities().data?.data.groups.find(
    (g) => !g.snoozed && g.open_count > 0
  )
  const key = group && "scenes.noticed.kind." + group.kind.replace(".", "_")
  const hour = new Date().getHours()
  const period = hour < 12 ? "morning" : hour < 18 ? "afternoon" : "evening"
  return (
    <div className="sf-voice-greeting">
      <h1>
        {name ? t("shell.greetingName." + period, { name }) : t("design.help")}
      </h1>
      {group && key && t.has(key) ? (
        <p>{t(key, { count: group.open_count })}</p>
      ) : (
        name && <p>{t("design.help")}</p>
      )}
    </div>
  )
}
