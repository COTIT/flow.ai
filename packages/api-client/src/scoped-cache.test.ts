import { describe, it, expect, vi } from "vitest"
import { QueryClient, dehydrate } from "@tanstack/react-query"
import { scopedPersister, cacheOwner, idbPersister } from "./query-persist"

const scope = cacheOwner("build", "u", "w", ["read", "view"])
const now = Date.now()
const allowed = (key: readonly unknown[]) => key[0] === "/workspace/w/attention"
function fixture() {
  const client = new QueryClient()
  client.setQueryData(["/workspace/w/attention"], { data: { value: 2 } })
  client.setQueryData(["/workspace/b/attention"], { data: { value: 9 } })
  return { buster: scope, timestamp: now, clientState: dehydrate(client) }
}
describe("authorized cache", () => {
  it("binds the snapshot to the build, member, workspace and effective rights", () => {
    expect(scope).toBe(cacheOwner("build", "u", "w", ["view", "read"]))
    for (const owner of [
      cacheOwner("old", "u", "w", ["read", "view"]),
      cacheOwner("build", "other", "w", ["read", "view"]),
      cacheOwner("build", "u", "b", ["read", "view"]),
      cacheOwner("build", "u", "w", ["read"]),
    ])
      expect(owner).not.toBe(scope)
  })
  it("rejects stale, corrupt, mismatched or abandoned restores and any mutations", async () => {
    const saved = fixture()
    let active = true
    const cache = scopedPersister(allowed, () => active)
    const read = vi
      .spyOn(idbPersister, "restoreClient")
      .mockResolvedValue(saved)
    try {
      const restored = await cache.restoreClient()
      expect(restored?.clientState.queries).toHaveLength(1)
      expect(restored?.clientState.mutations).toEqual([])
      saved.clientState.queries[0]!.state.dataUpdatedAt = now - 86400001
      expect((await cache.restoreClient())?.clientState.queries).toHaveLength(0)
      read.mockResolvedValueOnce({} as typeof saved)
      expect(await cache.restoreClient()).toBeUndefined()
      const pending = cache.restoreClient()
      active = false
      expect(await pending).toBeUndefined()
    } finally {
      read.mockRestore()
    }
  })
  it("falls back to memory if storage is unavailable", async () => {
    const cache = scopedPersister(allowed, () => true)
    await expect(cache.restoreClient()).resolves.toBeUndefined()
    await expect(cache.removeClient()).resolves.toBeUndefined()
  })
})

it("drops stale data on forbidden and missing responses, retains it after a transient error", async () => {
  const { protectReads } = await import("./query-persist")
  const client = new QueryClient()
  const stop = protectReads(client)
  for (const status of [503, 403, 404]) {
    const queryKey = ["/workspace/w/attention"]
    client.setQueryData(queryKey, 42)
    await client
      .fetchQuery({
        queryKey,
        retry: false,
        queryFn: async () => {
          throw { response: { status } }
        },
      })
      .catch(() => {})
    expect(client.getQueryData(queryKey)).toBe(status === 503 ? 42 : undefined)
  }
  stop()
})
