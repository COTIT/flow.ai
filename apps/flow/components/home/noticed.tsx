"use client"
import { eventLabel, fieldName } from "@sayla/voice/lib/helpers"
import Link from "next/link"
import { useEffect, useRef, useState } from "react"
import { useLocale, useTranslations } from "next-intl"
import {
  Bell,
  ChevronRight,
  Clock3,
  Package,
  Truck,
  FileSpreadsheet,
  TriangleAlert,
} from "lucide-react"
import { formatMoney } from "@sayla/ui/lib/money"
import {
  useLiveAttention,
  usePriorities,
  useWorkspace,
} from "@/lib/use-scene-data"
import type { PriorityGroup } from "@sayla/api-client/model"

function visible(groups: PriorityGroup[] = []) {
  return groups.filter((g) => !g.snoozed && g.open_count > 0)
}

// Compare successful snapshots within the same workspace. Acknowledgement,
// snoozing and a lower count must not generate another notification.
export function useNotices() {
  useLiveAttention()
  const query = usePriorities(true)
  const groups = visible(query.isSuccess ? query.data.data.groups : [])
  const t = useTranslations("scenes.noticed")
  const ws = useWorkspace()
  const [notice, setAlert] = useState({ ws: "", text: "" })
  const previous = useRef<{ ws: string; groups: PriorityGroup[] } | null>(null)
  const data = query.isSuccess ? query.data.data : null
  useEffect(() => {
    if (!data) return
    const before = previous.current
    const next = visible(data.groups)
    previous.current = { ws, groups: next }
    const changed =
      before?.ws === ws &&
      next.find((group) => {
        const old = before.groups.find((g) => g.kind === group.kind)
        return (
          !old ||
          old.open_count < group.open_count ||
          (old.open_count === group.open_count &&
            group.headline_ref &&
            !old.items.some((i) => i.ref_id === group.headline_ref) &&
            old.headline_ref !== group.headline_ref)
        )
      })
    const key = changed ? "kind." + changed.kind.replace(".", "_") : ""
    const text =
      changed && t.has(key)
        ? t(key, { count: changed.open_count })
        : changed
          ? t("headline", { count: next.length })
          : ""
    const timer = setTimeout(() => setAlert({ ws, text }), 0)
    const end = setTimeout(() => setAlert({ ws, text: "" }), 12000)
    return () => {
      clearTimeout(timer)
      clearTimeout(end)
    }
  }, [data, t, ws])
  return { groups, alert: data && notice.ws === ws ? notice.text : "", query }
}

function needsAttention(group: PriorityGroup) {
  return (
    Boolean(group.impact.open_orders) ||
    group.kind === "invoices.overdue" ||
    group.kind.startsWith("shipping.") ||
    group.kind === "invoices.delivery" ||
    group.kind === "webhooks.failed" ||
    group.kind === "lots.quarantined"
  )
}

function Priority({ group: g }: { group: PriorityGroup }) {
  const t = useTranslations()
  const locale = useLocale()
  const item = g.items[0]
  const money = item?.money
  const labels = useTranslations("voice.results")
  const key = "scenes.noticed.kind." + g.kind.replace(".", "_")
  const overdue = g.kind === "invoices.overdue"
  const issue = needsAttention(g)
  const Icon =
    overdue || g.kind === "invoices.delivery"
      ? FileSpreadsheet
      : g.kind === "orders.open" || g.kind.startsWith("shipping.")
        ? Truck
        : g.kind === "stock.below_minimum"
          ? Package
          : issue
            ? TriangleAlert
            : Bell
  const date = overdue && item?.since ? new Date(item.since) : null
  const dateLabel =
    date && Number.isFinite(date.getTime())
      ? date.toLocaleDateString(locale, {
          dateStyle: "medium",
          timeZone: "UTC",
        })
      : null
  return (
    <Link
      className="sf-row"
      href={"/scenes/noticed#priority-" + encodeURIComponent(g.kind)}
      prefetch={false}
      data-issue={issue}
    >
      <span>
        <Icon />
      </span>
      <div>
        <strong>
          {t.has(key) ? t(key, { count: g.open_count }) : fieldName(g.kind)}
        </strong>
        <small>
          {[
            item && g.kind === "webhooks.failed"
              ? eventLabel(item.label, labels)
              : item?.label,
            money &&
              formatMoney(money.amount, money.decimals, money.currency, locale),
            g.impact.open_orders
              ? t("scenes.noticed.impact", { count: g.impact.open_orders })
              : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        </small>
      </div>
      <em>
        {dateLabel ? (
          <>
            <Clock3 />
            {t("design.due", { date: dateLabel })}
          </>
        ) : (
          t("design.review")
        )}
      </em>
      <ChevronRight />
    </Link>
  )
}
export function Noticed() {
  const t = useTranslations()
  const query = usePriorities()
  const groups = visible(query.isSuccess ? query.data.data.groups : [])
  if (!query.data && !query.isError) return null
  return (
    <section className="sf-notices" aria-label={t("scenes.noticed.label")}>
      <div className="sf-heading">
        <h2 id="flow-noticed-label">
          {t("design.attention")}{" "}
          {query.isSuccess && <small>{groups.length}</small>}
        </h2>
        <Link aria-label={t("scenes.noticed.review")} href="/scenes/noticed">
          {t("design.all")} <ChevronRight />
        </Link>
      </div>
      {query.isError ? (
        <button onClick={() => void query.refetch()}>
          {t("flow.error")} · {t("flow.retry")}
        </button>
      ) : !groups.length ? (
        <p>{t("scenes.noticed.calm")}</p>
      ) : null}
      {groups
        .filter((group, index) => index < 3 || needsAttention(group))
        .map((g) => (
          <Priority key={g.kind} group={g} />
        ))}
    </section>
  )
}
