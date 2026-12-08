"use client"

import { useEffect } from "react"

import { useShop } from "@/lib/shop-context"
import { pageKey, prunePages, savePage, type PageKind } from "@/lib/page-cache"

let pruned = false

/**
 * Saves the public data this page was rendered from, so loading.tsx can show it on the
 * next visit while the fresh page renders. Renders nothing; the server HTML is unchanged.
 */
export function PageSnapshot({
  kind,
  data,
}: {
  kind: PageKind
  data: unknown
}) {
  const { base } = useShop()
  useEffect(() => {
    if (!pruned) {
      pruned = true
      void prunePages()
    }
    const { pathname, search } = window.location
    void savePage(pageKey(base, pathname, search.slice(1)), kind, data)
  }, [base, kind, data])
  return null
}
