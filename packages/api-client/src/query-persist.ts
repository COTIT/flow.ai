import type { Query } from "@tanstack/react-query"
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
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const db = open.result
      const req = act(db.transaction(STORE, mode).objectStore(STORE))
      req.onsuccess = () => resolve(req.result)
      req.onerror = () => reject(req.error)
      req.transaction!.oncomplete = () => db.close()
    }
  })
}

let latest: PersistedClient | null = null

/**
 * The query cache in this browser's IndexedDB, saved as is (structured clone, no JSON).
 * Every cache change asks to save; at most one write a second.
 */
export const idbPersister: Persister = {
  persistClient: (client: PersistedClient) => {
    if (!latest)
      setTimeout(() => {
        const client = latest
        latest = null
        // Signed out meanwhile (removeClient): nothing to save.
        if (client)
          void run("readwrite", (s) => s.put(client, KEY)).catch(() => {})
      }, 1000)
    latest = client
  },
  restoreClient: () =>
    run<PersistedClient | undefined>("readonly", (s) => s.get(KEY)),
  removeClient: async () => {
    latest = null
    await run("readwrite", (s) => s.delete(KEY))
  },
}
