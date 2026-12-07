"use client"

import * as React from "react"
import Link from "next/link"
import { useTranslations } from "next-intl"
import { ChevronLeft, ChevronRight, Pin } from "lucide-react"

import { Button } from "@verzo/ui/components/button"
import { Logo } from "@verzo/ui/components/logo"
import { cn } from "@verzo/ui/lib/utils"

import { GroupColumns, NavFlyout, groupCount } from "./nav-flyout"
import {
  MAX_PINS,
  currentItem,
  flatten,
  recentToShow,
  searchPages,
  visibleTree,
  type FlatItem,
  type Item,
  type NavGroup,
  type NavNode,
  type NavTree,
} from "./nav-items"
import {
  CountPill,
  NavHeading,
  NavLink,
  iconClass,
  rowClass,
  type Counts,
} from "./nav-link"
import { NavSearchBox, NavSearchResults } from "./nav-search"

export type SidebarProps = {
  tree: NavTree
  pathname: string
  /** Pinned hrefs, at most three, in order. */
  pins: string[]
  /** Recently visited hrefs, newest first. */
  recents: string[]
  counts: Counts
  /** False hides the page everywhere (groups, search, pins, recents). */
  canSee: (href: string) => boolean
  /** The new full list of pins after a pin, unpin or replace. */
  onPin: (hrefs: string[]) => void
  /** After a page is chosen (the phone sheet closes on it). */
  onNavigate?: (href: string) => void
  /** Phone: no hover, so a group opens a panel of its own with a Back row. */
  mode?: "desktop" | "phone"
  /** The user tile at the foot. */
  footer?: React.ReactNode
}

const groupHas = (g: NavGroup, href?: string) =>
  !!href && g.columns.some((c) => c.items.some((x) => x.href === href))

/** The assistant suggests things for the page it was opened from. */
const hrefFor = (item: Item, pathname: string) =>
  item.href === "/voice" && pathname !== "/voice"
    ? { ...item, href: `/voice?from=${encodeURIComponent(pathname)}` }
    : item

/**
 * The Office menu: brand, Find a page, Pinned, Recent, Overview and Voice, group buttons with
 * flyouts, Accounting, and Settings at the foot. Pure: everything comes in through props.
 */
