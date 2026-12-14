"use client"

import * as React from "react"
import { usePathname, useRouter } from "next/navigation"

import { useSession } from "@sayla/api-client/auth"
import { useUsersWorkspaces } from "@sayla/api-client/endpoints/users"
import { SaylaVoiceProvider } from "@sayla/voice/components/provider"
import { AppShell } from "@/components/shell"
import { LoadError, NoAccess } from "@/components/states"
import { rightFor, useRights } from "@/lib/can"

/** Signed-in frame for every back-office screen: guard, then the glass shell. */
export default function AppLayout({ children }: { children: React.ReactNode }) {
  const router = useRouter()
  const hydrated = useSession((s) => s.hydrated)
  const token = useSession((s) => s.token)
  const signedOut = useSession((s) => s.signedOut)
  const workspaces = useUsersWorkspaces({ query: { enabled: Boolean(token) } })
  // A page whose list the member may not read: say so instead of letting it hit the API's 403.
  const right = rightFor(usePathname())
  const rights = useRights()

  React.useEffect(() => {
    if (hydrated && !token) {
      // Do not pass a previous user's location on to the next login.
      const target = signedOut
        ? "/"
        : location.pathname + location.search + location.hash
      router.replace(
        target === "/" ? "/login" : "/login?next=" + encodeURIComponent(target)
      )
    }
  }, [hydrated, token, signedOut, router])

  if (!hydrated || !token) return null

  return (
    <SaylaVoiceProvider>
      <AppShell>
        {workspaces.isError ? (
          <LoadError
            error={workspaces.error}
            onRetry={() => void workspaces.refetch()}
          />
        ) : null}
        {!right || rights.may(right) ? (
          children
        ) : rights.read ? (
          <NoAccess />
        ) : null}
      </AppShell>
    </SaylaVoiceProvider>
  )
}
