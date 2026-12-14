import { createJSONStorage, persist } from "zustand/middleware"
import { createStore } from "zustand/vanilla"

import { browserEnabled, browserSessionRevoked } from "./browser"
import type { TokenResponse } from "./generated/model"

export type Session = {
  /** Cookie-bound reference for SSO, standalone bearer for legacy and farmer logins. */
  token: string | null
  /** Workspaces this login belongs to, from the login answer. */
  workspaceIds: string[]
  /** The workspace the screens show. */
  workspaceId: string | null
  /** `false` until the saved session was read back from localStorage (always `false` on the server). */
  hydrated: boolean
  /**
   * `true` when the last logout came from the backend refusing a live token (a 401), so a
   * login page can say "your session ended". Cleared by the next login; not saved.
   */
  expired: boolean
  /** An explicit logout must not carry a prior user’s URL into the next login. */
  signedOut: boolean
  signIn: (login: TokenResponse) => void
  selectWorkspace: (id: string) => void
  /** `"expired"` is for the 401 handler; a logout button calls it with nothing. */
  signOut: (reason?: "expired") => void
}

const loggedOut = { token: null, workspaceIds: [], workspaceId: null }

/**
 * One login per browser, shared by every tab (localStorage, user decision on G-auth).
 * Staff apps store a cookie binding. Standalone clients can still use bearer tokens.
 */
export const sessionStore = createStore<Session>()(
  persist(
    (set, get) => ({
      ...loggedOut,
      hydrated: false,
      expired: false,
      signedOut: false,
      signIn: (login) =>
        set({
          expired: false,
          signedOut: false,
          token: login.access_token,
          workspaceIds: login.workspace_ids,
          workspaceId: login.workspace_ids[0] ?? null,
        }),
      selectWorkspace: (id) => {
        if (get().workspaceIds.includes(id)) set({ workspaceId: id })
      },
      signOut: (reason) => {
        // Parallel calls can each get the 401: the later ones (token already gone) keep the mark.
        const expired =
          reason === "expired" && (get().expired || Boolean(get().token))
        set({ ...loggedOut, expired, signedOut: reason !== "expired" })
        // Drop the saved copy too, not just the token inside it.
        sessionStore.persist.clearStorage()
      },
    }),
    {
      name: "genesy.session",
      storage: createJSONStorage(() => localStorage),
      partialize: ({ token, workspaceIds, workspaceId }) => ({
        token,
        workspaceIds,
        workspaceId,
      }),
      // Read storage after the first render, so server and browser HTML match.
      skipHydration: true,
      onRehydrateStorage: () => () => sessionStore.setState({ hydrated: true }),
    }
  )
)

/** Check a saved staff login before releasing protected screens and cached reads.
 * Standalone clients, including Field phone logins, keep their own lifecycle.
 */
export async function restoreStaffSession() {
  const app = browserEnabled("office")
    ? "office"
    : browserEnabled("flow")
      ? "flow"
      : null
  if (app) {
    const { storage, name } = sessionStore.persist.getOptions()
    const savedToken = async () => {
      try {
        const item = await storage?.getItem(name!)
        const value = (item?.state as Partial<Session> | undefined)?.token
        return typeof value === "string" ? value : null
      } catch {
        return null
      }
    }
    const token = await savedToken()
    // A pre-SSO staff bearer must sign in once through Office.
    if (
      token &&
      (!token.startsWith("browser." + app + ".") ||
        (await browserSessionRevoked(token)))
    ) {
      if (token === (await savedToken())) sessionStore.persist.clearStorage()
    }
  }
  await sessionStore.persist.rehydrate()
}

/**
 * Empties a query cache whenever the user logs out (button or a 401), so the next
 * user never sees the previous one's data. Returns the unsubscribe function.
 */
export function clearOnSignOut(cache: { clear: () => void }) {
  return sessionStore.subscribe((now, before) => {
    if (before.token && before.token !== now.token) cache.clear()
  })
}
