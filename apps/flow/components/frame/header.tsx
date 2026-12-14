"use client"

import { useState } from "react"
import { useTranslations } from "next-intl"

import { useLogout, useSession } from "@sayla/api-client/auth"
import {
  useUsersMe,
  useUsersWorkspaces,
} from "@sayla/api-client/endpoints/users"
import { sessionStore } from "@sayla/api-client/session"
import { ConfirmDialog } from "@sayla/ui/components/confirm-dialog"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@sayla/ui/components/select"
import { useVoice } from "@sayla/voice/components/provider"
import type { SessionPhase } from "@sayla/voice/lib/presentation"
import { settleWithin } from "@/lib/settle"
import { Navigation } from "./navigation"
import { useWorkspaceSwitch } from "./use-workspace-switch"

/** How long logout waits for the voice session to end with the still-valid login. */
const END_VOICE_MS = 3000

/** The workspaces this login may switch to: the API's list, limited to the login's own ids. */
export function useWorkspaceChoices() {
  const token = useSession((s) => s.token)
  const ids = useSession((s) => s.workspaceIds)
  const query = useUsersWorkspaces({ query: { enabled: Boolean(token) } })
  const choices = (query.data?.data ?? []).filter((w) => ids.includes(w.id))
  return { query, choices }
}

export function Header({
  phase,
  children,
}: {
  phase: SessionPhase["phase"]
  children: React.ReactNode
}) {
  const t = useTranslations()
  const logout = useLogout()
  const voice = useVoice()
  const [leaving, setLeaving] = useState(false)
  const user = useUsersMe().data?.data.user
  const workspaceId = useSession((s) => s.workspaceId)
  const { choices } = useWorkspaceChoices()
  const current = choices.find((w) => w.id === workspaceId)
  const [asking, setAsking] = useState(false)
  const live =
    voice.connected ||
    voice.starting ||
    voice.upgrading ||
    Boolean(voice.review)
  const signOut = async () => {
    setLeaving(true)
    // End the voice session while the login still works; a hung end never blocks logout.
    await settleWithin(
      // A throw inside end() becomes a rejection here, so logout still runs.
      Promise.resolve().then(() => voice.end()),
      END_VOICE_MS
    )
    logout.mutate(undefined,{onError:()=>setLeaving(false)})
  }
  return (
    <>
      {logout.isError?<p role="alert">{t("common.error")}</p>:null}
      <a
        href="#flow-content"
        className="sr-only z-50 rounded-xl bg-foreground px-4 py-3 text-sm text-background focus:not-sr-only focus:absolute focus:top-3 focus:left-3 focus:flex focus:min-h-11 focus:items-center"
      >
        {t("shell.skipToContent")}
      </a>
      <Navigation
        picker={
          <WorkspacePicker className="max-w-36 min-w-0 max-sm:max-w-24" />
        }
        user={user?.name}
        workspace={current?.display_name}
        phase={phase}
        disabled={leaving || logout.isPending}
        onLogout={() => {
          if (live) setAsking(true)
          else void signOut()
        }}
      >
        {children}
      </Navigation>
      <ConfirmDialog
        open={asking}
        onOpenChange={setAsking}
        title={t("shell.signOutTitle")}
        description={t("shell.signOutText")}
        confirm={t("common.logout")}
        cancel={t("shell.signOutStay")}
        onConfirm={() => void signOut()}
      />
    </>
  )
}

/** Shown only with more than one workspace to choose from (header, and home's business line). */
export function WorkspacePicker({
  from = "header",
  label,
  className = "min-h-11 max-w-48",
}: {
  from?: "header" | "home"
  label?: string
  className?: string
}) {
  const t = useTranslations()
  const workspaceId = useSession((s) => s.workspaceId)
  const { choices } = useWorkspaceChoices()
  const { trigger, said, remember } = useWorkspaceSwitch(workspaceId, from) // P9-3
  if (choices.length < 2) return null
  const options = choices.map((w) => ({ value: w.id, label: w.display_name }))
  return (
    <>
      <p role="status" className="sr-only">
        {said}
      </p>
      <Select
        items={options}
        value={workspaceId}
        onValueChange={(v) => {
          if (!v) return
          remember(v, options.find((o) => o.value === v)?.label ?? "")
          sessionStore.getState().selectWorkspace(v)
        }}
      >
        <SelectTrigger
          ref={trigger}
          aria-label={label ?? t("common.workspace")}
          className={className}
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {options.map((o) => (
            <SelectItem
              key={o.value}
              value={o.value}
              // A visible ring on the focused option (a background alone is not seen, P9-2).
              className="min-h-11 focus:ring-2 focus:ring-(--gold) focus:ring-inset"
            >
              {o.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </>
  )
}
