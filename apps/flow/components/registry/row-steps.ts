"use client"

import { useTranslations } from "next-intl"
import { useStore } from "zustand"

import { useRights } from "@sayla/api-client/rights"
import { useVoice } from "@sayla/voice/components/provider"
import { statusOf } from "@sayla/voice/lib/capabilities"
import { flowStore } from "@/lib/flow-store"
import { capability, dockAsk } from "@/lib/pills"
import type { RowAction } from "./record-table"

/**
 * Asks Sayla through the dock, as typing it would: a write comes back as the normal review
 * card, never straight to the API. Null while a review waits, without the right, or with no dock.
 */
export function useAskStep(capabilityId: string) {
  const ask = useStore(dockAsk, (s) => s.ask)
  const { may, read } = useRights()
  const held = Boolean(useVoice().review)
  const allowed = read && statusOf(capability(capabilityId), may) === "approval"
  return ask && allowed && !held ? ask : null
}

/**
 * "Ship" on an open order: asks Sayla to ship it by number. Sayla quotes (cheapest rate that keeps
 * the promise) and the buy comes back as the review card; nothing is bought from the row.
 */
export function useShip() {
  const t = useTranslations("scenes")
  const ask = useAskStep("ship_order")
  return (row: { id: string; number: string }) =>
    ask
      ? ({
          key: "ship",
          label: t("rowAction.ship"),
          onSelect: () => {
            flowStore.getState().setSelected({ type: "order", ids: [row.id] })
            ask(t("rowAction.shipAsk", { number: row.number }))
          },
        } satisfies RowAction)
      : undefined
}

/** "Open in Office" on one record (a new tab); undefined when Flow knows no Office origin. */
export function useOpenInOffice() {
  const t = useTranslations("scenes")
  const { resolveHref } = useVoice()
  return (path: string) => {
    const href = resolveHref(path)
    return href
      ? ({
          key: "office",
          label: t(href.startsWith("/") ? "rowAction.openInFlow" : "rowAction.openInOffice"),
          href,
        } satisfies RowAction)
      : undefined
  }
}
