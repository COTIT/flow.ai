"use client"

import * as React from "react"
import { useTranslations } from "next-intl"
import { Search, SearchX } from "lucide-react"

import { EmptyState } from "@verzo/ui/components/empty-state"
import { Input } from "@verzo/ui/components/input"

import type { FlatItem } from "./nav-items"

const noop = () => () => {}

/** "Find a page…": Cmd/Ctrl+K focuses it, Esc clears it, arrows pick a result, Enter opens it. */
export function NavSearchBox({
  query,
  onQuery,
  resultCount,
  activeId,
  onMove,
  onOpen,
  listId,
}: {
  query: string
  onQuery: (q: string) => void
  resultCount: number
  activeId?: string
  onMove: (step: 1 | -1) => void
  onOpen: () => void
  listId: string
}) {
  const t = useTranslations()
  const ref = React.useRef<HTMLInputElement>(null)
  // The server draws "Ctrl K"; a Mac swaps in "⌘K" after hydration.
  const mac = React.useSyncExternalStore(
    noop,
    () => /Mac|iPhone|iPad/.test(navigator.platform),
    () => false
  )
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Both sidebars (desktop aside, phone sheet) may be mounted: only the visible one takes it.
      if (
        e.key.toLowerCase() === "k" &&
        (e.metaKey || e.ctrlKey) &&
        ref.current?.offsetParent
      ) {
        e.preventDefault()
        ref.current.focus()
        ref.current.select()
      }
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [])
  return (
    <div className="relative">
      <Search
        aria-hidden="true"
        strokeWidth={1.75}
        className="pointer-events-none absolute top-1/2 left-3.5 size-[18px] -translate-y-1/2 text-muted-foreground"
      />
      <Input
        ref={ref}
        type="search"
        value={query}
        aria-label={t("navx.find")}
        placeholder={t("navx.findPlaceholder")}
        aria-controls={query ? listId : undefined}
        aria-activedescendant={query ? activeId : undefined}
        autoComplete="off"
        spellCheck={false}
        onChange={(e) => onQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            if (!resultCount) return
            e.preventDefault()
            onMove(e.key === "ArrowDown" ? 1 : -1)
          } else if (e.key === "Enter") {
            e.preventDefault()
            onOpen()
          } else if (e.key === "Escape" && query) {
            e.preventDefault()
            onQuery("")
          }
        }}
        className="h-11 rounded-xl bg-(--glass-subtle) pr-14 pl-10 text-[15px] md:text-[15px] [&::-webkit-search-cancel-button]:hidden"
      />
      <kbd
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 rounded-md border border-(--hair-2) px-1.5 py-0.5 font-sans text-[11px] font-semibold text-muted-foreground max-md:hidden"
      >
        {mac ? "⌘K" : "Ctrl K"}
      </kbd>
    </div>
  )
}

/** The pages found, with where each sits ("Group · Close & control"), or a plain empty state. */
export function NavSearchResults({
  query,
  results,
  listId,
  renderItem,
}: {
  query: string
  results: FlatItem[]
  listId: string
  renderItem: (item: FlatItem, index: number) => React.ReactNode
}) {
  const t = useTranslations()
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1">
      <p aria-live="polite" className="sr-only">
        {t("navx.results", { count: results.length })}
      </p>
      {results.length ? (
        <ul
          id={listId}
          aria-label={t("navx.find")}
          className="flex min-h-0 flex-col gap-0.5 overflow-y-auto"
        >
          {results.map((item, i) => (
            <li key={item.href} className="flex flex-col">
              {renderItem(item, i)}
              {item.section ? (
                <span className="pb-1 pl-[42px] text-xs text-muted-foreground">
                  {[item.section, item.column]
                    .filter(Boolean)
                    .map((k) => t(k!))
                    .join(" · ")}
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      ) : (
        <EmptyState
          icon={<SearchX aria-hidden="true" className="size-7" />}
          title={t("navx.noResults", { query })}
          description={t("navx.noResultsHint")}
          className="px-3 py-8"
        />
      )}
    </div>
  )
}