export function Sidebar({
  tree,
  pathname,
  pins,
  recents,
  counts,
  canSee,
  onPin,
  onNavigate,
  mode = "desktop",
  footer,
}: SidebarProps) {
  const t = useTranslations()
  const listId = React.useId()
  const seen = React.useMemo(() => visibleTree(tree, canSee), [tree, canSee])
  const pages = React.useMemo(() => flatten(seen), [seen])
  const byHref = React.useMemo(
    () => new Map(pages.map((x) => [x.href, x])),
    [pages]
  )
  const current = currentItem(seen, pathname)?.href
  const shownPins = pins.filter((h) => byHref.has(h)).slice(0, MAX_PINS)
  const shownRecent = recentToShow(recents, shownPins, current).filter((h) =>
    byHref.has(h)
  )

  const [query, setQuery] = React.useState("")
  const [active, setActive] = React.useState(0)
  const results = React.useMemo(
    () => searchPages(pages, query, t),
    [pages, query, t]
  )
  const [pending, setPending] = React.useState<string | null>(null)
  const [drill, setDrill] = React.useState<string | null>(null)

  const go = (href: string) => {
    setQuery("")
    setDrill(null)
    onNavigate?.(href)
  }
  const togglePin = (href: string) => {
    if (shownPins.includes(href)) onPin(shownPins.filter((h) => h !== href))
    else if (shownPins.length < MAX_PINS) onPin([...shownPins, href])
    else setPending(href)
  }

  const link = (item: Item, extra: Partial<React.ComponentProps<typeof NavLink>> = {}) => (
    <NavLink
      item={hrefFor(item, pathname)}
      current={item.href === current}
      count={item.count ? counts[item.count] : undefined}
      pinned={shownPins.includes(item.href)}
      onPin={() => togglePin(item.href)}
      onNavigate={() => go(item.href)}
      pinAlways={mode === "phone"}
      {...extra}
    />
  )

  const drilled = seen.main
    .concat(seen.end)
    .find((n): n is Extract<NavNode, { kind: "group" }> => n.kind === "group" && n.id === drill)

  const groupRow = (node: Extract<NavNode, { kind: "group" }>) => {
    const isActive = groupHas(node, current)
    if (mode === "desktop")
      return (
        <NavFlyout
          key={node.id}
          group={node}
          active={isActive}
          counts={counts}
          renderItem={(item, close) =>
            link(item, {
              onNavigate: () => {
                close()
                go(item.href)
              },
            })
          }
        />
      )
    const total = groupCount(node, counts)
    return (
      <button
        key={node.id}
        type="button"
        data-nav-group={node.id}
        data-current={isActive ? "" : undefined}
        onClick={() => setDrill(node.id)}
        className={cn(
          rowClass,
          "data-current:bg-(--glass-subtle) data-current:font-semibold data-current:ring-1 data-current:ring-(--hair-2)"
        )}
      >
        <node.icon
          aria-hidden="true"
          strokeWidth={1.75}
          className={cn(iconClass, isActive && "text-gold-ink")}
        />
        <span className="min-w-0 truncate">{t(node.label)}</span>
        <CountPill value={total} />
        <ChevronRight
          aria-hidden="true"
          strokeWidth={1.75}
          className={cn("size-4 shrink-0 text-muted-foreground", !total && "ml-auto")}
        />
      </button>
    )
  }

  const node = (n: NavNode) =>
    n.kind === "link" ? (
      <React.Fragment key={n.item.href}>{link(n.item)}</React.Fragment>
    ) : (
      groupRow(n)
    )

  const searching = query.trim() !== ""
  const activeId = results.length ? `${listId}-${Math.min(active, results.length - 1)}` : undefined

  return (
    <nav
      aria-label={t("nav.label")}
      data-mode={mode}
      className="flex min-h-0 flex-1 flex-col gap-3"
    >
      <div className="px-2 pt-0.5">
        <Logo className="h-auto w-[140px]" />
      </div>

      <NavSearchBox
        query={query}
        onQuery={(q) => {
          setQuery(q)
          setActive(0)
        }}
        resultCount={results.length}
        activeId={activeId}
        listId={listId}
        onMove={(step) =>
          setActive((a) => (Math.min(a, results.length - 1) + step + results.length) % results.length)
        }
        onOpen={() => {
          if (activeId) document.getElementById(activeId)?.click()
        }}
      />

      {searching ? (
        <NavSearchResults
          query={query.trim()}
          results={results}
          listId={listId}
          renderItem={(item: FlatItem, i) =>
            link(item, { id: `${listId}-${i}`, active: i === Math.min(active, results.length - 1) })
          }
        />
      ) : drilled ? (
        <div className="flex min-h-0 flex-1 flex-col gap-2">
          <button
            type="button"
            onClick={() => setDrill(null)}
            autoFocus
            className={cn(rowClass, "text-muted-foreground")}
          >
            <ChevronLeft aria-hidden="true" strokeWidth={1.75} className="size-5 shrink-0" />
            {t("navx.back")}
          </button>
          <p className="px-3 text-lg font-semibold">{t(drilled.label)}</p>
          <GroupColumns group={drilled} stacked renderItem={(item) => link(item)} />
        </div>
      ) : (
        <>
          <section aria-labelledby={`${listId}-pins`} className="flex flex-col gap-0.5">
            <NavHeading id={`${listId}-pins`}>{t("navx.pinned")}</NavHeading>
            {pending ? (
              <ReplacePin
                page={byHref.get(pending)!}
                pins={shownPins.map((h) => byHref.get(h)!)}
                onReplace={(old) => {
                  onPin(shownPins.map((h) => (h === old ? pending : h)))
                  setPending(null)
                }}
                onCancel={() => setPending(null)}
              />
            ) : shownPins.length ? (
              shownPins.map((h) => (
                <React.Fragment key={h}>{link(byHref.get(h)!)}</React.Fragment>
              ))
            ) : (
              <p className="flex items-center gap-2 px-3 py-1.5 text-[13px] leading-snug text-muted-foreground">
                <Pin aria-hidden="true" strokeWidth={1.75} className="size-4 shrink-0" />
                {t("navx.pinHint")}
              </p>
            )}
          </section>

          {shownRecent.length && !pending ? (
            <section aria-labelledby={`${listId}-recent`} className="flex flex-col gap-0.5">
              <NavHeading id={`${listId}-recent`}>{t("navx.recent")}</NavHeading>
              {shownRecent.map((h) => (
                <React.Fragment key={h}>{link(byHref.get(h)!)}</React.Fragment>
              ))}
            </section>
          ) : null}

          <div className="flex flex-col gap-0.5 border-t border-(--hair) pt-3">
            {seen.start.length ? (
              <div className="grid grid-cols-2 gap-1 pb-0.5">
                {seen.start.map((item) => {
                  const it = hrefFor(item, pathname)
                  return (
                    <Link
                      key={item.href}
                      href={it.href}
                      aria-current={item.href === current ? "page" : undefined}
                      onClick={() => go(item.href)}
                      className={cn(rowClass, "gap-2 px-2.5")}
                    >
                      <item.icon aria-hidden="true" strokeWidth={1.75} className={iconClass} />
                      <span className="min-w-0 truncate">{t(item.label)}</span>
                    </Link>
                  )
                })}
              </div>
            ) : null}
            {seen.main.map(node)}
          </div>

          <div className="mt-auto flex flex-col gap-2">
            {seen.end.map(node)}
            {footer}
          </div>
        </>
      )}
    </nav>
  )
}

/** Shown in place of the pins when a fourth is asked for: pick one to swap out. */
function ReplacePin({
  page,
  pins,
  onReplace,
  onCancel,
}: {
  page: FlatItem
  pins: FlatItem[]
  onReplace: (href: string) => void
  onCancel: () => void
}) {
  const t = useTranslations()
  const id = React.useId()
  return (
    <div
      role="group"
      aria-labelledby={id}
      onKeyDown={(e) => {
        if (e.key === "Escape") onCancel()
      }}
      className="flex flex-col gap-1.5 rounded-2xl border border-(--hair-2) bg-(--glass-subtle) p-2.5"
    >
      <p id={id} className="px-1 text-[14px] leading-snug">
        <b className="font-semibold">{t("navx.replaceTitle")}</b>{" "}
        {t("navx.replaceBody", { page: t(page.label) })}
      </p>
      {pins.map((p, i) => (
        <Button
          key={p.href}
          variant="outline"
          autoFocus={i === 0}
          onClick={() => onReplace(p.href)}
          aria-label={t("navx.replace", { page: t(p.label) })}
          className="h-10 justify-start gap-3 rounded-xl px-3 text-[15px] max-md:h-11"
        >
          <p.icon aria-hidden="true" strokeWidth={1.75} className="size-[18px] text-muted-foreground" />
          <span className="min-w-0 truncate">{t(p.label)}</span>
        </Button>
      ))}
      <Button variant="ghost" onClick={onCancel} className="h-10 max-md:h-11">
        {t("actions.cancel")}
      </Button>
    </div>
  )
}
