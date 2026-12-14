"use client"

import * as React from "react"
import {
  QueryClient,
  QueryClientProvider,
  useQueryClient,
} from "@tanstack/react-query"
import { PersistQueryClientProvider } from "@tanstack/react-query-persist-client"

import {
  DAY,
  idbPersister,
  shouldPersist,
  scopedPersister,
  protectReads,
} from "./query-persist"
import { useStore } from "zustand"
import { clearOnSignOut, restoreStaffSession, sessionStore } from "./session"
import { browserEnabled, watchBrowserSession } from "./browser"
import { connectBrowser } from "./setup"

if (typeof window !== "undefined") connectBrowser()

/**
 * Gives every screen in an app one shared TanStack Query cache, the backend connection and the saved login.
 * `persist` (the app's build id) keeps that cache in IndexedDB, so a return visit shows the last data
 * at once and refreshes it behind; a new build starts from an empty cache, as response shapes may change.
 */
export function QueryProvider({
  children,
  persist,
  scoped = false,
}: {
  children: React.ReactNode
  persist?: string
  /** Authorization is resolved inside this provider, before mounting AuthorizedCache. */
  scoped?: boolean
}) {
  // One client per browser tab; useState keeps it across re-renders. Kept a day so the saved copy is too.
  const [client] = React.useState(
    () =>
      new QueryClient(
        persist !== undefined
          ? { defaultOptions: { queries: { gcTime: DAY } } }
          : undefined
      )
  )
  // Read the saved login after the first render, so server and browser HTML match.
  React.useEffect(() => {
    void restoreStaffSession()
    const unwatch = watchBrowserSession(
      () => sessionStore.getState().token,
      () => sessionStore.getState().signOut("expired")
    )
    // Restart Office providers on account changes, including the voice session.
    const sync = (event: StorageEvent) => {
      const { name } = sessionStore.persist.getOptions()
      if (
        event.storageArea !== localStorage ||
        (event.key !== null && event.key !== name)
      )
        return
      const saved = localStorage.getItem(name!)
      const next = saved ? JSON.parse(saved)?.state?.token : null
      if (next !== sessionStore.getState().token) {
        if (next) location.reload()
        else location.replace("/login")
      }
    }
    if (browserEnabled("office")) window.addEventListener("storage", sync)
    return () => {
      unwatch()
      window.removeEventListener("storage", sync)
    }
  }, [])
  React.useLayoutEffect(
    () => (scoped ? protectReads(client) : undefined),
    [client, scoped]
  )
  // Signing out wipes the saved copy too, so the next login never sees this one's data.
  React.useEffect(
    () =>
      clearOnSignOut({
        clear: () => {
          client.clear()
          if (persist !== undefined || scoped) void idbPersister.removeClient()
        },
      }),
    [client, persist, scoped]
  )
  const binding = useStore(sessionStore, (s) =>
    s.token?.startsWith("browser.office.") ? s.token : null
  )
  if (persist === undefined || (browserEnabled("office") && !binding))
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>
  return (
    <PersistQueryClientProvider
      key={binding}
      client={client}
      persistOptions={{
        persister: idbPersister,
        maxAge: DAY,
        buster: binding ? persist + "." + binding : persist,
        dehydrateOptions: { shouldDehydrateQuery: shouldPersist },
      }}
      // Saved data is shown at once but never trusted: refresh every query, even one whose
      // staleTime would still call it fresh (accounting's 60 s), so the screen updates behind.
      onSuccess={() => void client.invalidateQueries()}
    >
      {children}
    </PersistQueryClientProvider>
  )
}

/** Mount below fresh identity checks. The owner key resets restoration on access changes. */
export function AuthorizedCache({
  children,
  owner,
  allow,
}: {
  children: React.ReactNode
  owner: string
  allow: (key: readonly unknown[]) => boolean
}) {
  const client = useQueryClient()
  const [scope] = React.useState(() => {
    let active = true
    const { token, workspaceId } = sessionStore.getState()
    const persister = scopedPersister(allow, () => {
      const current = sessionStore.getState()
      return (
        active &&
        !!token &&
        token === current.token &&
        workspaceId === current.workspaceId
      )
    })
    return {
      persister,
      setActive(value: boolean) {
        active = value
      },
    }
  })
  React.useLayoutEffect(() => {
    scope.setActive(true)
    const unsubscribe = sessionStore.subscribe((now, before) => {
      if (
        now.token !== before.token ||
        now.workspaceId !== before.workspaceId
      ) {
        scope.setActive(false)
        void idbPersister.removeClient()
      }
    })
    return () => {
      scope.setActive(false)
      unsubscribe()
      // Only verification lives outside this boundary. Memory-only business reads
      // (including orders and conversations) belong to the old permissions too.
      client.removeQueries({
        predicate: ({ queryKey: [path] }) =>
          path !== "/me" && path !== "/me/workspaces",
      })
    }
  }, [client, scope, allow])
  return (
    <PersistQueryClientProvider
      client={client}
      persistOptions={{
        persister: scope.persister,
        buster: owner,
        maxAge: DAY,
        dehydrateOptions: {
          shouldDehydrateMutation: () => false,
          shouldDehydrateQuery: (q) => shouldPersist(q) && allow(q.queryKey),
        },
      }}
      onSuccess={() =>
        void client.invalidateQueries({
          predicate: (q) => allow(q.queryKey),
          refetchType: "none",
        })
      }
    >
      {children}
    </PersistQueryClientProvider>
  )
}
