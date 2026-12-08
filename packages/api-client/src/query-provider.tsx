"use client"

import * as React from "react"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { PersistQueryClientProvider } from "@tanstack/react-query-persist-client"

import { idbPersister, shouldPersist } from "./query-persist"
import { clearOnSignOut, sessionStore } from "./session"
import { connectBrowser } from "./setup"

if (typeof window !== "undefined") connectBrowser()

const DAY = 24 * 60 * 60 * 1000

/**
 * Gives every screen in an app one shared TanStack Query cache, the backend connection and the saved login.
 * `persist` (the app's build id) keeps that cache in IndexedDB, so a return visit shows the last data
 * at once and refreshes it behind; a new build starts from an empty cache, as response shapes may change.
 */
export function QueryProvider({
  children,
  persist,
}: {
  children: React.ReactNode
  persist?: string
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
    void sessionStore.persist.rehydrate()
  }, [])
  // Signing out wipes the saved copy too, so the next login never sees this one's data.
  React.useEffect(
    () =>
      clearOnSignOut({
        clear: () => {
          client.clear()
          if (persist !== undefined) void idbPersister.removeClient()
        },
      }),
    [client, persist]
  )
  if (persist === undefined)
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>
  return (
    <PersistQueryClientProvider
      client={client}
      persistOptions={{
        persister: idbPersister,
        maxAge: DAY,
        buster: persist,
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
