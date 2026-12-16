"use client"

import { useCallView } from "./use-call-view"

import { useEffect, useRef } from "react"
import { useTranslations } from "next-intl"

import { ListChecks } from "lucide-react"
import { Button } from "@sayla/ui/components/button"
import { currentAnswer } from "@/lib/current-answer"
import { flowStore } from "@/lib/flow-store"
import { PaneLog, TaskPane } from "./conversation"
import { useVoice } from "@sayla/voice/components/provider"
import { TranscriptRows } from "@sayla/voice/components/transcript"
import { VoiceWaves } from "./voice-first"
import { OrbSlot } from "./orb-layer"
import { OrbCaption } from "./orb-caption"

/** The transcript and active task share the space above the persistent composer. */
export function Immersive() {
  const t = useTranslations()
  const voice = useVoice()
  const heading = useRef<HTMLHeadingElement>(null)
  // Opened from the orb: the orb becomes a picture here, so focus moves into the conversation.
  // Likewise when the control that brought us here is gone (a review cancelled, P9-1).
  useEffect(() => {
    const active = document.activeElement
    // The shell may have already focused the scroller while this route loaded.
    if (
      active === document.body ||
      active?.matches("[data-flow-content]") ||
      active?.closest("[data-orb]")
    )
      heading.current?.focus()
  }, [])
  // Switching to voice by keyboard: its button turns disabled (or goes) while upgrading, and the
  // browser would drop focus to the page (P9-4).
  useEffect(() => {
    const active = document.activeElement as HTMLButtonElement | null
    if (voice.upgrading && (active === document.body || active?.disabled))
      heading.current?.focus()
  }, [voice.upgrading])
  const { hidden, compact: conversing } = useCallView()
  // A new request clears the previous subtitle. Keep both speakers in the full transcript.
  const latest = hidden
    ? [...voice.messages].reverse().find(
        (row) => row.role === "agent" || row.role === "user"
      )
    : undefined
  const { result: newest, links } = currentAnswer(hidden ? voice.messages : [])
  return (
    <section
      aria-labelledby="flow-conversation-title"
      data-conversing={conversing || hidden || undefined}
      data-call-view={hidden || undefined}
      className={`flex flex-col ${conversing ? "h-full min-h-0 gap-2" : hidden ? "min-h-full items-center justify-center gap-4 py-4" : "items-center gap-4 py-4"}`}
    >
      <h1
        ref={heading}
        id="flow-conversation-title"
        tabIndex={-1}
        className="sr-only"
      >
        {t("shell.conversation")}
      </h1>
      {!conversing && (
        <div className="flex w-full shrink-0 flex-col items-center gap-4" data-voice-answer>
          <div className="sf-voice-hero mb-2">
            <VoiceWaves />
            <OrbSlot
              name="immersive"
              className="size-[clamp(4rem,21dvh,9rem)]"
            />
          </div>
          {(!hidden || (!voice.error && (voice.outcome?.status !== "completed" || voice.busy || voice.thinking))) && (
            <OrbCaption />
          )}
          {hidden && (
            <div
              className="sf-voice-latest"
              aria-live="polite"
              aria-atomic="true"
            >
              {latest?.role === "agent" && <TranscriptRows rows={[latest]} />}
            </div>
          )}
          {links.length > 0 && (
            <div className="flex w-full flex-wrap justify-center gap-2">
              <TranscriptRows rows={links} />
            </div>
          )}
          {newest && (
            <Button
              type="button"
              variant="outline"
              className="min-h-11 shrink-0 rounded-full px-4"
              onClick={() =>
                flowStore.setState({ resultOpen: true, resultFocus: newest.id })
              }
            >
              <ListChecks aria-hidden />
              {newest.views?.length === 1 && newest.views[0]?.kind === "records"
                ? t("shell.viewList")
                : t("shell.viewResults", { count: newest.views?.length ?? 1 })}
            </Button>
          )}
        </div>
      )}
      {!voice.review && !hidden ? <PaneLog pane="chat" /> : null}
      <TaskPane active={!!voice.review} pane="chat-task" />
    </section>
  )
}
