"use client"

import {
  useCallback,
  useLayoutEffect,
  useRef,
  useSyncExternalStore,
} from "react"

import type { SessionPhase } from "@sayla/voice/lib/presentation"
import { Dock } from "./dock"

/**
 * ONE dock for the whole signed-in app. It is drawn once, in a layer over the frame, and placed
 * over whichever slot the layout shows (the bottom row, the rail, the phone sheet). It never
 * remounts or moves in the DOM, so focus, the draft, an IME composition and a pending send all
 * survive every layout change. The slot reserves the dock's measured height.
 */
let inline: HTMLElement | null = null
export function InlineDock() {
  return (
    <div
      data-inline-slot
      aria-hidden
      className="w-full shrink-0"
      style={{ height: "var(--flow-dock-h)" }}
      ref={useCallback((el: HTMLDivElement | null) => {
        inline = el
        listeners.forEach((l) => l())
      }, [])}
    />
  )
}
let current: HTMLElement | null = null
const listeners = new Set<() => void>()
const subscribe = (l: () => void) => {
  listeners.add(l)
  return () => listeners.delete(l)
}
const setCurrent = (el: HTMLElement | null) => {
  current = el
  listeners.forEach((l) => l())
}

/** Where the dock shows; only one is mounted at a time. */
export function DockSlot({ className = "" }: { className?: string }) {
  return (
    <div
      data-dock-slot
      aria-hidden
      style={{ height: "var(--flow-dock-h)" }}
      className={`w-full min-w-0 shrink-0 ${className}`}
      ref={useCallback((el: HTMLDivElement) => {
        setCurrent(el)
        return () => {
          if (current === el) setCurrent(null)
        }
      }, [])}
    />
  )
}

export function DockLayer({ phase }: { phase: SessionPhase["phase"] }) {
  const layer = useRef<HTMLDivElement>(null)
  const shown = useRef(false)
  const measured = useRef(-1)
  const slot = useSyncExternalStore(
    subscribe,
    () => inline ?? current,
    () => null
  )
  useLayoutEffect(() => {
    const box = layer.current
    const frame = box?.offsetParent as HTMLElement | null
    // Between two slots (one unmounts, the next mounts) it keeps its last place: hiding it,
    // even for a frame, would drop the person's focus.
    if (!box || !frame || !slot) return
    const scroll = slot.closest<HTMLElement>("[data-flow-scroll]")
    let raf = 0
    const later = () => {
      cancelAnimationFrame(raf)
      raf = requestAnimationFrame(place)
    }
    function place() {
      if (!box || !frame || !slot) return
      const visible = scroll?.getBoundingClientRect()
      // The floating composer cannot scroll itself into view when the keyboard opens.
      if (scroll && visible && box.contains(document.activeElement)) {
        const field = box
          .querySelector("[data-flow-composer]")
          ?.getBoundingClientRect()
        if (
          field &&
          window.visualViewport &&
          window.visualViewport.height < innerHeight
        ) {
          const top =
            slot.getBoundingClientRect().top +
            field.top -
            box.getBoundingClientRect().top
          scroll.scrollTop += Math.max(
            0,
            top + field.height - visible.bottom + 6
          )
        }
      }
      const to = slot.getBoundingClientRect()
      const from = frame.getBoundingClientRect()
      box.style.left = `${to.left - from.left}px`
      // Anchored by its bottom edge (every slot sits at the bottom of its pane): a dock that
      // grows or a row that settles never leaves it hanging past the screen.
      box.style.bottom = `${from.bottom - to.bottom}px`
      box.style.width = `${to.width}px`
      box.style.clipPath = visible
        ? `inset(${Math.max(0, visible.top - to.top)}px -14px ${Math.max(0, to.bottom - visible.bottom)}px -14px)`
        : ""
      const height = box.offsetHeight
      frame.style.setProperty("--flow-dock-h", `${height}px`)
      // First load: it appears once its height has settled (two equal measures), so the page
      // never shifts under a growing dock (SW8). After that it is never hidden again.
      if (!shown.current) {
        if (height === measured.current) {
          shown.current = true
          box.style.visibility = "visible"
        } else {
          measured.current = height
          later()
        }
      }
    }
    place()
    const watch = new ResizeObserver(later)
    watch.observe(slot)
    if (scroll) {
      scroll.addEventListener("scroll", place, { passive: true })
      watch.observe(scroll)
      if (slot.parentElement) watch.observe(slot.parentElement)
    }
    watch.observe(frame)
    watch.observe(box)
    window.visualViewport?.addEventListener("resize", later)
    // A rotation or window resize re-places it at once, never a frame late (INT-2).
    window.addEventListener("resize", place)
    return () => {
      cancelAnimationFrame(raf)
      scroll?.removeEventListener("scroll", place)
      watch.disconnect()
      window.visualViewport?.removeEventListener("resize", later)
      window.removeEventListener("resize", place)
    }
  }, [slot])
  return (
    <div
      ref={layer}
      data-inline={slot?.hasAttribute("data-inline-slot") || undefined}
      onFocusCapture={() => {
        if (!slot?.hasAttribute("data-inline-slot")) return
        const view = slot.closest("[data-flow-scroll]")?.getBoundingClientRect()
        const box = slot.getBoundingClientRect()
        if (view && (box.top < view.top || box.bottom > view.bottom))
          slot.scrollIntoView({ block: "nearest" })
      }}
      data-dock-layer
      style={{ visibility: "hidden" }}
      className="absolute z-[36] min-w-0"
    >
      <Dock phase={phase} />
    </div>
  )
}
