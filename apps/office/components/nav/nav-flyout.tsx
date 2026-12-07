"use client"

import * as React from "react"
import { useTranslations } from "next-intl"
import { ChevronRight } from "lucide-react"

import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@verzo/ui/components/popover"
import { cn } from "@verzo/ui/lib/utils"

import type { Item, NavGroup } from "./nav-items"
import {
  CountPill,
  NavHeading,
  iconClass,
  rowClass,
  type Counts,
} from "./nav-link"

/** A group's badge: the sum of its pages' counts. */
export const groupCount = (group: NavGroup, counts: Counts) =>
  group.columns
    .flatMap((c) => c.items)
    .reduce((n, x) => n + (x.count ? (counts[x.count] ?? 0) : 0), 0)

/** Arrow keys inside a flyout: up/down through a column, left/right across columns. */
function moveFocus(e: React.KeyboardEvent<HTMLElement>, close: () => void) {
  if (
    ![
      "ArrowUp",
      "ArrowDown",
      "ArrowLeft",
      "ArrowRight",
      "Home",
      "End",
    ].includes(e.key)
  )
    return
  const cols = [
    ...e.currentTarget.querySelectorAll<HTMLElement>("[data-nav-col]"),
  ].map((c) => [...c.querySelectorAll<HTMLElement>("[data-nav-link]")])
  const all = cols.flat()
  const at = all.indexOf(document.activeElement as HTMLElement)
  const col = cols.findIndex((c) =>
    c.includes(document.activeElement as HTMLElement)
  )
  const row =
    col >= 0 ? cols[col]!.indexOf(document.activeElement as HTMLElement) : -1
  let next: HTMLElement | undefined
  if (e.key === "ArrowDown") next = all[(at + 1) % all.length]
  else if (e.key === "ArrowUp") next = all[(at - 1 + all.length) % all.length]
  else if (e.key === "Home") next = all[0]
  else if (e.key === "End") next = all[all.length - 1]
  else if (e.key === "ArrowRight" && col >= 0 && col < cols.length - 1) {
    const c = cols[col + 1]!
    next = c[Math.min(row, c.length - 1)]
  } else if (e.key === "ArrowLeft") {
    if (col <= 0) {
      e.preventDefault()
      close()
      return
    }
    const c = cols[col - 1]!
    next = c[Math.min(row, c.length - 1)]
  }
  if (next) {
    e.preventDefault()
    next.focus()
  }
}

/** The columns of a group, as drawn in the flyout and in the phone's drill-in panel. */
export function GroupColumns({
  group,
  renderItem,
  stacked = false,
}: {
  group: NavGroup
  renderItem: (item: Item) => React.ReactNode
  /** One column under another (phone). */
  stacked?: boolean
}) {
  const t = useTranslations()
  const many = group.columns.length > 1
  return (
    <div
      className={cn(
        "grid gap-x-4 gap-y-3",
        !stacked &&
          many &&
          "grid-cols-2 xl:auto-cols-[minmax(212px,1fr)] xl:grid-flow-col xl:grid-cols-none",
        !stacked && !many && "w-[240px]"
      )}
    >
      {group.columns.map((col, i) => (
        <section
          key={col.heading ?? i}
          data-nav-col=""
          aria-label={col.heading ? t(col.heading) : undefined}
          className={cn(
            "flex min-w-[212px] flex-col gap-0.5",
            stacked && "min-w-0"
          )}
        >
          {col.heading ? <NavHeading>{t(col.heading)}</NavHeading> : null}
          {col.items.map((item) => (
            <React.Fragment key={item.href}>{renderItem(item)}</React.Fragment>
          ))}
        </section>
      ))}
    </div>
  )
}

/**
 * A group button (Sell, Group, Settings…). Hover for ~120ms, or Enter / Space / ArrowRight, opens
 * its pages to the right; Esc or ArrowLeft closes and puts focus back on the button.
 */
export function NavFlyout({
  group,
  active,
  counts,
  renderItem,
}: {
  group: NavGroup
  /** The current page is inside this group. */
  active: boolean
  counts: Counts
  renderItem: (item: Item, close: () => void) => React.ReactNode
}) {
  const t = useTranslations()
  const [open, setOpen] = React.useState(false)
  const close = () => setOpen(false)
  const label = t(group.label)
  const total = groupCount(group, counts)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        openOnHover
        delay={120}
        closeDelay={180}
        data-nav-group={group.id}
        data-current={active ? "" : undefined}
        onKeyDown={(e) => {
          if (e.key === "ArrowRight") {
            e.preventDefault()
            setOpen(true)
          }
        }}
        className={cn(
          rowClass,
          "data-current:bg-(--glass-subtle) data-current:font-semibold data-current:ring-1 data-current:ring-(--hair-2) data-popup-open:bg-(--glass-subtle)"
        )}
      >
        <group.icon
          aria-hidden="true"
          strokeWidth={1.75}
          className={cn(iconClass, active && "text-gold-ink")}
        />
        <span className="min-w-0 truncate">{label}</span>
        <CountPill value={total} />
        <ChevronRight
          aria-hidden="true"
          strokeWidth={1.75}
          className={cn(
            "size-4 shrink-0 text-muted-foreground",
            !total && "ml-auto"
          )}
        />
      </PopoverTrigger>
      <PopoverContent
        side="right"
        align="start"
        sideOffset={22}
        alignOffset={-12}
        collisionPadding={16}
        aria-label={label}
        onKeyDown={(e) => moveFocus(e, close)}
        className="max-w-[calc(100vw-300px)] rounded-[20px] glass-strong p-3"
      >
        <p className="px-3 pt-1 pb-2 text-base font-semibold">{label}</p>
        <GroupColumns
          group={group}
          renderItem={(item) => renderItem(item, close)}
        />
      </PopoverContent>
    </Popover>
  )
}
