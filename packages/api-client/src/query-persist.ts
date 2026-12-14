import { hashKey, type QueryClient, type Query } from "@tanstack/react-query"
import type {
  PersistedClient,
  Persister,
} from "@tanstack/react-query-persist-client"

// Secrets and settings stay in memory only (settings show their loader each visit); files are big.
const SKIP =
  /\/(app-keys|webhooks|integrations|settings|invites|auth|storefront-connection|pdf)(\/|$)/

/** Only loaded workspace reads go to disk: the screens' lists and records. */
export function shouldPersist(
  query: Pick<Query, "queryKey"> & { state: Pick<Query["state"], "status"> }
): boolean {
  const path = query.queryKey[0]
  return (
    query.state.status === "success" &&
    typeof path === "string" &&
    path.startsWith("/workspace/") &&
    !SKIP.test(path)
  )
}

const DB = "genesy.query-cache"
const STORE = "cache"
const KEY = "client"

function run<T>(
  mode: IDBTransactionMode,
  act: (store: IDBObjectStore) => IDBRequest<T>
): Promise<T> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open(DB, 1)
    open.onupgradeneeded = () => open.result.createObjectStore(STORE)
    let expired = false
    const timeout = setTimeout(() => {
      expired = true
      reject(new Error("Query cache unavailable"))
    }, 750)
    open.onerror = () => {
      clearTimeout(timeout)
      reject(open.error)
    }
    open.onsuccess = () => {
      const db = open.result
      if (expired) return db.close()
      try {
        const tx = db.transaction(STORE, mode)
        const req = act(tx.objectStore(STORE))
        tx.oncomplete = () => {
          clearTimeout(timeout)
          resolve(req.result)
        }
        tx.onabort = () => {
          clearTimeout(timeout)
          reject(tx.error)
        }
      } catch (error) {
        clearTimeout(timeout)
        reject(error)
      } finally {
        db.close()
      }
    }
  })
}

let latest: { client: PersistedClient; active: () => boolean } | null = null

function schedule(client: PersistedClient, active: () => boolean) {
  if (!latest)
    setTimeout(() => {
      const pending = latest
      latest = null
      if (pending?.active())
        void run("readwrite", (s) => s.put(pending.client, KEY)).catch(() => {})
    }, 1000)
  latest = { client, active }
}

/**
 * The query cache in this browser's IndexedDB, saved as is (structured clone, no JSON).
 * Every cache change asks to save; at most one write a second.
 */
export const idbPersister: Persister = {
  persistClient: (client) => schedule(client, () => true),
  restoreClient: () =>
    run<PersistedClient | undefined>("readonly", (s) => s.get(KEY)),
  removeClient: async () => {
    latest = null
    await run("readwrite", (s) => s.delete(KEY)).catch(() => {})
  },
}

export const DAY = 24 * 60 * 60 * 1000

export function cacheOwner(
  build: string,
  user: string,
  workspace: string,
  permissions: readonly string[]
) {
  return JSON.stringify([build, user, workspace, [...permissions].sort()])
}

/** A failed background retry can carry an HTTP request including authorization headers. */
export function safeSnapshot(
  saved: PersistedClient,
  allowed: (key: readonly unknown[]) => boolean
): PersistedClient {
  const queries = saved.clientState.queries
    .filter((query) => {
      const { state, queryKey, queryHash } = query
      const age = Date.now() - state.dataUpdatedAt
      return (
        age >= 0 &&
        age < DAY &&
        state.data != null &&
        Array.isArray(queryKey) &&
        hashKey(queryKey) === queryHash &&
        shouldPersist(query) &&
        allowed(queryKey)
      )
    })
    .map(({ queryHash, queryKey, state, dehydratedAt }) => ({
      dehydratedAt,
      queryHash,
      queryKey,
      state: {
        ...state,
        error: null,
        fetchFailureReason: null,
        fetchMeta: null,
        fetchFailureCount: 0,
        fetchStatus: "idle" as const,
      },
    }))
  return {
    buster: saved.buster,
    timestamp: saved.timestamp,
    clientState: { queries, mutations: [] },
  }
}

/** Validate stored reads again. Never restore paused mutations or a different query's hash. */
export function scopedPersister(
  allowed: (key: readonly unknown[]) => boolean,
  active: () => boolean
): Persister {
  return {
    async restoreClient() {
      try {
        const saved = await idbPersister.restoreClient()
        if (
          !active() ||
          !saved ||
          !Number.isFinite(saved.timestamp) ||
          saved.timestamp > Date.now()
        )
          return
        return safeSnapshot(saved, allowed)
      } catch {
        return undefined
      }
    },
    persistClient: (client) => {
      if (active()) schedule(safeSnapshot(client, allowed), active)
    },
    async removeClient() {
      if (active()) await idbPersister.removeClient()
    },
  }
}

/** TanStack normally keeps old data on refetch errors. Revoked or deleted data must disappear. */
export function protectReads(client: QueryClient) {
  return client.getQueryCache().subscribe((event) => {
    if (
      event.type !== "updated" ||
      (event.action.type !== "error" && event.action.type !== "failed")
    )
      return
    const query = event.query
    const status = (
      event.action.error as { response?: { status?: number } } | null
    )?.response?.status
    if (
      (status === 401 || status === 403 || status === 404) &&
      query.state.data !== undefined
    ) {
      query.setState({ data: undefined, dataUpdatedAt: 0 })
      void idbPersister.removeClient()
    }
  })
}
