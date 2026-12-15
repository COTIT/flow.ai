"use client"

import { useState } from "react"
import Link from "next/link"
import { useLocale, useTranslations } from "next-intl"
import { useMutation, useQueryClient } from "@tanstack/react-query"

import {
  getAttentionPrioritiesQueryKey,
  getAttentionSummaryQueryKey,
  attentionMarksSet,
} from "@sayla/api-client/endpoints/attention"
import type { PriorityGroup } from "@sayla/api-client/model"
import { Button, buttonVariants } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"
import { formatDateTime, formatQty } from "@sayla/ui/lib/format"
import { usePriorities, useWorkspace } from "@/lib/use-scene-data"
import { useSyncGuard } from "@/lib/use-sync-guard"
import { DataState, Restricted } from "./data-state"
import { RecordTable, type RowAction } from "./record-table"
import { useOpenInOffice } from "./row-steps"
import { eventLabel, fieldName } from "@sayla/voice/lib/helpers"
import { Restock, useStockAccess, type Product } from "./restock"
import type { RegistryProps } from "./types"

/** The Office page that deals with one item of a kind (its record, or the list). */
const OFFICE: Partial<Record<string, (ref: string) => string>> = {
  "shipping.blocked": (ref) => `/orders/${ref}`,
  "invoices.delivery": (ref) => `/invoices/${ref}`,
  "orders.open": (ref) => `/orders/${ref}`,
  "invoices.overdue": (ref) => `/invoices/${ref}`,
  "lots.quarantined": (ref) => `/lots/${ref}`,
  "till.open_shifts": () => "/till/shifts",
  "webhooks.failed": () => "/settings/webhooks",
  "shipping.stale": (ref) => `/orders/${ref}`,
  "shipping.exception": (ref) => `/orders/${ref}`,
  "shipping.webhook": () => "/settings/shipping",
}

/** Where "Review" goes for a kind; kinds without a scene get no review link. */
export const REVIEW: Partial<Record<string, string>> = {
  "stock.below_minimum": "/scenes/stock",
  "orders.open": "/scenes/orders",
  "shipping.stale": "/scenes/orders",
  "shipping.exception": "/scenes/orders",
}

type Mark =
  | { state: "acknowledged" }
  | { state: "snoozed"; snooze: "until_tomorrow" | "seven_days" }

