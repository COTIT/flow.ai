"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  getNavPrefsGetQueryKey,
  navPrefsGet,
  navPrefsPinsSet,
  navPrefsVisitsRecord,
} from "./generated/nav-prefs/nav-prefs"
import type { EnvelopeNavPrefs } from "./generated/model"

/**
 * Office sidebar pins (max 3) and recent pages (max 8), stored per user and workspace on the API
 * so they follow the user across machines. The API validates paths and keeps the order.
 */

/** The caller's pins and recent pages in `ws`; empty lists before the first write. */
export function useNavPrefs(ws: string) {
  return useQuery({
    queryKey: getNavPrefsGetQueryKey(ws),
    enabled: Boolean(ws),
    queryFn: ({ signal }) => navPrefsGet(ws, undefined, signal),
    select: (r) => r.data,
  })
}

/** Replace the pin list. Shows the new pins at once; rolls back if the API refuses. */
export function usePinNav(ws: string) {
  const client = useQueryClient()
  const key = getNavPrefsGetQueryKey(ws)
  return useMutation({
    mutationFn: (pins: string[]) => navPrefsPinsSet(ws, { pins }),
    onMutate: async (pins) => {
      await client.cancelQueries({ queryKey: key })
      const previous = client.getQueryData<EnvelopeNavPrefs>(key)
      client.setQueryData<EnvelopeNavPrefs>(key, (old) => ({
        data: { pins, recent: old?.data.recent ?? [] },
      }))
      return { previous }
    },
    onError: (_e, _pins, ctx) => client.setQueryData(key, ctx?.previous),
    onSuccess: (r) => client.setQueryData(key, r),
  })
}

/** Record a page the caller opened; the API answers with the new recent list. */
export function useRecordVisit(ws: string) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (href: string) => navPrefsVisitsRecord(ws, { href }),
    onSuccess: (r) => client.setQueryData(getNavPrefsGetQueryKey(ws), r),
  })
}
