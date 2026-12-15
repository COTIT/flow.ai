"use client"

import { useCallView } from "./use-call-view"

import { Fragment, useEffect, useRef } from "react"
import { useTranslations } from "next-intl"

import { Button } from "@sayla/ui/components/button"
import { PaneLog, TaskPane } from "./conversation"
import { VoiceControls } from "@sayla/voice/components/controls"
import { useVoice } from "@sayla/voice/components/provider"
import { flowStore } from "@/lib/flow-store"
import { OrbSlot } from "./orb-layer"
import { OrbCaption } from "./orb-caption"

/** Home while talking: the orb (large until there is content, then compact aside), what is said, and the conversation's own controls. */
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
  const back = (
    <Button
      variant="ghost"
      className="min-h-11 shrink-0"
      onClick={() => flowStore.setState({ immersive: false })}
    >
      {t("shell.backHome")}
    </Button>
  )
  return (
    <section
      aria-labelledby="flow-conversation-title"
      data-conversing={conversing || hidden || undefined}
      data-call-view={hidden || undefined}
      className={`flex flex-col ${conversing ? "h-full min-h-0 gap-2" : hidden ? "min-h-full items-center justify-center gap-4 py-4" : "items-center gap-4 py-4"}`}
    >
      {/* The heading stays above the scrolling transcript while conversing, so focus on it stays in view
          as the page follows the newest line; before that this wrapper draws no box. */}
      <div
        data-conversation-header={conversing || undefined}
        className={
          conversing
            ? "flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 rounded-2xl glass-strong px-3 py-2"
            : "contents"
        }
      >
        <h1
          ref={heading}
          id="flow-conversation-title"
          tabIndex={-1}
          className="sr-only"
        >
          {t("shell.conversation")}
        </h1>
        {conversing ? (
          <Fragment key="conversing">
            <OrbSlot name="compact" className="size-12" />
            {/* The state words keep at least 8rem (ellipsis past that); the controls wrap to the
                next line on narrow bars rather than squeeze them (P10-8). */}
            <div className="min-w-32 flex-[1_1_8rem] text-left [&_*]:min-w-0 [&_*]:truncate [&>*]:justify-start [&>*]:text-left">
              <OrbCaption />
            </div>
            <div className="ml-auto flex shrink-0 flex-wrap items-center gap-2">
              <VoiceControls />
            </div>
            <span className="shrink-0 max-md:hidden">{back}</span>
          </Fragment>
        ) : (
          <Fragment key="starting">
            <OrbSlot
              name="immersive"
              className="size-[clamp(6rem,30dvh,16rem)]"
            />
            <OrbCaption />
            <VoiceControls />
          </Fragment>
        )}
      </div>
      {!voice.review && !hidden ? <PaneLog pane="chat" /> : null}
      <TaskPane active={!!voice.review} pane="chat-task" />
      <div className={conversing ? "self-center md:hidden" : "self-center"}>
        {back}
      </div>
    </section>
  )
}
