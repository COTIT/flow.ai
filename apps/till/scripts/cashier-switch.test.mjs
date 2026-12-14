import assert from "node:assert/strict"
import { test } from "node:test"
import { loginPath } from "../lib/login-path.ts"

test("staff sign-in resumes only register screens", () => {
  for (const path of ["/drawer", "/drawer/adjust", "/queue", "/returns"])
    assert.equal(loginPath(path), path)
  for (const path of [
    null,
    "/login",
    "/setup",
    "//other.example",
    "https://other.example/",
    "/returns?next=outside",
  ])
    assert.equal(loginPath(path), "/sale")
})

test("switching cashier keeps the paired register at PIN entry after reload", async () => {
  const storage = new Map()
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => storage.set(key, value),
      removeItem: (key) => storage.delete(key),
    },
  })
  const { tillStore } = await import("../lib/till-store.ts")
  const device = { workspaceId: "shop", deviceKey: "paired" }
  tillStore.getState().pair(device)
  assert.equal(tillStore.getState().manualLogin, false)
  tillStore
    .getState()
    .signIn({ token: "browser.till.handle", staff_session: true })
  tillStore.getState().signOut()
  const { tillStore: next } = await import("../lib/till-store.ts?reload")
  await next.persist.rehydrate()
  assert.equal(next.getState().manualLogin, true)
  assert.deepEqual(next.getState().device, device)
  assert.equal(next.getState().session, null)
  next.getState().signIn({ token: "pin-session", staff_session: false })
  assert.equal(next.getState().session.token, "pin-session")
  next.getState().signOut()
  assert.equal(next.getState().manualLogin, true)
})
