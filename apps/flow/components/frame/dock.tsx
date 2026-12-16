"use client"

import { useCallView } from "./use-call-view"

import { useEffect, useRef, useState, useSyncExternalStore } from "react"
import Link from "next/link"
import { usePathname } from "next/navigation"
import { useTranslations } from "next-intl"
import { OfficeLink } from "../office-link"
import {
  Keyboard,
  MessageSquareText,
  VolumeX,
  Mic,
  MicOff,
  Paperclip,
  ArrowUp,
} from "lucide-react"

import { Button, buttonVariants } from "@sayla/ui/components/button"
import { MicMode } from "./voice-first"
import { OrbCaption } from "./orb-caption"
import { OrbSlot } from "./orb-layer"
import { PromptEditor } from "./prompt-editor"
import { Notice, type NoticeVariant } from "@sayla/ui/components/notice"
import {
  AttachmentList,
  AttachmentPreview,
} from "@sayla/voice/components/attachments"
import { useVoice } from "@sayla/voice/components/provider"
import { VoiceUnfinished } from "@sayla/voice/components/unfinished"
import { CallTip, HoldToTalk } from "@sayla/voice/components/controls"
import { ConversationResults } from "@sayla/voice/components/conversation-results"
import { isBlankMessage } from "@sayla/voice/lib/blank"
import { ATTACHMENT_ACCEPT } from "@sayla/voice/lib/helpers"
import type { SessionPhase } from "@sayla/voice/lib/presentation"
import { Pills } from "@/components/discovery/pills" // F3
import { EndCall } from "@/components/frame/conversation"
import { TaskCapsule } from "@/components/task/capsule" // F4
import { MigrationReviewHandoff } from "@/components/product-bulk/guidance"
import { ResumePrompt } from "@/components/task/resume-prompt" // F4
import { flowStore, useFlow } from "@/lib/flow-store"
import type { Readiness } from "@/lib/readiness"
import { useReadiness } from "@/lib/use-readiness"
import { parseWake } from "@/lib/wake"

function screenSize() {
  if ((window.visualViewport?.height ?? window.innerHeight) <= 500)
    return "short"
  return window.innerWidth < 640 ? "narrow" : "wide"
}
function watchViewport(update: () => void) {
  const viewport = window.visualViewport ?? window
  viewport.addEventListener("resize", update)
  return () => viewport.removeEventListener("resize", update)
}

const look: Record<
  Readiness,
  { variant: NoticeVariant; title: string; text?: string }
> = {
  available: { variant: "success", title: "assistantAvailable" },
  off: { variant: "info", title: "assistantOff", text: "assistantOffText" },
  not_ready: {
    variant: "warning",
    title: "assistantNotReady",
    text: "assistantNotReadyText",
  },
  unknown: { variant: "error", title: "assistantUnknown" },
}

/**
 * The same place on every screen: suggestions, what needs saying, then type / attach / talk / send.
 * Typing never opens the microphone; the unsent text survives navigation.
 */
