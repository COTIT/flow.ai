import { shopPath } from "./shop-path"

/**
 * Public catalogue pages saved in this browser's IndexedDB, so a revisit can show the
 * last view while the server renders the fresh one. Never personal pages (cart,
 * checkout, orders, preview, passports): only the pages that render <PageSnapshot>.
 * Every failure is silent: no cache simply means the skeleton.
 */
export type PageKind = "home" | "catalogue" | "product"
type Entry = { kind: string; data: unknown; savedAt: number; build: string }

export const MAX_AGE = 24 * 60 * 60 * 1000
export const CAP = 150

const DB = "genesy.shop-pages"
const STORE = "pages"

// A new build may change a view's shape, so its saved pages are ignored.
const build = () => process.env.NEXT_PUBLIC_BUILD_ID ?? "dev"

/** Shop base + path + query; scoped shops (`/s/<id>`) never mix with the main shop. */
export const pageKey = (base: string, pathname: string, query: string) =>
  `${shopPath(base, pathname)}${query ? `?${query}` : ""}`

export function usable(
  entry: unknown,
  kind: string,
  now = Date.now(),
  current = build()
): entry is Entry {
  const e = entry as Partial<Entry> | undefined
  return (
    typeof e?.savedAt === "number" &&
    e.kind === kind &&
    e.build === current &&
    now - e.savedAt <= MAX_AGE
  )
}

/** Keys to delete: expired or other-build entries, then the oldest beyond the cap. */
export function toDrop(
  rows: { key: string; entry: unknown }[],
  now = Date.now(),
  current = build()
): string[] {
  const live = rows
    .filter((r) =>
      usable(r.entry, (r.entry as Entry | undefined)?.kind ?? "", now, current)
    )
    .sort((a, b) => (b.entry as Entry).savedAt - (a.entry as Entry).savedAt)
  const keep = new Set(live.slice(0, CAP).map((r) => r.key))
  return rows.filter((r) => !keep.has(r.key)).map((r) => r.key)
}

function run<T>(
  mode: IDBTransactionMode,
  act: (store: IDBObjectStore) => IDBRequest<T> | void
): Promise<T> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open(DB, 1)
    open.onupgradeneeded = () => open.result.createObjectStore(STORE)
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const db = open.result
      try {
        const tx = db.transaction(STORE, mode)
        const req = act(tx.objectStore(STORE))
        tx.oncomplete = () => {
          db.close()
          resolve(req?.result as T)
        }
        tx.onerror = tx.onabort = () => {
          db.close()
          reject(tx.error)
        }
      } catch (error) {
        db.close()
        reject(error)
      }
    }
  })
}

const silent = async <T>(work: () => Promise<T>, fallback: T): Promise<T> => {
  try {
    return await work()
  } catch {
    return fallback
  }
}

export const savePage = (key: string, kind: PageKind, data: unknown) =>
  silent(async () => {
    const entry: Entry = { kind, data, savedAt: Date.now(), build: build() }
    await run("readwrite", (s) => void s.put(entry, key))
  }, undefined)

export const readPage = <T>(key: string, kind: PageKind) =>
  silent(async () => {
    const entry = await run<unknown>("readonly", (s) => s.get(key))
    return usable(entry, kind) ? (entry.data as T) : null
  }, null)

export const prunePages = () =>
  silent(async () => {
    const [keys, values] = await Promise.all([
      run<IDBValidKey[]>("readonly", (s) => s.getAllKeys()),
      run<unknown[]>("readonly", (s) => s.getAll()),
    ])
    const drop = toDrop(
      keys.map((key, i) => ({ key: String(key), entry: values[i] }))
    )
    if (drop.length)
      await run("readwrite", (s) => drop.forEach((key) => s.delete(key)))
  }, undefined)
