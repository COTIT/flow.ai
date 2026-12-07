"use client"

import * as React from "react"

import { useSession } from "@verzo/api-client/auth"
import {
  useNavPrefs as useNavPrefsQuery,
  usePinNav,
  useRecordVisit,
} from "@verzo/api-client/nav-prefs"

import { currentItem, navTree } from "@/components/nav/nav-items"

const none: string[] = []

/**
 * The member's pins and recent pages (stored on the API per user and workspace), and a visit
 * recorded for every menu page opened: once per page change, a second after it settles.
 */
export function useNavPrefs(pathname: string) {
  const ws = useSession((s) => s.workspaceId) ?? ""
  const prefs = useNavPrefsQuery(ws)
  const pin = usePinNav(ws)
  const visit = useRecordVisit(ws)
  const page = currentItem(navTree, pathname)?.href
  const record = visit.mutate
  React.useEffect(() => {
    if (!ws || !page) return
    const timer = setTimeout(() => record(page), 1000)
    return () => clearTimeout(timer)
  }, [ws, page, record])
  return {
    pins: prefs.data?.pins ?? none,
    recent: prefs.data?.recent ?? none,
    setPins: (hrefs: string[]) => pin.mutate(hrefs),
  }
}
