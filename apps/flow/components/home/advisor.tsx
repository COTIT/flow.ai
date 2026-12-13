"use client"

import { useState } from "react"
import { useTranslations } from "next-intl"
import { useStore } from "zustand"
import { useRights } from "@verzo/api-client/rights"
import { useUsersList } from "@verzo/api-client/endpoints/users"
import {
  useAttentionAdvisor,
  useAttentionAdvisorUpdate,
} from "@verzo/api-client/endpoints/attention"
import { useVoice } from "@verzo/voice/components/provider"
import { Button, buttonVariants } from "@verzo/ui/components/button"
import { useWorkspace } from "@/lib/use-scene-data"
import { dockAsk } from "@/lib/pills"

const routes: Record<string, string> = {
  loss: "/accounting/reports",
  decline: "/accounting/reports",
  expenses: "/accounting/reports",
  exceptions: "/payments",
  overdue: "/invoices",
  stock: "/stock/negative",
  count: "/stock",
  idle: "/stock",
  supplier: "/purchases",
  margin: "/products",
  discount: "/orders",
  returns: "/orders",
  concentration: "/accounting/reports",
  payables: "/accounting",
}

export function AdvisorCard() {
  const workspace = useWorkspace()
  const { may, read } = useRights()
  const { resolveHref, review } = useVoice()
  const ask = useStore(dockAsk, (s) => s.ask)
  const t = useTranslations("advisor")
  const [all, setAll] = useState(false)
  const [page, setPage] = useState(1)
  const allowed =
    read &&
    Boolean(workspace) &&
    (["invoice.list", "accounting.read", "stock.list"].some(may) ||
      (may("purchaseorder.list") && may("purchaseorder.get")))
  const query = useAttentionAdvisor(workspace, {
    query: {
      enabled: allowed,
      retry: false,
      refetchOnWindowFocus: "always",
      gcTime: 0,
      refetchInterval: 300000,
      refetchIntervalInBackground: false,
      staleTime: 60000,
    },
  })
  const data = allowed && !query.isError ? query.data?.data : undefined
  const members = useUsersList(
    workspace,
    { page },
    {
      query: {
        enabled: !!data?.can_assign && may("workspace_admin"),
        retry: false,
      },
    }
  )
  const save = useAttentionAdvisorUpdate({
    mutation: {
      onSettled: async () => {
        await query.refetch()
      },
    },
  })
  if (!data) return null
  const visible = data.items.filter(
    (item) =>
      item.status !== "resolved" &&
      (!item.snoozed_until || item.snoozed_until <= data.generated_at)
  )
  const items = all ? data.items : visible.slice(0, 5)
  return (
    <section
      aria-labelledby="advisor-label"
      className="flex w-full flex-col gap-3 rounded-2xl border bg-card/70 p-4 text-left"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="advisor-label" className="font-semibold">
          {t("title")}
        </h2>
        <Button
          variant="outline"
          size="sm"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {t("refresh")}
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">
        {t("dates", { start: data.from, end: data.to_exclusive })}
      </p>
      {may("accounting.read") && (
        <p>
          {data.profit != null
            ? t("profit", { value: data.profit, currency: data.currency ?? "" })
            : t("unknown")}
        </p>
      )}
      {data.outlook?.map((row) => (
        <details key={row.currency} className="text-sm">
          <summary className="cursor-pointer py-2 font-medium">
            {t("outlook")} · {row.currency}
          </summary>
          {row.expected_net != null && (
            <p>
              {t("scheduled", {
                incoming: row.incoming ?? "—",
                outgoing: row.outgoing ?? "—",
                net: row.expected_net,
              })}
            </p>
          )}
          {row.late_payments != null && (
            <p>{t("collected", { amount: row.late_payments })}</p>
          )}
          {row.return_percent != null && (
            <p>
              {t("rate", {
                current: row.return_percent,
                prior: row.previous_return_percent ?? "—",
              })}
            </p>
          )}
        </details>
      ))}
      {data.drivers?.length > 0 && (
        <details>
          <summary className="cursor-pointer py-2 text-sm font-medium">
            {t("drivers")}
          </summary>
          <ul className="grid gap-2 text-sm">
            {data.drivers.map((driver) => (
              <li key={driver.account_id}>
                <strong>{driver.account}</strong> ·{" "}
                {t(driver.expense ? "increased" : "decreased")} {data.currency}{" "}
                {driver.adverse_change}
                <p className="text-muted-foreground tabular-nums">
                  {driver.previous} → {driver.current}
                </p>
              </li>
            ))}
          </ul>
        </details>
      )}
      {save.isError && <p role="alert">{t("error")}</p>}
      {!items.length && <p>{t("empty")}</p>}
      {items.map((item) => {
        const href = resolveHref(
          item.kind === "overdue" && item.reference && may("invoice.view")
            ? "/invoices/" + item.reference
            : (routes[item.kind] ?? "")
        )
        const action = (
          status: string,
          assignee?: string,
          due?: string,
          stock_check?: string
        ) =>
          save.mutate({
            workspace,
            data: {
              key: item.key,
              version: item.version,
              status,
              assignee,
              due,
              stock_check,
            },
          })
        const person = members.data?.data.find((m) => m.id === item.assignee)
        return (
          <article key={item.key} className="grid gap-2 border-t pt-3 text-sm">
            <h3 className="font-semibold">
              {t(item.kind)}{" "}
              {item.amount != null && (
                <span className="whitespace-nowrap tabular-nums">
                  {item.currency} {item.amount}
                </span>
              )}
            </h3>
            <p>{t(item.kind + "Action")}</p>
            <p className="text-muted-foreground">
              {t(
                item.kind === "count" && item.status === "resolved"
                  ? "countDone"
                  : item.status
              )}{" "}
              {person?.name} {item.due}{" "}
              {item.snoozed_until &&
                item.snoozed_until > data.generated_at &&
                t("paused")}
            </p>
            <details>
              <summary className="cursor-pointer py-2">{t("evidence")}</summary>
              <p>{t("records", { count: item.records })}</p>
              {item.baseline != null && (
                <p>
                  {t(item.kind === "concentration" ? "total" : "prior")}{" "}
                  {item.currency} {item.baseline}
                </p>
              )}
              {item.reference && (
                <p className="break-all">
                  {t("reference")} {item.reference}
                </p>
              )}
              {ask && !review && (
                <Button
                  variant="outline"
                  onClick={() => ask(t("explain", { finding: t(item.kind) }))}
                >
                  {t("explainButton")}
                </Button>
              )}
            </details>
            <div className="flex flex-wrap gap-2">
              {href && (
                <a
                  className={buttonVariants({ variant: "outline" })}
                  href={href}
                >
                  {t("handle")}
                </a>
              )}
              {item.can_update &&
                (item.status === "resolved"
                  ? ["open"]
                  : ["in_progress", "snooze", "resolved"]
                )
                  .filter((s) => s !== item.status)
                  .map((s) => (
                    <Button
                      key={s}
                      variant="outline"
                      disabled={save.isPending}
                      onClick={() => action(s)}
                    >
                      {t("do" + s)}
                    </Button>
                  ))}
            </div>
            {data.can_assign &&
              item.kind !== "count" &&
              item.status !== "resolved" && (
                <details>
                  <summary className="cursor-pointer py-2">
                    {t("assign")}
                  </summary>
                  <form
                    className="flex flex-wrap items-end gap-2"
                    onSubmit={(e) => {
                      e.preventDefault()
                      const fields = new FormData(e.currentTarget)
                      action(
                        "assigned",
                        String(fields.get("member")),
                        String(fields.get("due")) || undefined,
                        fields.has("check")
                          ? (item.reference ?? undefined)
                          : undefined
                      )
                    }}
                  >
                    <label>
                      {t("member")}
                      <select
                        name="member"
                        required
                        className="block max-w-full rounded border bg-background p-2"
                        defaultValue=""
                      >
                        <option value="" disabled>
                          {t("choose")}
                        </option>
                        {members.data?.data
                          .filter((m) => m.active)
                          .map((m) => (
                            <option key={m.id} value={m.id}>
                              {m.name}
                            </option>
                          ))}
                      </select>
                    </label>
                    <label>
                      {t("due")}
                      <input
                        type="date"
                        name="due"
                        className="block rounded border p-2"
                      />
                    </label>
                    {item.reference &&
                      ["stock", "idle", "supplier", "margin"].includes(
                        item.kind
                      ) && (
                        <label className="flex gap-2">
                          <input type="checkbox" name="check" />
                          {t("checkOnly")}
                        </label>
                      )}
                    <Button
                      type="submit"
                      disabled={save.isPending || !members.data}
                    >
                      {t("assign")}
                    </Button>
                  </form>
                  {members.isError && <p role="alert">{t("error")}</p>}
                  {page > 1 && (
                    <Button variant="ghost" onClick={() => setPage(page - 1)}>
                      {t("previous")}
                    </Button>
                  )}
                  {members.data && page < members.data.meta.last_page && (
                    <Button variant="ghost" onClick={() => setPage(page + 1)}>
                      {t("next")}
                    </Button>
                  )}
                </details>
              )}
          </article>
        )
      })}
      {data.items.length > 5 || data.items.length !== visible.length ? (
        <Button
          variant="outline"
          aria-expanded={all}
          onClick={() => setAll(!all)}
        >
          {all ? t("less") : t("all", { count: data.items.length })}
        </Button>
      ) : null}
    </section>
  )
}
