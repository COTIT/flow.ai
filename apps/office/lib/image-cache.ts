import { clearOnSignOut } from "@verzo/api-client/session"

/** thumb: list cells (40 px at 3x and some); full: detail previews. Longest side in px. */
export const SIZES = { thumb: 160, full: 1600 } as const
export type ImageSize = keyof typeof SIZES

const DB = "genesy.images"
const STORE = "images"
const MAX_AGE_MS = 30 * 24 * 60 * 60 * 1000

/**
 * Cache key for one stored file at one size. Signed links change their query string on
 * every API response, so the key keeps only origin + path. Null: not an http(s) link
 * (data:, blob:), which is already local and is not cached.
 */
export function stableKey(src: string, size: ImageSize): string | null {
  try {
    const url = new URL(src)
    if (url.protocol !== "https:" && url.protocol !== "http:") return null
    return `${url.origin}${url.pathname}#${size}`
  } catch {
    return null
  }
}

/** Width and height that fit `max` on the longest side; never larger than the original. */
export function fitWithin(width: number, height: number, max: number) {
  const scale = Math.min(1, max / Math.max(width, height))
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  }
}

type Entry = { blob: Blob; savedAt: number }

let db: Promise<IDBDatabase> | null = null
function open(): Promise<IDBDatabase> {
  if (!db) {
    db = new Promise((resolve, reject) => {
      const req = indexedDB.open(DB, 1)
      req.onupgradeneeded = () => req.result.createObjectStore(STORE)
      req.onsuccess = () => resolve(req.result)
      req.onerror = () => reject(req.error)
    })
    db.catch(() => (db = null)) // a failed open is retried on the next call
  }
  return db
}

async function run<T>(
  mode: IDBTransactionMode,
  work: (store: IDBObjectStore) => IDBRequest<T> | void
): Promise<T | undefined> {
  const tx = (await open()).transaction(STORE, mode)
  const req = work(tx.objectStore(STORE))
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve(req?.result)
    tx.onerror = tx.onabort = () => reject(tx.error)
  })
}

export async function readImage(key: string): Promise<Blob | undefined> {
  const entry = (await run("readonly", (s) => s.get(key))) as Entry | undefined
  return entry?.blob
}

export async function clearImages() {
  await run("readwrite", (s) => s.clear())
}

async function pruneImages(now = Date.now()) {
  await run("readwrite", (s) => {
    const cursor = s.openCursor()
    cursor.onsuccess = () => {
      const c = cursor.result
      if (!c) return
      if (now - (c.value as Entry).savedAt > MAX_AGE_MS) c.delete()
      c.continue()
    }
  })
}

let started = false
/** Once per tab: drop entries older than 30 days, and empty the store at sign-out. */
export function startImageCache() {
  if (started || typeof indexedDB === "undefined") return
  started = true
  pruneImages().catch(() => {})
  clearOnSignOut({ clear: () => void clearImages().catch(() => {}) })
}

/**
 * Downloads `src`, shrinks it to `size` as webp and keeps it. Throws on any failure
 * (no CORS on the bucket, no OffscreenCanvas, quota); callers ignore that.
 */
export async function storeImage(src: string, key: string, size: ImageSize) {
  const res = await fetch(src, { mode: "cors", credentials: "omit" })
  if (!res.ok) throw new Error(`image ${res.status}`)
  const bitmap = await createImageBitmap(await res.blob())
  const { width, height } = fitWithin(bitmap.width, bitmap.height, SIZES[size])
  const canvas = new OffscreenCanvas(width, height)
  canvas.getContext("2d")!.drawImage(bitmap, 0, 0, width, height)
  bitmap.close()
  const blob = await canvas.convertToBlob({ type: "image/webp", quality: 0.85 })
  const entry: Entry = { blob, savedAt: Date.now() }
  await run("readwrite", (s) => s.put(entry, key))
}
