"use client"

import * as React from "react"
import Link from "next/link"
import { useTranslations } from "next-intl"
import { Pin, PinOff } from "lucide-react"

import { cn } from "@verzo/ui/lib/utils"

import type { Item } from "./nav-items"

export type Counts = Partial<Record<NonNullable<Item["count"]>, number>>

/** Row look shared by links and group buttons: 40px on a desktop, 44px on a phone. */
export const rowClass =
  "group/link flex h-10 w-full min-w-0 items-center gap-2.5 rounded-xl px-3 text-left text-[15px] font-medium text-foreground outline-none transition-colors hover:bg-(--glass-subtle) focus-visible:ring-3 focus-visible:ring-ring aria-[current=page]:bg-primary aria-[current=page]:text-primary-foreground aria-[current=page]:shadow-[0_8px_18px_-10px_rgb(28_27_24/60%)] motion-reduce:transition-none max-md:h-11"

export const iconClass =
  "size-[18px] shrink-0 text-muted-foreground group-aria-[current=page]/link:text-gold dark:group-aria-[current=page]/link:text-primary-foreground"

export function CountPill({ value }: { value?: number }) {
  if (!value) return null
  return (
    <span className="ml-auto inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full bg-[image:var(--gold-gradient)] px-1.5 text-[11px] font-bold text-gold-foreground tabular-nums">
      {value}
    </span>
  )
}

/** Small uppercase heading over a list (Pinned, Recent, a flyout column). */
export function NavHeading({
  children,
  id,
}: {
  children: React.ReactNode
  id?: string
}) {
  return (
    <p
      id={id}
      className="px-3 pb-0.5 text-[11px] leading-4 font-bold tracking-[0.08em] text-muted-foreground uppercase"
    >
      {children}
    </p>
  )
}

/**
 * One page: a link named by its label (and count, "Orders 12"), plus a pin button beside it that
 * shows on hover or focus. Pin sits outside the link, so a click on it never navigates.
 */
export function NavLink({
  item,
  current,
  count,
  pinned,
  onPin,
  onNavigate,
  pinAlways = false,
  id,
  active,
  className,
}: {
  item: Item
  current: boolean
  count?: number
  pinned?: boolean
  /** Omit to draw no pin button. */
  onPin?: () => void
  onNavigate?: (href: string) => void
  /** Phones have no hover: keep the pin in view. */
  pinAlways?: boolean
  id?: string
  /** Highlighted by the arrow keys in search. */
  active?: boolean
  className?: string
}) {
  const t = useTranslations()
  const label = t(item.label)
  return (
    <div className={cn("group/row relative", className)}>
      <Link
        id={id}
        href={item.href}
        data-nav-link=""
        data-active={active ? "" : undefined}
        aria-current={current ? "page" : undefined}
        onClick={(e) => {
          // Cmd/Ctrl/Shift-click opens another tab: this page stays as it is.
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
          onNavigate?.(item.href)
        }}
        className={cn(
          rowClass,
          onPin && (pinAlways ? "pr-11" : "pointer-coarse:pr-11"),
          "data-active:bg-(--glass-subtle) data-active:ring-2 data-active:ring-ring/60 data-active:ring-inset"
        )}
      >
        <item.icon
          aria-hidden="true"
          strokeWidth={1.75}
          className={iconClass}
        />
        {/* Hover makes room for the pin with a percentage width: percentages do not count when a
            flyout column is sized, so showing the pin never changes the flyout's width. */}
        <span
          className={cn(
            "flex min-w-0 flex-1 items-center gap-2.5",
            onPin &&
              !pinAlways &&
              "group-focus-within/row:max-w-[calc(100%-2rem)] group-hover/row:max-w-[calc(100%-2rem)]"
          )}
        >
          <span className="min-w-0 truncate">{label}</span>
          <CountPill value={count} />
        </span>
      </Link>
      {onPin ? (
        <button
          type="button"
          onClick={onPin}
          aria-pressed={pinned}
          className={cn(
            "absolute top-1/2 right-1 inline-flex size-9 -translate-y-1/2 items-center justify-center rounded-lg text-muted-foreground outline-none hover:bg-(--glass-subtle) hover:text-foreground focus-visible:opacity-100 focus-visible:ring-3 focus-visible:ring-ring max-md:right-0 max-md:size-11",
            current && "text-primary-foreground hover:text-primary-foreground",
            pinAlways
              ? "opacity-100"
              : "opacity-0 group-focus-within/row:opacity-100 group-hover/row:opacity-100 pointer-coarse:opacity-100"
          )}
        >
          {/* Named by hidden text, not aria-label: getByLabel("To") must not find "Pin Inventory check". */}
          <span className="sr-only">
            {t(pinned ? "navx.unpin" : "navx.pin", { page: label })}
          </span>
          {pinned ? (
            <PinOff aria-hidden="true" className="size-4" strokeWidth={1.75} />
          ) : (
            <Pin aria-hidden="true" className="size-4" strokeWidth={1.75} />
          )}
        </button>
      ) : null}
    </div>
  )
}
