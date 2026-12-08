import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import {
  CAP,
  MAX_AGE,
  pageKey,
  prunePages,
  readPage,
  savePage,
  toDrop,
  usable,
} from "./page-cache"

/** Just enough IndexedDB for the cache: one database, one store, async callbacks. */
function fakeIndexedDb() {
  const rows = new Map<string, unknown>()
  let created = false
  const later = (fn: () => void) => setTimeout(fn, 0)
  const request = <T>(value: () => T) => {
    const req: Record<string, unknown> = {}
    later(() => {
      req.result = value()
      ;(req.onsuccess as (() => void) | undefined)?.()
    })
    return req
  }
  const store = () => ({
    get: (k: string) => request(() => structuredClone(rows.get(k))),
    put: (v: unknown, k: string) =>
      request(() => void rows.set(k, structuredClone(v))),
    delete: (k: string) => request(() => void rows.delete(k)),
    getAll: () =>
      request(() => [...rows.values()].map((v) => structuredClone(v))),
    getAllKeys: () => request(() => [...rows.keys()]),
  })
  return {
    rows,
    open: () => {
      const db = {
        createObjectStore: () => void (created = true),
        transaction: () => {
          if (!created) throw new Error("no store")
          // Completes after the requests the caller queues right away.
          const tx: { oncomplete?: () => void; objectStore: typeof store } = {
            objectStore: store,
          }
          queueMicrotask(() => later(() => tx.oncomplete?.()))
          return tx
        },
        close: () => {},
      }
      const req: Record<string, unknown> = { result: db }
      later(() => {
        if (!created) (req.onupgradeneeded as () => void)()
        ;(req.onsuccess as () => void)()
      })
      return req
    },
  }
}

const NOW = 1_800_000_000_000

describe("pageKey", () => {
  it("joins shop base, path and query", () => {
    expect(pageKey("", "/shop", "category=c1&page=2")).toBe(
      "/shop?category=c1&page=2"
    )
    expect(pageKey("", "/products/p1", "")).toBe("/products/p1")
  })

  it("keeps scoped shops apart and never doubles the base", () => {
    const base = "/s/0b6f2c1e-6a43-4c4b-9a5e-0a1c2d3e4f50"
    expect(pageKey(base, "/shop", "")).toBe(`${base}/shop`)
    expect(pageKey(base, `${base}/shop`, "")).toBe(`${base}/shop`)
    expect(pageKey(base, "/", "")).toBe(base)
    expect(pageKey(base, "/shop", "")).not.toBe(pageKey("", "/shop", ""))
  })
})

describe("usable", () => {
  const entry = { kind: "catalogue", data: 1, savedAt: NOW, build: "b1" }

  it("takes a fresh entry of the same kind and build", () => {
    expect(usable(entry, "catalogue", NOW + MAX_AGE - 1, "b1")).toBe(true)
  })

  it("ignores entries past 24 hours, from another build or of another kind", () => {
    expect(usable(entry, "catalogue", NOW + MAX_AGE + 1, "b1")).toBe(false)
    expect(usable(entry, "catalogue", NOW, "b2")).toBe(false)
    expect(usable(entry, "product", NOW, "b1")).toBe(false)
    expect(usable(undefined, "catalogue", NOW, "b1")).toBe(false)
    expect(usable({ nonsense: true }, "catalogue", NOW, "b1")).toBe(false)
  })
})

describe("toDrop", () => {
  it("drops expired and other-build entries, then the oldest past the cap", () => {
    const keep = Array.from({ length: CAP + 2 }, (_, i) => ({
      key: `/products/${i}`,
      entry: { kind: "product", data: i, savedAt: NOW - i, build: "b1" },
    }))
    const dropped = toDrop(
      [
        ...keep,
        {
          key: "/old",
          entry: {
            kind: "product",
            data: 0,
            savedAt: NOW - MAX_AGE - 1,
            build: "b1",
          },
        },
        {
          key: "/other",
          entry: { kind: "product", data: 0, savedAt: NOW, build: "b0" },
        },
      ],
      NOW,
      "b1"
    )
    expect(dropped.sort()).toEqual(
      ["/old", "/other", `/products/${CAP}`, `/products/${CAP + 1}`].sort()
    )
  })
})

describe("IndexedDB round trip", () => {
  let idb: ReturnType<typeof fakeIndexedDb>

  beforeEach(() => {
    idb = fakeIndexedDb()
    vi.stubGlobal("indexedDB", idb)
    vi.stubEnv("NEXT_PUBLIC_BUILD_ID", "b1")
  })
  afterEach(() => {
    vi.unstubAllGlobals()
    vi.unstubAllEnvs()
  })

  it("reads back what it saved, for the right kind only", async () => {
    await savePage("/shop", "catalogue", { products: ["Honey"] })
    expect(await readPage("/shop", "catalogue")).toEqual({
      products: ["Honey"],
    })
    expect(await readPage("/shop", "product")).toBeNull()
    expect(await readPage("/missing", "catalogue")).toBeNull()
  })

  it("ignores an entry a previous build saved", async () => {
    await savePage("/shop", "catalogue", { products: [] })
    vi.stubEnv("NEXT_PUBLIC_BUILD_ID", "b2")
    expect(await readPage("/shop", "catalogue")).toBeNull()
  })

  it("prunes stale entries from the store", async () => {
    await savePage("/fresh", "catalogue", 1)
    idb.rows.set("/stale", {
      kind: "catalogue",
      data: 1,
      savedAt: 0,
      build: "b1",
    })
    await prunePages()
    expect([...idb.rows.keys()]).toEqual(["/fresh"])
  })

  it("fails silently when IndexedDB is missing or throws", async () => {
    vi.stubGlobal("indexedDB", undefined)
    await expect(savePage("/shop", "catalogue", 1)).resolves.toBeUndefined()
    await expect(readPage("/shop", "catalogue")).resolves.toBeNull()
    await expect(prunePages()).resolves.toBeUndefined()
    vi.stubGlobal("indexedDB", {
      open: () => {
        throw new Error("blocked")
      },
    })
    await expect(readPage("/shop", "catalogue")).resolves.toBeNull()
  })
})
