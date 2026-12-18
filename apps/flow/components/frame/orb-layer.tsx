"use client"

import { useCallView } from "./use-call-view"

import { useCallback, useLayoutEffect, useRef } from "react"
import { usePathname, useRouter } from "next/navigation"
import { useTranslations } from "next-intl"

import { useVoice } from "@sayla/voice/components/provider"
import { flowStore, useFlow } from "@/lib/flow-store"
import {
  orbMode,
  slotTransform,
  springEasing,
  type OrbMode,
} from "@/lib/orb-geometry"
import { OrbVisual } from "./orb-adapter"

/** The orb is drawn at this size and scaled down into every slot (transform only). */
const BASE = 256
const MOVE_MS = 480
const EASE = springEasing()

/** A reserved place for the orb; the orb layer measures it and moves there. */
export function OrbSlot({
  name,
  className,
}: {
  name: OrbMode
  className: string
}) {
  return (
    <div
      aria-hidden
      data-orb-slot={name}
      className={`shrink-0 ${className}`}
      ref={useCallback(
        (element: HTMLDivElement) => {
          flowStore.getState().setSlot(name, element)
          return () => flowStore.getState().setSlot(name, null)
        },
        [name]
      )}
    />
  )
}

/**
 * ONE orb for the whole signed-in app.
 * It never remounts on navigation; it glides between slots with a critically damped curve.
 */
export function OrbLayer() {
  const t = useTranslations("shell")
  const router = useRouter()
  const pathname = usePathname()
  const voice = useVoice()
  const immersive = useFlow((s) => s.immersive)
  const resultOpen = useFlow((s) => s.resultOpen)
  const { compact: conversing } = useCallView()
  const sheetShown = useFlow((s) => s.sheetShown)
  const mode = orbMode({
    pathname,
    resultOpen,
    immersive,
    conversing,
    sheetShown,
  })
  // In the conversation itself the orb is only a picture of it (the controls sit beside it).
  const picture =
    pathname === "/" &&
    immersive &&
    !resultOpen &&
    (voice.connected || voice.starting || voice.upgrading)
  const slot = useFlow((s) => s.slots[mode])
  const layer = useRef<HTMLDivElement>(null)
  const orb = useRef<HTMLButtonElement>(null)
  const returnToHome = useRef(false)
  const placed = useRef<OrbMode | null>(null)
  /** Places the orb now (set while a slot is measured); focus uses it to stay in view. */
  const placeNow = useRef<() => void>(() => {})
  const live = voice.connected || voice.starting || voice.upgrading

  useLayoutEffect(() => {
    const element = orb.current
    const box = layer.current
    if (!element || !box) return
    // The ambient layer is pointer-only. Return keyboard focus to its home button.
    if (mode === "ambient" && slot) {
      const active = document.activeElement
      if (
        active === element ||
        (returnToHome.current &&
          (active === document.body || active?.matches("[data-flow-content]")))
      )
        slot.closest<HTMLElement>("[data-home-orb]")?.focus()
      returnToHome.current = false
    }
    if (!slot) {
      element.style.visibility = "hidden"
      return
    }
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches
    let moving = placed.current !== null && placed.current !== mode && !still
    placed.current = mode
    let frame = 0
    // A late callback (fonts, frame) after cleanup must not measure a detached slot.
    let dead = false
    const settle = setTimeout(() => (moving = false), MOVE_MS + 40)
    const place = () => {
      if (dead) return
      const to = slotTransform(
        slot.getBoundingClientRect(),
        box.getBoundingClientRect(),
        BASE
      )
      element.style.transition = moving
        ? `transform ${MOVE_MS}ms ${EASE}`
        : "none"
      element.style.transform = `translate(${to.x}px, ${to.y}px) scale(${to.scale})`
      element.style.visibility = "visible"
    }
    place()
    // Focus lands on the orb where it is, not mid-glide from a slot out of view.
    placeNow.current = () => {
      moving = false
      place()
    }
    const later = () => {
      if (dead) return
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(place)
    }
    const resize = new ResizeObserver(later)
    resize.observe(box)
    resize.observe(slot)
    // Wrapped subtitles and actions recenter the orb without resizing its slot.
    const answer = slot.closest("[data-voice-answer]")
    if (answer) resize.observe(answer)
    if (slot.parentElement) resize.observe(slot.parentElement)
    const scroller = slot.closest("[data-flow-scroll]")
    scroller?.addEventListener("scroll", later, { passive: true })
    // A slot can move without resizing (the phone sheet rising, the rail opening): follow any
    // pane that changes size, and any transition that ends.
    const host = box.parentElement
    host?.addEventListener("transitionend", later)
    for (const pane of Array.from(host?.children ?? []))
      if (pane !== box) resize.observe(pane)
    window.visualViewport?.addEventListener("resize", later)
    // A rotation re-places it at once, never from the old screen's coordinates (P10-9).
    window.addEventListener("resize", place)
    window.addEventListener("orientationchange", place)
    void document.fonts?.ready.then(later)
    return () => {
      dead = true
      clearTimeout(settle)
      cancelAnimationFrame(frame)
      resize.disconnect()
      scroller?.removeEventListener("scroll", later)
      host?.removeEventListener("transitionend", later)
      window.visualViewport?.removeEventListener("resize", later)
      window.removeEventListener("resize", place)
      window.removeEventListener("orientationchange", place)
    }
  }, [slot, mode])

  // Home: the orb is the one primary action, named by the words under it.
  const label =
    mode === "ambient"
      ? t(live ? "continueConversation" : "tapToTalk")
      : t("orbOpen")
  return (
    <div
      ref={layer}
      // Only the decorative composer orb sits above the dock.
      // Clipped and paint-contained: the orb can never widen the page (P10-9).
      style={{ zIndex: picture && mode === "compact" ? 37 : 20 }}
      className="pointer-events-none absolute inset-0 overflow-clip [contain:layout_paint]"
    >
      <button
        ref={orb}
        type="button"
        data-orb={mode}
        aria-label={label}
        // In the conversation the orb is only a picture; elsewhere it opens or starts it.
        // On home its place in the page is the button (first in the content, P11): this one is
        // only what a pointer taps.
        tabIndex={picture || mode === "ambient" ? -1 : 0}
        aria-hidden={picture || mode === "ambient" || undefined}
        style={{
          pointerEvents: picture ? "none" : undefined,
          width: BASE,
          height: BASE,
          visibility: "hidden",
          display: slot ? undefined : "none",
        }}
        className="pointer-events-auto absolute top-0 left-0 origin-top-left rounded-full focus-visible:ring-4 focus-visible:ring-(--gold) focus-visible:outline-none"
        // A keyboard user never lands on an orb scrolled out of view (SW1): bring its place in.
        onFocus={() => {
          const at = slot?.getBoundingClientRect()
          const view = slot
            ?.closest("[data-flow-scroll]")
            ?.getBoundingClientRect()
          if (
            slot &&
            at &&
            view &&
            (at.top < view.top || at.bottom > view.bottom)
          )
            slot.scrollIntoView({ block: "nearest" })
          // Ends a glide still under way, wherever the slot is (a scene's sits in its header,
          // outside the scroller): seed 1970105581 focused the orb mid-flight from home, off screen.
          placeNow.current()
        }}
        onClick={(event) => {
          if (picture) return
          if (mode === "ambient" && !live) {
            void voice.start(false)
            return
          }
          returnToHome.current = !live && event.detail === 0
          flowStore.setState({ immersive: live, resultOpen: false })
          if (pathname !== "/") router.push("/")
        }}
      >
        <OrbVisual />
      </button>
    </div>
  )
}
