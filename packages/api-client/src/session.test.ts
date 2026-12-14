import { beforeEach, describe, expect, it, vi } from "vitest"

// In-memory localStorage: vitest runs in node, which has none.
const saved = new Map<string, string>()
vi.stubGlobal("localStorage", {
  getItem: (k: string) => saved.get(k) ?? null,
  setItem: (k: string, v: string) => void saved.set(k, v),
  removeItem: (k: string) => void saved.delete(k),
})

const login = {
  access_token: "t1",
  token_type: "Bearer",
  workspace_ids: ["w1", "w2"],
}

// Fresh module per test: the store is module state.
async function load() {
  vi.resetModules()
  const { sessionStore } = await import("./session")
  await sessionStore.persist.rehydrate()
  return sessionStore
}

describe("sessionStore", () => {
  beforeEach(() => saved.clear())

  it("starts logged out", async () => {
    const store = await load()
    expect(store.getState()).toMatchObject({
      token: null,
      workspaceId: null,
      workspaceIds: [],
    })
  })

  it("keeps the token and opens the first workspace on login", async () => {
    const store = await load()
    store.getState().signIn(login)
    expect(store.getState()).toMatchObject({
      token: "t1",
      workspaceIds: ["w1", "w2"],
      workspaceId: "w1",
    })
  })

  it("switches only to a workspace the login belongs to", async () => {
    const store = await load()
    store.getState().signIn(login)

    store.getState().selectWorkspace("w2")
    expect(store.getState().workspaceId).toBe("w2")

    store.getState().selectWorkspace("someone-elses")
    expect(store.getState().workspaceId).toBe("w2")
  })

  it("drops the return path on deliberate logout only, even across provider remounts", async () => {
    const store = await load()
    store.getState().signIn(login)
    store.getState().signOut()
    await store.persist.rehydrate()
    expect(store.getState().signedOut).toBe(true)
    store.getState().signIn(login)
    expect(store.getState().signedOut).toBe(false)
    store.getState().signOut("expired")
    expect(store.getState().signedOut).toBe(false)
  })

  it("forgets everything on logout", async () => {
    const store = await load()
    store.getState().signIn(login)
    store.getState().signOut()
    expect(store.getState()).toMatchObject({
      token: null,
      workspaceId: null,
      workspaceIds: [],
    })
  })

  it("marks only a token refused by the backend as expired", async () => {
    const store = await load()
    expect(store.getState().expired).toBe(false)

    store.getState().signIn(login)
    store.getState().signOut()
    expect(store.getState().expired).toBe(false)

    store.getState().signIn(login)
    store.getState().signOut("expired")
    expect(store.getState().expired).toBe(true)

    // Nothing to expire when nobody was logged in.
    store.getState().signOut("expired")
    expect(store.getState().expired).toBe(true)
    store.getState().signIn(login)
    expect(store.getState().expired).toBe(false)
    store.getState().signOut()
    store.getState().signOut("expired")
    expect(store.getState().expired).toBe(false)
  })

  it("does not keep the expired mark across a reload", async () => {
    const store = await load()
    store.getState().signIn(login)
    store.getState().signOut("expired")
    expect((await load()).getState().expired).toBe(false)
  })

  it("survives a page reload", async () => {
    ;(await load()).getState().signIn(login)
    const reloaded = await load()
    expect(reloaded.getState()).toMatchObject({
      token: "t1",
      workspaceId: "w1",
      hydrated: true,
    })
  })

  it("removes the saved login from the browser on logout", async () => {
    const store = await load()
    store.getState().signIn(login)
    store.getState().signOut()
    expect(saved.has("genesy.session")).toBe(false)
  })

  it("empties the query cache when the user logs out, and only then", async () => {
    const store = await load()
    const { clearOnSignOut } = await import("./session")
    const cache = { clear: vi.fn() }
    clearOnSignOut(cache)

    store.getState().signIn(login)
    store.getState().selectWorkspace("w2")
    expect(cache.clear).not.toHaveBeenCalled()

    store.getState().signOut()
    expect(cache.clear).toHaveBeenCalledOnce()
  })
})

describe("restored Office login", () => {
  beforeEach(() => {
    saved.clear()
    vi.stubGlobal("window", {
      location: { origin: "https://office.genesy.app" },
    })
    return () => {
      Reflect.deleteProperty(globalThis, "window")
      vi.restoreAllMocks()
    }
  })

  it.each([
    ["old-bearer", 200, null],
    ["browser.office.abc", 401, null],
    ["browser.office.abc", 200, "browser.office.abc"],
  ] as const)(
    "checks %s before exposing cached data (status %s)",
    async (access_token, status, expected) => {
      const store = await load()
      store.getState().signIn({ ...login, access_token })
      vi.resetModules()
      const { sessionStore, restoreStaffSession } = await import("./session")
      const request = vi
        .spyOn(globalThis, "fetch")
        .mockResolvedValue(new Response(null, { status }))
      await restoreStaffSession()
      expect(sessionStore.getState().token).toBe(expected)
      expect(request).toHaveBeenCalledTimes(
        access_token.startsWith("browser.") ? 1 : 0
      )
    }
  )
})