export function Dock({ phase }: { phase: SessionPhase["phase"] }) {
  const t = useTranslations()
  const voice = useVoice()
  const pathname = usePathname()
  const { calling, hidden, compact: conversing } = useCallView()
  const draft = useFlow((s) => s.draft)
  const resultOpen = useFlow((s) => s.resultOpen)
  const sheetShown = useFlow((s) => s.sheetShown)
  const immersive = useFlow((s) => s.immersive)
  const pendingFiles = useRef<File[]>([])
  useEffect(() => {
    if (!pendingFiles.current.length || voice.starting) return
    const files = pendingFiles.current
    pendingFiles.current = []
    if (voice.connected && !voice.review) voice.choose(files)
  }, [voice])
  const picker = useRef<HTMLInputElement>(null)
  const previewReturn = useRef<HTMLElement | null>(null)
  const composer = useRef<HTMLElement>(null)
  const switchByKeyboard = useRef(false)
  useEffect(() => {
    if (!switchByKeyboard.current || voice.upgrading || !voice.connected) return
    switchByKeyboard.current = false
    if (document.activeElement === document.body) composer.current?.focus()
  }, [voice.upgrading, voice.connected, voice.textOnly])
  const held = Boolean(voice.review)
  // A control turns disabled (upgrading, or held by a review) and the browser drops its focus to
  // the page: a keyboard user goes on at the review's button (K1), else in the message box (P9-4;
  // a tap never pops the phone keyboard). Held dock buttons stay focusable (aria-disabled, K4),
  // yet the review is still where a keyboard user goes next. Focus anywhere else is left alone.
  useEffect(() => {
    const active = document.activeElement as HTMLButtonElement | null
    if (!(voice.upgrading || held) || !active?.matches(":focus-visible")) return
    const heldHere = held && active.getAttribute("aria-disabled") === "true"
    if (!active.disabled && !active.closest("[inert]") && !heldHere) return
    const review = held
      ? document.querySelector<HTMLElement>(
          // P5: the card in the conversation; the capsule when the conversation is hidden.
          '[data-inline-task] #flow-review-title, [data-task-state="needs_approval"] button'
        )
      : null
    ;(review ?? composer.current)?.focus()
  }, [voice.upgrading, held])
  // End left the screen with the call: a keyboard user goes on at the mic (no phone keyboard
  // pops up), or the message box; on home (no message box) at the orb. Never at the page.
  const startVoice = useRef<HTMLButtonElement>(null)
  // A failed microphone start can also remove the focused conversation heading.
  const inSession = voice.starting || voice.connected
  const wasInSession = useRef(inSession)
  useEffect(() => {
    const dropped = document.activeElement === document.body
    if (wasInSession.current && !inSession && dropped)
      requestAnimationFrame(() => {
        if (document.activeElement !== document.body) return
        ;[
          startVoice.current?.disabled ? null : startVoice.current,
          composer.current,
          document.querySelector<HTMLElement>("[data-home-orb]"),
        ]
          .find((el) => el && el.offsetParent !== null)
          ?.focus()
      })
    wasInSession.current = inSession
  }, [inSession])
  const [previewKey, setPreviewKey] = useState<string | null>(null)
  const live = phase === "live"
  const typing = useFlow((s) => s.typingOpen)
  const voiceOnly = calling && !typing && !voice.capturePaused
  const idleHome = pathname === "/" && !resultOpen && !live && !draft
  function toggleTyping() {
    if (!typing) {
      if (voice.micMode === "open" && !voice.muted) voice.toggleMute()
      // The editor becomes visible on the next render. Don't steal focus from a later action.
      const opener = document.activeElement
      requestAnimationFrame(() => {
        if (document.activeElement === opener) composer.current?.focus()
      })
    }
    flowStore.setState({ typingOpen: !typing })
  }
  const homeDash =
    pathname === "/" &&
    !resultOpen &&
    !(
      (voice.connected || voice.starting || voice.upgrading) &&
      (immersive || voice.starting)
    )
  const { query: readiness, state } = useReadiness()

  function attach(files: File[]) {
    if (!files.length || held || voice.upgrading) return
    if (voice.connected) return voice.choose(files)
    pendingFiles.current.push(...files)
    if (!voice.starting && pendingFiles.current.length === files.length)
      void voice.start(true)
  }

  // Clears the box only if it still holds what was sent (typing during the send stays).
  const deliver = async (text: string, typed: string) => {
    if ((await voice.send(text)) && flowStore.getState().draft === typed)
      flowStore.getState().setDraft("")
  }
  // A start the dock asked for: once it settles, send what the box holds then, or nothing.
  const sendOnConnect = useRef(false)
  useEffect(() => {
    if (voice.starting || !sendOnConnect.current) return
    sendOnConnect.current = false
    if (!voice.connected) return
    const typed = flowStore.getState().draft
    const { rest } = parseWake(typed.trim())
    if (rest && !isBlankMessage(rest)) void deliver(rest, typed)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [voice.starting, voice.connected])

  // One start at a time, also across the readiness check below.
  const opening = useRef(false)

  // F3: `text` lets a suggestion send its instruction exactly as typing it + Enter would.
  const submit = async (text = draft) => {
    const parsed = parseWake(text.trim())
    const { wake } = parsed
    // Only invisible characters (zero-width marks survive trim): nothing to send (P4-1).
    const rest = isBlankMessage(parsed.rest) ? "" : parsed.rest
    const files = voice.attachments.some((file) => file.state !== "submitted")
    if (!rest && !wake && !files) return
    if (!voice.connected) {
      if (opening.current || voice.starting || voice.upgrading) {
        sendOnConnect.current = true
        return
      }
      opening.current = true
      try {
        // Readiness may still be on its way: ask for the latest answer, never a stale one.
        const ready =
          state ?? (await readiness.refetch({ cancelRefetch: false })).data
        if (ready !== "available") return
        if (!rest) flowStore.getState().setDraft("")
        // Sent from the box once connected; a start that fails sends nothing later.
        sendOnConnect.current = true
        await voice.start(true, "command")
      } finally {
        opening.current = false
      }
      return
    }
    if (!rest && !files) return flowStore.getState().setDraft("")
    void deliver(rest, text)
  }

  const size = useSyncExternalStore(watchViewport, screenSize, () => "wide")
  const compact =
    size === "short" ||
    (!voice.connected && (held || size !== "wide" || pathname !== "/"))
  const compactOrb = conversing &&
    immersive &&
    pathname === "/" &&
    !resultOpen && (
      <div
        data-composer-orb
        className="mr-auto flex min-w-9 items-center gap-2"
      >
        <OrbSlot name="compact" className="size-9" />
        <div className="min-w-0 [overflow-wrap:anywhere] [&_*]:min-w-0 [&_p]:leading-tight">
          <OrbCaption />
        </div>
      </div>
    )
  const handoff = voice.outcome?.handoff?.route
  const handoffHref = handoff ? voice.resolveHref(handoff) : ""
  return (
    <section
      aria-label={t("shell.dock")}
      data-voice-first={idleHome || voiceOnly || undefined}
      // Short screens (phone landscape, zoomed laptop): one row, suggestions beside the field.
      // Never taller than ~45% of the visible screen (P4-2): what sits above the field scrolls in
      // the dock's own pane; the field and Send always stay in view.
      className="@container flex max-h-[calc(var(--flow-vh,100dvh)*0.45)] min-w-0 shrink-0 flex-col gap-1 rounded-2xl glass-strong p-2 [&_[data-flow-pane]_li_p]:min-w-0 [&_[data-flow-pane]_li_p]:truncate [&_[data-flow-pane]>ul]:shrink-0 [@media(max-height:500px)]:flex-row [@media(max-height:500px)]:flex-wrap [@media(max-height:500px)]:items-center [@media(max-height:500px)]:p-2 [@media(max-height:500px)]:[&>*]:basis-full [@media(max-height:500px)]:[&>[data-flow-pane]]:flex-[2_1_0] [@media(max-height:500px)]:[&>[data-flow-pane]]:basis-0 [@media(max-height:500px)]:[&>form]:flex-[4_1_0] [@media(max-height:500px)]:[&>form]:basis-0"
    >
      <div
        data-flow-pane="dock"
        style={
          size === "short" && sheetShown ? { maxHeight: "3rem" } : undefined
        }
        className="relative flex max-h-[calc(var(--flow-vh,100dvh)*0.45-5rem)] min-h-0 min-w-0 shrink flex-col gap-2 overflow-y-auto overscroll-y-contain [@media(max-height:500px)]:max-h-[calc(var(--flow-vh,100dvh)*0.45-1rem)]"
      >
        <div className="flex min-w-0 shrink-0 items-center gap-1 empty:hidden">
          {calling && compactOrb}
          {calling && voice.speaking && (
            <CallTip>
              <Button
                type="button"
                variant="outline"
                size="icon"
                className="size-11 rounded-full"
                aria-label={t("voice.stopSpeaking")}
                onClick={voice.stopSpeaking}
              >
                <VolumeX aria-hidden />
              </Button>
            </CallTip>
          )}
          <div
            className={
              held ? "hidden" : "flex min-w-0 flex-1 items-center gap-1"
            }
          >
            <ConversationResults
              menuLabel={t("scenes.stockEdit.more")}
              rows={idleHome ? [] : voice.messages}
              completedRequestId={hidden ? null : voice.completedRequestId}
              reportOpen={voice.reportOpen}
              onReportOpenChange={voice.setReportOpen}
            />
            {/* F3: dynamic suggestions; an instruction starts a text conversation, never the mic. */}
            <div className={draft.trim() ? "hidden" : "min-w-0 flex-1"}>
              <Pills
                disabled={Boolean(voice.review)}
                ask={(text) => {
                  // On home the request and its answer show in the full conversation.
                  if (homeDash) flowStore.setState({ immersive: true })
                  // Typing hides the suggestion row. Keep keyboard focus in the editor.
                  if (
                    document.activeElement?.matches("[data-pill]:focus-visible")
                  )
                    composer.current?.focus()
                  flowStore.getState().setDraft(text)
                  void submit(text)
                }}
              />
            </div>
          </div>
        </div>
        {state && state !== "available" && !live ? (
          <Notice
            variant={look[state].variant}
            title={t(`flow.${look[state].title}`)}
            action={
              state === "unknown" || state === "not_ready" ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={readiness.isFetching}
                  onClick={() => void readiness.refetch()}
                >
                  {t("flow.retry")}
                </Button>
              ) : null
            }
          >
            {look[state].text ? t(`flow.${look[state].text}`) : null}
          </Notice>
        ) : null}
        {/* P9-4: always mounted, so a screen reader hears when a review arrives. A live region,
            not a second role="status": the dock's status line stays the one status. */}
        <p aria-live="polite" className="sr-only">
          {voice.review
            ? t("shell.reviewReady", { summary: voice.review.summary })
            : ""}
        </p>
        {phase === "ended" ? (
          <p role="status" className="sr-only">
            {t("shell.ended")}{" "}
            {voice.unfinished || voice.recoveredTasks.length
              ? t("shell.preserved")
              : null}
          </p>
        ) : null}
        <VoiceUnfinished />
        {/* F4: the active task (review, run, receipt) on home; scenes show it in the scene bar. */}
        {pathname === "/" && !resultOpen ? <TaskCapsule /> : null}
        <ResumePrompt
          idle={!(voice.connected || voice.starting || voice.upgrading)}
        />{" "}
        {/* F4; P5-1: also after a reload, never while starting */}
        {handoffHref.startsWith("/imports/products/") ? (
          <MigrationReviewHandoff href={handoffHref} />
        ) : handoffHref.startsWith("/") ? (
          <Notice variant="info" title={t("flow.chat.reviewInFlow")}>
            <Link
              href={handoffHref}
              prefetch={false}
              className={buttonVariants({ className: "mt-2 min-h-11" })}
            >
              {t("flow.chat.continueInFlow")}
            </Link>
          </Notice>
        ) : handoff ? (
          <Notice variant="info" title={t("flow.chat.secureTitle")}>
            {handoffHref ? (
              <>
                <OfficeLink
                  href={handoffHref}
                  className={buttonVariants({ className: "mt-2 min-h-11" })}
                />
                <p className="mt-2 text-xs">{t("flow.chat.officeSignIn")}</p>
              </>
            ) : (
              t("flow.chat.officeNotLinked")
            )}
          </Notice>
        ) : null}
        {voice.error ? (
          <p role="alert" className="text-sm text-destructive">
            {voice.error}
          </p>
        ) : null}
        {voice.connected ? (
          <AttachmentList
            onPreview={(file, opener) => {
              previewReturn.current = opener
              setPreviewKey(file.key)
            }}
          />
        ) : null}
      </div>
      <form
        data-inline-editor={compact || undefined}
        style={idleHome ? { display: "none" } : undefined}
        data-voice-only={voiceOnly || undefined}
        data-held={held || undefined}
        className={`relative flex min-w-0 shrink-0 rounded-xl border-input bg-input/30 focus-within:border-ring focus-within:ring-1 focus-within:ring-ring ${compact ? "items-center" : "flex-col border p-1"}`}
        onPasteCapture={(event) => {
          if (!event.clipboardData.files.length) return
          event.preventDefault()
          event.stopPropagation()
          attach(Array.from(event.clipboardData.files))
        }}
        onDragOverCapture={(event) => {
          if (event.dataTransfer.types.includes("Files")) event.preventDefault()
        }}
        onDropCapture={(event) => {
          if (!event.dataTransfer.files.length) return
          event.preventDefault()
          event.stopPropagation()
          attach(Array.from(event.dataTransfer.files))
        }}
        onSubmit={(e) => {
          e.preventDefault()
          if (!held) {
            if (homeDash && voice.connected)
              flowStore.setState({ immersive: true })
            void submit()
          }
        }}
      >
        <PromptEditor
          inline={compact}
          fieldRef={composer}
          draft={draft}
          change={(value) => {
            flowStore.getState().setDraft(value)
            if (voice.connected) voice.activity()
          }}
        />
        {calling && voice.connected && !voice.textOnly && (
          <p data-mic-status role="status" className="text-center text-xs text-muted-foreground">
            {t(voice.capturePaused ? "voice.activity.capturePaused"
              : voice.muted ? voice.micMode === "hold" ? "voice.holdToTalk" : "voice.activity.muted"
              : voice.speaking ? "voice.activity.speaking" : "voice.activity.listening")}
          </p>
        )}
        <div data-composer-actions className="flex min-w-0 items-center gap-1">
          <input
            ref={picker}
            type="file"
            multiple
            accept={ATTACHMENT_ACCEPT}
            aria-label={t("voice.chooseFiles")}
            hidden
            onChange={(e) => {
              attach(Array.from(e.target.files ?? []))
              e.target.value = ""
            }}
          />
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={t(
              voice.connected ? "voice.addFiles" : "design.startWithFiles"
            )}
            disabled={
              !voice.connected && (state !== "available" || voice.starting)
            }
            aria-disabled={held || undefined}
            className={`min-h-11 min-w-11 ${held ? "opacity-50" : ""}`}
            onClick={() => {
              if (!held) picker.current?.click()
            }}
          >
            <Paperclip aria-hidden />
          </Button>
          <div
            data-call-tools
            className={`flex min-w-0 flex-1 items-center justify-end gap-1 ${compact || voiceOnly ? "" : "pl-12"}`}
          >
            {!calling && compactOrb}
            {calling && voice.connected && !voice.textOnly && (
              <ComposerVoice
                hidden={hidden}
                homeDash={homeDash}
                typing={typing}
                toggleTyping={toggleTyping}
              />
            )}
            <EndCall />
          </div>
          {!live ? (
            <Button
              ref={startVoice}
              type="button"
              variant="outline"
              size="icon"
              className="min-h-11 min-w-11 aria-disabled:opacity-50"
              aria-label={t("voice.start")}
              aria-disabled={held || undefined}
              disabled={state !== "available"}
              onClick={() => {
                if (!held) void voice.start(false)
              }}
            >
              <Mic aria-hidden />
            </Button>
          ) : voice.connected && voice.textOnly ? (
            <Button
              type="button"
              variant="outline"
              size="icon"
              className="min-h-11 min-w-11 aria-disabled:opacity-50"
              aria-label={t("shell.switchVoice")}
              // Held while a line is sent or a review waits, yet focusable: a send that starts
              // while it has focus (a held line, sent when the answer lands) must not drop it.
              aria-disabled={voice.busy || held || undefined}
              disabled={voice.upgrading}
              onClick={(event) => {
                if (voice.busy || held) return
                switchByKeyboard.current = event.detail === 0
                // An upgrade keeps the open editor, selection and unsent text.
                flowStore.setState({ typingOpen: true, transcriptOpen: true })
                void voice.upgrade()
              }}
            >
              <Mic aria-hidden />
            </Button>
          ) : null}
          <Button
            type="submit"
            size="icon"
            className="min-h-11 min-w-11 aria-disabled:opacity-50"
            aria-label={t("voice.send")}
            // Unknown readiness still sends (Enter included); the start checks it first.
            // While a review waits it stays focusable (aria-disabled): disabling it would drop
            // the person's focus to <body> the moment the review arrives.
            aria-disabled={held || undefined}
            disabled={!live && !!state && state !== "available"}
          >
            <ArrowUp aria-hidden />
          </Button>
        </div>
      </form>
      <AttachmentPreview
        previewKey={previewKey}
        onClose={() => setPreviewKey(null)}
        finalFocus={previewReturn}
      />
    </section>
  )
}

