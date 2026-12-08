"use client"

import type { ReactNode } from "react"
import { Mic } from "lucide-react"

/**
 * One line at the top: what waits on the person now, so they need not read the whole screen.
 * `items` null = not known yet (loading or failed): say nothing rather than a wrong "nothing".
 */
export function NeedsYou({
  lead,
  none,
  items,
  action,
}: {
  lead: string
  none: string
  items: string[] | null
  action?: ReactNode
}) {
  if (!items) return null
  return (
    <p
      role="status"
      data-testid="needs-you"
      className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm font-medium"
    >
      <span>{items.length ? `${lead} ${items.join(" · ")}` : none}</span>
      {items.length ? action : null}
    </p>
  )
}

/** The voice question for this screen. Only where the assistant really answers it. */
export function SayHint({ text }: { text: string }) {
  return (
    <p className="flex items-center gap-2 text-sm text-muted-foreground">
      <Mic aria-hidden className="size-4 shrink-0" />
      {text}
    </p>
  )
}
