"use client"

import type { ReactNode } from "react"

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
