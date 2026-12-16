"use client"

import { useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@sayla/ui/components/dropdown-menu"
import { Button } from "@sayla/ui/components/button"
import { dockAsk, usePills, type Pill } from "@/lib/pills"

const EXIT_MS = 150

/**
 * "Suggested for you" (or "Here's what you can do next"). Keys are capability ids, so pills that
 * stay keep their place; new ones fade in, removed ones fade out. The row keeps its height, so
 * the composer below never jumps; overflow actions move into a menu.
 */
export function Pills({
  ask,
  disabled,
}: {
  /** Sends an instruction through the dock, as typing it and pressing Enter would. */
  ask: (text: string) => void
  /** While an action waits for approval nothing here can cancel it by accident. */
  disabled?: boolean
}) {
  const t = useTranslations("discovery")
  const { next, pills: ranked } = usePills(ask)
  const pills = ranked.slice(0, 3)
  useEffect(() => {
    dockAsk.setState({ ask })
    return () => dockAsk.setState({ ask: undefined })
  }, [ask])
  const row = useRef<HTMLUListElement>(null)
  const [leaving, setLeaving] = useState<Pill[]>([])
  const previous = useRef<Pill[]>(pills)

  const ids = pills.map((p) => p.id).join()
  const [fit, setFit] = useState(3)
  const more = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    const list = row.current
    const trigger = more.current
    if (!list || !trigger) return
    // Keep the real buttons measurable when outside the row, including after a locale change.
    const buttons = Array.from(
      list.querySelectorAll<HTMLElement>("[data-pill]")
    )
    const observer = new ResizeObserver(() => {
      const gap = parseFloat(getComputedStyle(list).columnGap)
      const width = list.clientWidth
      let used = 0
      let count = 0
      for (const button of buttons) {
        const next = used + button.offsetWidth + (count ? gap : 0)
        if (
          next + (count < buttons.length - 1 ? trigger.offsetWidth + gap : 0) >
          width
        )
          break
        used = next
        count++
      }
      if (buttons.slice(count).includes(document.activeElement as HTMLElement))
        requestAnimationFrame(() => trigger.focus())
      setFit(count)
    })
    for (const el of [list, trigger, ...buttons]) observer.observe(el)
    return () => observer.disconnect()
  }, [ids])
  useEffect(() => {
    const gone = previous.current.filter(
      (p) => !pills.some((q) => q.id === p.id)
    )
    previous.current = pills
    // The focused pill leaving: focus goes to the composer, never to the page body.
    const focused = row.current?.contains(document.activeElement)
      ? document.activeElement?.getAttribute("data-pill")
      : null
    if (focused && gone.some((p) => p.id === focused))
      row.current
        ?.closest("section")
        ?.querySelector<HTMLElement>("[data-flow-composer]")
        ?.focus()
    // A focused pill that stays may move in the re-ranked row: the sideways row keeps its scroll,
    // so bring it back into view (200% zoom, seed 796778807).
    else if (focused)
      (document.activeElement as HTMLElement).scrollIntoView({
        block: "nearest",
        inline: "nearest",
      })
    if (!gone.length) return
    setLeaving(gone)
    const timer = setTimeout(() => setLeaving([]), EXIT_MS)
    return () => clearTimeout(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids])

  // The row is drawn from the first paint, empty until suggestions arrive, so the dock never
  // grows under the page as they load (SW8).
  const none = !pills.length && !leaving.length
  return (
    <div
      data-pills
      inert={disabled}
      aria-hidden={none || undefined}
      className="flex min-w-0 flex-col gap-1"
    >
      <p id="flow-pills-title" className="sr-only" aria-live="polite">
        {none ? null : t(next ? "next" : "suggested")}
      </p>
      <ul
        ref={row}
        aria-labelledby="flow-pills-title"
        // A single row keeps suggestions from displacing the composer.
        className="relative flex h-11 min-w-0 gap-2 overflow-hidden"
      >
        {pills.map((pill, index) => (
          <li
            key={pill.id}
            inert={index >= fit}
            style={
              index >= fit
                ? { position: "absolute", visibility: "hidden" }
                : undefined
            }
            className="shrink-0 animate-in duration-200 fade-in slide-in-from-bottom-1 motion-reduce:animate-none"
          >
            <Button
              variant="outline"
              data-pill={pill.id}
              aria-label={pill.label}
              className="min-h-11 rounded-full px-3 text-sm"
              onClick={pill.run}
            >
              {pill.label}
            </Button>
          </li>
        ))}
        <li
          inert={fit >= pills.length}
          className="shrink-0"
          style={
            fit >= pills.length
              ? { position: "absolute", visibility: "hidden" }
              : undefined
          }
        >
          <DropdownMenu>
            <DropdownMenuTrigger
              ref={more}
              render={
                <Button
                  type="button"
                  variant="outline"
                  className="min-h-11 rounded-full px-3"
                />
              }
            >
              {t("moreSuggestions")}
            </DropdownMenuTrigger>
            {fit < pills.length && !disabled && (
              <DropdownMenuContent align="end">
                {pills.slice(fit).map((pill) => (
                  <DropdownMenuItem
                    key={pill.id}
                    className="min-h-11"
                    onClick={pill.run}
                  >
                    {pill.label}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            )}
          </DropdownMenu>
        </li>
        {leaving.map((pill) => (
          <li
            key={`leaving-${pill.id}`}
            aria-hidden
            inert
            className="absolute shrink-0 animate-out duration-150 fill-mode-forwards fade-out motion-reduce:hidden"
          >
            <Button
              variant="outline"
              tabIndex={-1}
              className="min-h-11 rounded-full"
            >
              {pill.label}
            </Button>
          </li>
        ))}
      </ul>
    </div>
  )
}
