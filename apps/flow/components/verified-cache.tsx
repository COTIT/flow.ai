"use client"

import { askFlowContext } from "@sayla/api-client/ask-flow"
import { useCallback, useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { useUsersMe } from "@sayla/api-client/endpoints/users"
import { cacheOwner } from "@sayla/api-client/query-persist"
import { AuthorizedCache } from "@sayla/api-client/query-provider"
import { Notice } from "@sayla/ui/components/notice"
import { EmptyState } from "@sayla/ui/components/empty-state"
import { Button } from "@sayla/ui/components/button"
import { sessionStore } from "@sayla/api-client/session"
import { PendingNavigation } from "./frame/navigation"
import { useWorkspaceChoices } from "./frame/header"
import { savedRead } from "@/lib/cache"
import { useWorkspace } from "@/lib/use-scene-data"

/** These two reads use the in-memory client, outside the restoration boundary. */
export function VerifiedCache({ children }: { children: React.ReactNode }) {
  const t = useTranslations()
  const me = useUsersMe()
  const { query: workspaces, choices } = useWorkspaceChoices()
  const ws = useWorkspace()
  const allow = useCallback(
    (key: readonly unknown[]) => savedRead(ws, key),
    [ws]
  )
  const user = me.data?.data.user
  const [requested, consume] = useState(() =>
    typeof window !== "undefined"
      ? askFlowContext(location.hash)?.workspace
      : null
  )
  const target =
    requested && choices.some((w) => w.id === requested) ? requested : null
  useEffect(() => {
    if (target && target !== ws) sessionStore.getState().selectWorkspace(target)
  }, [target, ws])
  // Consume once, so choosing a different workspace later remains possible.
  if (requested && workspaces.data && (!target || target === ws)) consume(null)
  if (target && target !== ws) return <p role="status">{t("common.loading")}</p>
  const current = choices.find((w) => w.id === ws)
  if ((!user || !workspaces.data) && (me.isPaused || workspaces.isPaused))
    return <p role="status">{t("flow.loadFailedOffline")}</p>
  if ((me.isError && !user) || (workspaces.isError && !workspaces.data))
    return (
      <Notice
        variant="error"
        title={t("flow.error")}
        action={
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              void me.refetch()
              void workspaces.refetch()
            }}
          >
            {t("flow.retry")}
          </Button>
        }
      />
    )
  if (workspaces.data && !choices.length)
    return (
      <EmptyState
        title={t("flow.noWorkspace")}
        description={t("flow.noWorkspaceText")}
      />
    )
  if (workspaces.data && !current)
    return (
      <div className="flex flex-col gap-2">
        <h1 className="font-semibold">{t("flow.chooseWorkspace")}</h1>
        <p className="text-sm text-muted-foreground">
          {t("flow.chooseWorkspaceText")}
        </p>
        {choices.map((w) => (
          <Button
            key={w.id}
            variant="outline"
            className="justify-start"
            onClick={() => sessionStore.getState().selectWorkspace(w.id)}
          >
            {w.display_name}
          </Button>
        ))}
      </div>
    )
  if (!user || !workspaces.data) {
    const loading = <p role="status">{t("common.loading")}</p>
    return current ? (
      <PendingNavigation workspace={current.display_name}>
        {loading}
      </PendingNavigation>
    ) : (
      loading
    )
  }
  const permissions = user.permissions.find(
    (p) => p.workspace === ws
  )?.permissions
  const build = process.env.NEXT_PUBLIC_BUILD_ID
  if (!permissions || !build) return children
  const owner = cacheOwner(build, user.id, ws, permissions)
  return (
    <AuthorizedCache key={owner} owner={owner} allow={allow}>
      {children}
    </AuthorizedCache>
  )
}
