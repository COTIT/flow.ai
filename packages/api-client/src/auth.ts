"use client"

import { officeRequest } from "./browser"
import { useStore } from "zustand"

import { useAuthLogin, useAuthLogout } from "./generated/auth/auth"
import { sessionStore, type Session } from "./session"

/** Reads the session in a component and re-renders when the picked part changes. */
export function useSession<T>(pick: (s: Session) => T): T {
  return useStore(sessionStore, pick)
}

/** Login mutation that keeps the token on success. */
export function useLogin() {
  return useAuthLogin({
    request: officeRequest(),
    mutation: { onSuccess: ({ data }) => sessionStore.getState().signIn(data) },
  })
}

/** A linked sign-out must reach the server before this browser can be handed over. */
export function useLogout() {
  // The query cache is emptied by clearOnSignOut, wired in QueryProvider.
  return useAuthLogout({
    mutation: {
      networkMode: "always",
      onMutate: () => sessionStore.getState().token,
      onSettled: (_data, error, _args, previous) => {
        const current = sessionStore.getState()
        if (
          current.token !== previous ||
          (error && current.token?.startsWith("browser."))
        )
          return
        current.signOut()
      },
    },
    request: { timeout: 10000 },
  })
}
