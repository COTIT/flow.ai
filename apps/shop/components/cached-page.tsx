"use client"

import { useEffect, useState } from "react"
import { usePathname, useSearchParams } from "next/navigation"

import { NavHold } from "@/components/nav-progress"
import { useShop } from "@/lib/shop-context"
import { pageKey, readPage, type PageKind } from "@/lib/page-cache"

/**
 * The loading screen of a cached route: the page this browser saw last time (from
 * IndexedDB, see <PageSnapshot>) while the fresh one renders, else the skeleton.
 * The first render is always the skeleton, so server and client HTML agree.
 */
export function CachedPage<T>({
  kinds,
  view,
  skeleton,
}: {
  kinds: PageKind[]
  view: (data: T, kind: PageKind, base: string) => React.ReactNode
  skeleton: React.ReactNode
}) {
  const { base } = useShop()
  // During a client navigation these already name the target page.
  const key = pageKey(base, usePathname(), useSearchParams().toString())
  const [saved, setSaved] = useState<{ key: string; kind: PageKind; data: T }>()
  const wanted = kinds.join()

  useEffect(() => {
    let live = true
    void (async () => {
      for (const kind of wanted.split(",") as PageKind[]) {
        const data = await readPage<T>(key, kind)
        if (data !== null) {
          if (live) setSaved({ key, kind, data })
          return
        }
      }
    })()
    return () => {
      live = false
    }
  }, [key, wanted])

  // NavHold: the bar keeps running until the fresh server page replaces this stand-in.
  return (
    <>
      <NavHold />
      {saved?.key === key ? (
        <div data-cached-page className="contents">
          {view(saved.data, saved.kind, base)}
        </div>
      ) : (
        skeleton
      )}
    </>
  )
}