function ComposerVoice({
  typing,
  toggleTyping,
  hidden,
  homeDash,
}: {
  typing: boolean
  toggleTyping: () => void
  hidden: boolean
  homeDash: boolean
}) {
  const voice = useVoice()
  const t = useTranslations()
  const listening =
    !voice.muted && !voice.capturePaused && !voice.speaking && !voice.busy
  const micLabel = t(
    voice.capturePaused
      ? "voice.resumeVoice"
      : voice.muted
        ? "voice.unmute"
        : "voice.mute"
  )
  return (
    <>
      {!voice.review && !voice.capturePaused && (
        <CallTip>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            className="col-start-1 size-11 rounded-full aria-expanded:bg-accent"
            aria-label={t(typing ? "shell.hideTyping" : "shell.type")}
            aria-expanded={typing}
            onClick={toggleTyping}
          >
            <Keyboard aria-hidden />
          </Button>
        </CallTip>
      )}
      <MicMode />
      <div data-mic className="relative grid place-items-center">
        {listening && (
          <span aria-hidden className="sf-mic-wave sf-wave">
            <i />
            <i />
            <i />
            <i />
            <i />
            <i />
          </span>
        )}
        {voice.micMode === "hold" && !voice.capturePaused ? (
          <HoldToTalk iconOnly />
        ) : (
          <CallTip>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="size-11"
              aria-label={micLabel}
              onClick={voice.toggleMute}
            >
              {voice.muted || voice.capturePaused ? (
                <MicOff aria-hidden />
              ) : (
                <Mic aria-hidden />
              )}
            </Button>
          </CallTip>
        )}
      </div>
      {!voice.review && (
        <CallTip>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            className="col-start-4 size-11 rounded-full aria-expanded:bg-accent"
            aria-label={t("voice.transcript")}
            aria-expanded={!hidden}
            onClick={() =>
              flowStore.setState((state) => ({
                transcriptOpen: hidden,
                immersive: homeDash ? true : state.immersive,
                taskAsked: state.taskAsked + (hidden ? 1 : 0),
              }))
            }
          >
            <MessageSquareText aria-hidden />
          </Button>
        </CallTip>
      )}
    </>
  )
}
