"use client"

import * as React from "react"
import { useRouter } from "next/navigation"
import { useQueryClient } from "@tanstack/react-query"

import { browserEnabled } from "@sayla/api-client/browser"
import { useSession } from "@sayla/api-client/auth"
import { sessionStore } from "@sayla/api-client/session"
import { SaylaVoiceProvider, useVoice } from "@sayla/voice/components/provider"
import { HistoryContinuity } from "@/components/history-continuity"
import { OfficeOrigin } from "@sayla/ui/components/office-origin"
import { VerifiedCache } from "./verified-cache"
import { Shell } from "@/components/shell"
import { useDraftKeeper } from "@/lib/draft-keeper"
import { flowStore } from "@/lib/flow-store"
import { flowHref } from "@/lib/links"
import { focusLoginOnArrival } from "@/lib/login-focus"
import { followOtherTabs } from "@/lib/other-tabs"
import { useOpenView } from "@/lib/use-open-view"

// Voice replies often arrive outside browser user activation. Keep the link in the call too.
function openVoicePage(href: string) {
  if (flowStore.getState().transcriptOpen || !/^https?:\/\/|^\/(?!\/)/.test(href)) return
  try {
    window.open(href, "_blank", "noopener,noreferrer")
  } catch {
    // A blocked tab must not fail the tool or end the call.
  }
}

/**
 * Signed-in frame: send a logged-out visitor to /login, then the assistant around the shell.
 * The voice provider lives here, inside (app) only, so routes outside it never reach /api/voice.
 * Its defaults (/api/voice, /voice-audio) are Flow's own proxy and audio files.
 */
export function SignedIn({
  office,
  support,
  children,
}: {
  support?: string
  office: string | null
  children: React.ReactNode
}) {
  const router = useRouter()
  const client = useQueryClient()
  const hydrated = useSession((s) => s.hydrated)
  const token = useSession((s) => s.token)
  useDraftKeeper()
  // A logout, login or workspace switch in another tab reaches this one too.
  React.useEffect(() => followOtherTabs(client), [client])

  React.useEffect(() => {
    if (!hydrated || token) return
    // After an expired login, back to the same place (the login page checks `next`); a logout by choice starts at home.
    const here =
      window.location.pathname + window.location.search + window.location.hash
    const { expired, signedOut } = sessionStore.getState()
    const back =
      (expired || (browserEnabled("flow") && !signedOut)) && here !== "/"
    focusLoginOnArrival()
    router.replace(back ? `/login?next=${encodeURIComponent(here)}` : "/login")
  }, [hydrated, token, router])

  if (!hydrated || !token) return null
  return (
    <VerifiedCache key={token}>
      <VoiceShell office={office} support={support}>
        {children}
      </VoiceShell>
    </VerifiedCache>
  )
}

function VoiceShell({
  office,
  support,
  children,
}: {
  support?: string
  office: string | null
  children: React.ReactNode
}) {
  const resolveHref = React.useCallback(
    (href: string) => flowHref(href, office, support),
    [office, support]
  )
  const openView = useOpenView() // P4: the assistant opens a scene or view by name

  return (
    <SaylaVoiceProvider
      resolveHref={resolveHref}
      openView={openView}
      openVoicePage={openVoicePage}
      historyEnabled
    >
      <HistoryContinuity />
      <BulkOutcomeRefresh />
      <OfficeOrigin value={office}>
        <Shell>{children}</Shell>
      </OfficeOrigin>
    </SaylaVoiceProvider>
  )
}

/** A voice-created run appears immediately even when the idle run list stopped polling. */
function BulkOutcomeRefresh() {
  const outcome = useVoice().outcome
  const client = useQueryClient()
  React.useEffect(() => {
    const data = outcome?.data
    if (
      data &&
      typeof data === "object" &&
      "flow_path" in data &&
      typeof data.flow_path === "string" &&
      data.flow_path.startsWith("/imports/products/")
    )
      void client.invalidateQueries({ queryKey: ["product-bulk"] })
  }, [outcome, client])
  return null
}
