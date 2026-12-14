"use client"

import { RefreshStatus } from "@sayla/ui/components/refresh-status"
import { useFormatter, useTranslations } from "next-intl"

/** The parts of a TanStack query result the stamp reads. */
export type Fresh = {
  isPending: boolean
  isFetching: boolean
  isError: boolean
  dataUpdatedAt: number
}

/**
 * Top-right of a list or record: a small spinner while saved data is being refreshed behind it,
 * then when the shown data last came from the server. Nothing on a first load (the skeleton shows).
 */
export function Freshness({ query }: { query: Fresh }) {
  const t = useTranslations("states")
  const format = useFormatter()
  if (query.isPending) return null
  if (query.isFetching)
    return (
      <span data-testid="freshness">
        <RefreshStatus label={t("updating")} />
      </span>
    )
  if (query.isError || !query.dataUpdatedAt) return null
  const at = new Date(query.dataUpdatedAt)
  const today = at.toDateString() === new Date().toDateString()
  return (
    <span
      data-testid="freshness"
      className="text-[13px] text-muted-foreground tabular-nums"
    >
      {t("updated", {
        time: format.dateTime(
          at,
          today
            ? { hour: "2-digit", minute: "2-digit" }
            : {
                day: "numeric",
                month: "short",
                hour: "2-digit",
                minute: "2-digit",
              }
        ),
      })}
    </span>
  )
}