export function PriorityRows({
  group,
  source = "scene",
}: {
  group: Pick<PriorityGroup, "items" | "actions" | "kind" | "impact" | "count">
  source?: "scene" | "stock" | "chat"
}) {
  const labels = useTranslations("voice.results")
  const access = useStockAccess()
  const [editing, setEditing] = useState<Product[]>([])
  const [links, setLinks] = useState<Map<string, string>>(new Map())
  const t = useTranslations("scenes")
  const locale = useLocale()
  const ws = useWorkspace()
  const client = useQueryClient()
  const once = useSyncGuard()

  const office = useOpenInOffice()
  const can = (action: string) => group.actions.includes(action)
  const [ids, setIds] = useState<string[]>([])
  const restock =
    group.kind === "stock.below_minimum" &&
    can("adjust") &&
    (access.set || access.add)
  const destination = (id: string) => {
    const path = OFFICE[group.kind]?.(id)
    return path ? office(path) : undefined
  }
  const eligible = group.items.filter(
    (i) =>
      restock ||
      destination(i.ref_id)?.href ||
      can("snooze") ||
      (can("acknowledge") && !i.acknowledged)
  )
  const selected = eligible.filter((i) => ids.includes(i.ref_id))
  const all = selected.length === eligible.length
  const itemName = (item: PriorityGroup["items"][number]) => {
    if (group.kind !== "webhooks.failed") return item.label
    const label = eventLabel(item.label, labels)
    return item.since && Number.isFinite(Date.parse(item.since))
      ? `${label} · ${formatDateTime(item.since, locale)}`
      : label
  }
  const destinations = new Map<string, string>()
  for (const item of selected) {
    const href = destination(item.ref_id)?.href
    if (href && !destinations.has(href)) destinations.set(href, itemName(item))
  }
  function openSelected() {
    // noopener can return null even on success. Always offer safe fallback links.
    for (const href of destinations.keys())
      window.open(href, "_blank", "noopener,noreferrer")
    setLinks(destinations)
  }
  const mark = useMutation({
    mutationFn: async ({
      targets,
      data,
    }: {
      targets: string[]
      data: Mark
    }) => {
      // Priorities returns at most five rows. Refresh once after all writes settle.
      const results = await Promise.allSettled(
        targets.map((ref_id) =>
          attentionMarksSet(ws, { kind: group.kind, ref_id, ...data })
        )
      )
      return targets.filter((_, i) => results[i]?.status === "rejected")
    },
    onSuccess: (failed) => {
      setIds((current) => current.filter((id) => failed.includes(id)))
    },
    onSettled: () =>
      Promise.all([
        client.invalidateQueries({
          queryKey: getAttentionPrioritiesQueryKey(ws),
        }),
        client.invalidateQueries({ queryKey: getAttentionSummaryQueryKey(ws) }),
      ]),
  })
  const send = (data: Mark, targets = selected.map((i) => i.ref_id)) =>
    void once(() => mark.mutateAsync({ targets, data }).catch(() => null))
  const choose = (next: string[]) => {
    setLinks(new Map())
    mark.reset()
    setIds(next)
  }
  const failures = mark.isError
    ? mark.variables.targets.length
    : mark.data?.length
  const checkClass = "size-4 shrink-0 accent-primary"
  const review = REVIEW[group.kind]
  const kindKey = `noticed.kind.${group.kind.replace(".", "_")}`
  const heading = t.has(kindKey)
    ? t(kindKey, { count: group.count })
    : fieldName(group.kind)
  // Columns follow what the API returns for the group: quantities only where it sends them.
  const quantities = group.items.some(
    (i) => i.available !== null && i.minimum !== null
  )
  const qty = (n: string | null) => (n === null ? "" : formatQty(n, locale))
  return (
    <li
      id={source === "scene" ? "priority-" + group.kind : undefined}
      data-group={source === "scene" ? group.kind : undefined}
      className="flex flex-col gap-3 rounded-2xl border bg-card p-4 @max-[519px]:border-0 @max-[519px]:bg-transparent @max-[519px]:p-0 @min-[940px]:p-5"
    >
      {/* One title row: the title (and what it affects) left, the way to act right. */}
      {source !== "stock" ? (
        <div className="flex flex-wrap items-start gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="font-semibold">{heading}</h2>
            {group.impact.open_orders ? (
              <p className="text-xs text-muted-foreground">
                {t("noticed.affects", { count: group.impact.open_orders })}
              </p>
            ) : null}
          </div>
          {/* Lists board: the way to act sits in the group's header row, never under the list. */}
          {review && can("review") ? (
            <Link
              href={review}
              className={buttonVariants({
                variant: "outline",
                size: "sm",
                className: "min-h-11 shrink-0 rounded-full",
              })}
            >
              {t(
                group.kind === "orders.open"
                  ? "noticed.reviewOrders"
                  : "noticed.reviewStock"
              )}
            </Link>
          ) : null}
        </div>
      ) : null}
      {eligible.length ? (
        <div
          role="group"
          aria-label={heading}
          className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm"
        >
          <label className="flex min-h-11 items-center gap-2 px-3 @max-[519px]:px-0">
            <input
              type="checkbox"
              className={checkClass}
              checked={all}
              ref={(node) => {
                if (node) node.indeterminate = selected.length > 0 && !all
              }}
              disabled={mark.isPending}
              onChange={() => choose(all ? [] : eligible.map((i) => i.ref_id))}
            />
            {t("noticed.selectShown", { count: eligible.length })}
          </label>
          <span role="status">
            {selected.length
              ? t("noticed.selectedCount", { count: selected.length })
              : null}
          </span>
          {selected.length ? (
            <>
              {restock ? (
                <Button
                  className="min-h-11"
                  disabled={mark.isPending}
                  onClick={() => setEditing(selected)}
                >
                  {t("rowAction.restock")}
                </Button>
              ) : null}
              {destinations.size ? (
                <Button
                  className="min-h-11"
                  disabled={mark.isPending}
                  onClick={openSelected}
                >
                  {t([...destinations.keys()].every(href => href.startsWith("/")) ? "rowAction.openInFlow" : "rowAction.openInOffice")}
                </Button>
              ) : null}
              {can("acknowledge") && selected.some((i) => !i.acknowledged) ? (
                <Button
                  className="min-h-11"
                  disabled={mark.isPending}
                  onClick={() =>
                    send(
                      { state: "acknowledged" },
                      selected
                        .filter((i) => !i.acknowledged)
                        .map((i) => i.ref_id)
                    )
                  }
                >
                  {t("noticed.acknowledge")}
                </Button>
              ) : null}
              {can("snooze") ? (
                <>
                  <Button
                    className="min-h-11"
                    variant="outline"
                    disabled={mark.isPending}
                    onClick={() =>
                      send({ state: "snoozed", snooze: "until_tomorrow" })
                    }
                  >
                    {t("noticed.untilTomorrow")}
                  </Button>
                  <Button
                    className="min-h-11"
                    variant="outline"
                    disabled={mark.isPending}
                    onClick={() =>
                      send({ state: "snoozed", snooze: "seven_days" })
                    }
                  >
                    {t("noticed.forWeek")}
                  </Button>
                </>
              ) : null}
              <Button
                className="min-h-11"
                variant="ghost"
                disabled={mark.isPending}
                onClick={() => choose([])}
              >
                {t("noticed.clearSelection")}
              </Button>
            </>
          ) : null}
        </div>
      ) : null}
      {links.size ? (
        <div className="flex flex-col text-sm" role="status">
          {t("stockEdit.openFallback")}
          {[...links].map(([href, label]) => (
            <a
              key={href}
              className="flex min-h-11 items-center underline"
              href={href}
              target="_blank"
              rel="noopener noreferrer"
            >
              {label}
            </a>
          ))}
        </div>
      ) : null}
      {editing.length ? (
        <Restock
          key={ws}
          products={editing}
          close={() => setEditing([])}
          updated={(done) =>
            setIds((prev) => prev.filter((id) => !done.includes(id)))
          }
        />
      ) : null}
      {failures ? (
        <Notice
          variant="error"
          title={t("noticed.updateFailed", { count: failures })}
        />
      ) : null}
      <RecordTable
        label={heading}
        rows={group.items}
        itemAttr={source === "stock" ? "data-row" : "data-item"}
        select={source === "stock" ? "product" : undefined}
        rowKey={(item) => item.ref_id}
        name={itemName}
        rowSelector={
          eligible.length
            ? (item, index) => (
                <label className="-mx-3 flex size-11 shrink-0 items-center justify-center">
                  <input
                    type="checkbox"
                    className={checkClass}
                    aria-label={t("noticed.selectRow", {
                      name: itemName(item),
                      row: index + 1,
                    })}
                    disabled={mark.isPending || !eligible.includes(item)}
                    checked={selected.includes(item)}
                    onChange={(e) =>
                      choose(
                        e.target.checked
                          ? [...ids, item.ref_id]
                          : ids.filter((id) => id !== item.ref_id)
                      )
                    }
                  />
                </label>
              )
            : undefined
        }
        nameLabel={t(quantities ? "table.product" : "table.item")}
        columns={
          quantities
            ? [
                {
                  key: "available",
                  label: t("available"),
                  numeric: true,
                  value: (i) => qty(i.available),
                },
                {
                  key: "minimum",
                  label: t("minimum"),
                  numeric: true,
                  value: (i) => qty(i.minimum),
                },
                {
                  key: "shortfall",
                  label: t("shortfall"),
                  numeric: true,
                  strong: true,
                  value: (i) => qty(i.shortfall),
                },
              ]
            : []
        }
        actions={(item) => {
          const markAs = (data: Mark) => send(data, [item.ref_id])
          // The item's own next step: restock it, or open it where it is dealt with.
          const step: RowAction | undefined = restock
            ? {
                key: "restock",
                label: t("rowAction.restock"),
                onSelect: () => setEditing([item]),
              }
            : destination(item.ref_id)
          const ack = can("acknowledge") && !item.acknowledged
          const later = [
            ...(ack && step
              ? [
                  {
                    key: "ack",
                    label: t("noticed.acknowledge"),
                    onSelect: () => markAs({ state: "acknowledged" as const }),
                  },
                ]
              : []),
            ...(can("snooze")
              ? [
                  {
                    key: "tomorrow",
                    label: t("noticed.snoozeTomorrow"),
                    short: t("noticed.untilTomorrow"),
                    onSelect: () =>
                      markAs({ state: "snoozed", snooze: "until_tomorrow" }),
                  },
                  {
                    key: "week",
                    label: t("noticed.snoozeWeek"),
                    short: t("noticed.forWeek"),
                    onSelect: () =>
                      markAs({ state: "snoozed", snooze: "seven_days" }),
                  },
                ]
              : []),
          ]
          // No next step: Acknowledge stays the button, as before.
          const inline =
            step ??
            (ack
              ? {
                  key: "ack",
                  label: t("noticed.acknowledge"),
                  onSelect: () => markAs({ state: "acknowledged" }),
                }
              : undefined)
          if (!inline && !later.length) return null
          return {
            disabled: mark.isPending || selected.length > 0,
            status:
              can("acknowledge") && item.acknowledged
                ? t("noticed.acknowledged")
                : undefined,
            inline,
            group: later.length
              ? {
                  label: t(step ? "noticed.later" : "noticed.snooze"),
                  items: later,
                }
              : undefined,
          }
        }}
      />
    </li>
  )
}

/** Flow noticed in full: every readable group, its items, and only the actions the API offers. */
export function AttentionPanel({ restricted }: RegistryProps) {
  const t = useTranslations("scenes")
  // Restricted: say so and never ask (an empty answer would read as "all clear").
  if (restricted) return <Restricted title={t("noticed.label")} />
  return <Priorities />
}

function Priorities() {
  const t = useTranslations("scenes")
  const query = usePriorities()
  const groups = (query.data?.data.groups ?? []).filter((g) => g.count > 0)
  return (
    <DataState
      query={query}
      empty={!groups.length}
      emptyTitle={t("noticed.calm")}
    >
      {/* The list's container: its width picks table, row-menu or card form (Lists board). */}
      <ul data-attention="" className="@container flex flex-col gap-3">
        {groups.map((g) => (
          <PriorityRows key={g.kind} group={g} />
        ))}
      </ul>
    </DataState>
  )
}
