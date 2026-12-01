"use client"

import * as React from "react"

import { Badge } from "../badge"
import { Button } from "../button"
import { EmptyState } from "../empty-state"
import { Input } from "../input"
import { Label } from "../label"
import { Notice } from "../notice"
import { Pager } from "../pager"
import { Skeleton } from "../skeleton"
import type { ConnectionView } from "../business-approvals/types"
import type {
  CrossRunView,
  CrossTemplateView,
  MatchState,
  Translate,
} from "./cross-report-types"

type Query<T> = {
  data?: T
  isPending: boolean
  isError: boolean
  error: unknown
  refetch(): unknown
}

const STATES: MatchState[] = ["unmatched", "ambiguous", "matched"]

/** A code as text from `crossReports.<group>.<code>`; unknown codes read as `unknown`. */
function word(t: Translate, group: string, code: string) {
  const key = `${group}.${code}`
  return t.has && !t.has(key) ? t(`${group}.unknown`) : t(key)
}

/** Whether connection `id` is the workspace's Sayla Office (§15.10). */
export function isOffice(list: ConnectionView[] | undefined, id?: string) {
  // ConnectionView's provider union predates Office; compare as text
  return String(list?.find((c) => c.id === id)?.provider) === "office"
}

/** API failure as a sentence: the API's own field message, else a generic one. */
export function crossErrorText(t: Translate, error: unknown) {
  const r = (
    error as {
      response?: { status?: number; data?: { message?: string } }
    } | null
  )?.response
  if (r?.status === 422 && r.data?.message) return r.data.message
  if (r?.status === 404) return t("error.notFound")
  if (r?.status === 403) return t("error.forbidden")
  return t("error.unknown")
}

/**
 * Pick a template, a report pair and a date range; one primary action (Run). "Save for email"
 * keeps the choice as a definition for the scheduled exceptions email.
 */
export function CrossReportForm({
  t,
  templates,
  pairs,
  busy,
  error,
  saved,
  onRun,
  onSave,
}: {
  t: Translate
  templates: Query<{ data: CrossTemplateView[] }>
  /** `office`: the pair reads Sayla Office (wording of `shipped_not_invoiced`, §15.10). */
  pairs: { id: string; label: string; office?: boolean }[]
  busy: boolean
  error: unknown
  saved: boolean
  onRun(v: {
    template_key: string
    pair_id: string
    date_from: string
    date_to: string
  }): void
  onSave(v: {
    template_key: string
    pair_id: string
    date_from: string
    date_to: string
  }): void
}) {
  const list = templates.data?.data ?? []
  const [template, setTemplate] = React.useState<string>("")
  const [pair, setPair] = React.useState<string>("")
  const [from, setFrom] = React.useState("")
  const [to, setTo] = React.useState("")
  const key = template || list[0]?.key || ""
  const pairId = pair || pairs[0]?.id || ""
  const office = pairs.find((p) => p.id === pairId)?.office ?? false
  const title = (k: string) =>
    office && k === "shipped_not_invoiced"
      ? t("office.shippedTitle")
      : word(t, "templates", k)
  const value = {
    template_key: key,
    pair_id: pairId,
    date_from: from,
    date_to: to,
  }
  const ready = Boolean(key && pairId && from && to)

  if (templates.isPending) return <Skeleton className="h-40" />
  if (templates.isError)
    return (
      <Notice
        variant="error"
        title={t("loadError")}
        action={
          <Button
            variant="outline"
            size="lg"
            onClick={() => void templates.refetch()}
          >
            {t("retry")}
          </Button>
        }
      >
        {crossErrorText(t, templates.error)}
      </Notice>
    )
  if (pairs.length === 0)
    return <EmptyState title={t("noPairs")} description={t("noPairsHint")} />

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault()
        if (ready) onRun(value)
      }}
    >
      <div
        role="group"
        aria-label={t("template")}
        className="flex flex-col gap-2"
      >
        <p className="text-sm font-medium">{t("template")}</p>
        {list.map((tp) => (
          <Button
            key={tp.key}
            type="button"
            size="lg"
            className="min-h-11 justify-start"
            variant={key === tp.key ? "secondary" : "outline"}
            aria-pressed={key === tp.key}
            onClick={() => setTemplate(tp.key)}
          >
            {title(tp.key)}
          </Button>
        ))}
      </div>
      {pairs.length > 1 ? (
        <div className="flex flex-col gap-1">
          <Label htmlFor="cross-pair">{t("pair")}</Label>
          <select
            id="cross-pair"
            className="min-h-11 rounded-md border bg-background px-3"
            value={pairId}
            onChange={(e) => setPair(e.target.value)}
          >
            {pairs.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </select>
        </div>
      ) : null}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="flex flex-col gap-1">
          <Label htmlFor="cross-from">{t("dateFrom")}</Label>
          <Input
            id="cross-from"
            type="date"
            className="min-h-11"
            value={from}
            onChange={(e) => setFrom(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1">
          <Label htmlFor="cross-to">{t("dateTo")}</Label>
          <Input
            id="cross-to"
            type="date"
            className="min-h-11"
            value={to}
            onChange={(e) => setTo(e.target.value)}
          />
        </div>
      </div>
      {key === "rfq_vs_po" ? (
        <p className="text-sm text-muted-foreground">{t("changedInWindow")}</p>
      ) : null}
      {key === "shipped_not_invoiced" ? (
        <p className="text-sm text-muted-foreground">
          {t(office ? "office.shippedHint" : "shippedHint")}
        </p>
      ) : null}
      {error ? (
        <Notice variant="error" title={t("runError")}>
          {crossErrorText(t, error)}
        </Notice>
      ) : null}
      {saved ? <Notice variant="success" title={t("saved")} /> : null}
      <div className="flex flex-wrap gap-2">
        <Button
          type="submit"
          size="lg"
          className="min-h-11"
          disabled={!ready || busy}
        >
          {t("run")}
        </Button>
        <Button
          type="button"
          size="lg"
          variant="outline"
          className="min-h-11"
          disabled={!ready || busy}
          onClick={() => onSave(value)}
        >
          {t("saveForEmail")}
        </Button>
      </div>
    </form>
  )
}

/**
 * One run: status, labelled totals per currency (summed by the API), counts, and the rows with
 * the records they cite. Ambiguous rows list every candidate; none is picked. Never shows codes.
 */
export function CrossReportRun({
  t,
  locale,
  run,
  filter,
  setFilter,
  page,
  setPage,
  pageSize,
  office = false,
}: {
  t: Translate
  locale: string
  run: Query<{ data: CrossRunView }>
  /** The run's pair reads Sayla Office (§15.10). */
  office?: boolean
  filter: MatchState | null
  setFilter(s: MatchState | null): void
  page: number
  setPage(p: number): void
  pageSize: number
}) {
  if (run.isPending) return <Skeleton className="h-64" />
  if (run.isError || !run.data)
    return (
      <Notice
        variant="error"
        title={t("loadError")}
        action={
          <Button
            variant="outline"
            size="lg"
            onClick={() => void run.refetch()}
          >
            {t("retry")}
          </Button>
        }
      >
        {crossErrorText(t, run.error)}
      </Notice>
    )
  const r = run.data.data
  const when = (iso: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(iso))
  // Plain dates (workspace days): format without shifting.
  const day = (d: string) =>
    new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeZone: "UTC",
    }).format(new Date(`${d}T00:00:00Z`))
  const busy = r.status === "queued" || r.status === "running"
  const shipped = r.template_key === "shipped_not_invoiced"
  const sayla = shipped && office
  const zoho = shipped && !office
  const shown = filter
    ? r.counts[filter]
    : r.counts.matched + r.counts.unmatched + r.counts.ambiguous
  const last = Math.max(1, Math.ceil(shown / pageSize))

  return (
    <div className="flex flex-col gap-4" data-testid="cross-run">
      <header className="flex flex-col gap-1">
        <h2 className="text-lg font-semibold">
          {sayla
            ? t("office.shippedTitle")
            : word(t, "templates", r.template_key)}
        </h2>
        <p className="text-sm text-muted-foreground">
          {t("range", { from: day(r.date_from), to: day(r.date_to), tz: r.tz })}
        </p>
        {r.as_of ? (
          <p className="text-sm text-muted-foreground">
            {t("asOf", { when: when(r.as_of) })}
          </p>
        ) : null}
      </header>

      {busy ? <Notice variant="info" title={t("running")} /> : null}
      {r.status === "failed" ? (
        <Notice variant="error" title={t("failed")}>
          {word(t, "category", r.error_category ?? "unknown")}
        </Notice>
      ) : null}
      {r.status === "partial" ? (
        <Notice variant="warning" title={t("partial")}>
          {word(t, "partialReason", r.partial_reason ?? "unknown")}
        </Notice>
      ) : null}

      {!busy && r.status !== "failed" ? (
        <>
          <ul className="flex flex-wrap gap-2" aria-label={t("counts")}>
            {STATES.map((s) => (
              <li key={s}>
                <Badge
                  variant={
                    s === "matched"
                      ? "teal"
                      : s === "ambiguous"
                        ? "gold"
                        : "red"
                  }
                >
                  {t(`states.${s}`)}: {r.counts[s]}
                </Badge>
              </li>
            ))}
          </ul>

          {r.totals.length > 0 ? (
            <table className="w-full text-sm" aria-label={t("totals")}>
              <thead>
                <tr className="text-left text-muted-foreground">
                  <th className="py-1 font-normal">{t("state")}</th>
                  <th className="py-1 font-normal">{t("count")}</th>
                  <th className="py-1 text-right font-normal">{t("amount")}</th>
                </tr>
              </thead>
              <tbody>
                {r.totals.map((x) => (
                  <tr
                    key={`${x.currency_ref}-${x.match_state}`}
                    className="border-t"
                  >
                    <td className="py-2">{t(`states.${x.match_state}`)}</td>
                    <td className="py-2 tabular-nums">{x.count}</td>
                    <td className="py-2 text-right tabular-nums">
                      {x.amount ? `${x.amount} ${x.currency_ref ?? ""}` : "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}
          <p className="text-xs text-muted-foreground">
            {t(sayla ? "office.amounts" : zoho ? "zohoAmounts" : "operational")}
          </p>
          {sayla ? null : (
            <p className="text-xs text-muted-foreground">
              {t(zoho ? "zohoContractOnly" : "contractOnly")}
            </p>
          )}

          <div
            role="group"
            aria-label={t("filter")}
            className="flex flex-wrap gap-2"
          >
            {[null, ...STATES].map((s) => (
              <Button
                key={s ?? "all"}
                size="sm"
                className="min-h-11 min-w-11"
                variant={filter === s ? "secondary" : "outline"}
                aria-pressed={filter === s}
                onClick={() => {
                  setFilter(s)
                  setPage(1)
                }}
              >
                {s ? t(`states.${s}`) : t("all")}
              </Button>
            ))}
          </div>

          {r.rows.length === 0 ? (
            <EmptyState title={t(filter ? "emptyFiltered" : "empty")} />
          ) : (
            <ul className="flex flex-col gap-2" data-testid="cross-rows">
              {r.rows.map((row) => (
                <li
                  key={row.left.record_id}
                  className="flex flex-col gap-1 rounded-md border p-3"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium">{row.left.label}</span>
                    <Badge
                      variant={
                        row.match_state === "matched"
                          ? "teal"
                          : row.match_state === "ambiguous"
                            ? "gold"
                            : "red"
                      }
                    >
                      {t(`states.${row.match_state}`)}
                    </Badge>
                    {row.amount ? (
                      <span className="ml-auto tabular-nums">
                        {row.amount} {row.currency_ref ?? ""}
                      </span>
                    ) : null}
                  </div>
                  {row.right.length > 0 ? (
                    <p className="text-sm text-muted-foreground">
                      {t(
                        row.match_state === "ambiguous"
                          ? "candidates"
                          : "matchedWith",
                        {
                          list: row.right.map((x) => x.label).join(", "),
                        }
                      )}
                    </p>
                  ) : (
                    <p className="text-sm text-muted-foreground">
                      {t(
                        sayla
                          ? "office.notInvoiced"
                          : zoho
                            ? "notInvoiced"
                            : "noMatch"
                      )}
                    </p>
                  )}
                </li>
              ))}
            </ul>
          )}
          {last > 1 ? (
            <Pager
              page={page}
              lastPage={last}
              summary={t("page", { page, last })}
              previous={t("previous")}
              next={t("next")}
              onPage={setPage}
            />
          ) : null}
        </>
      ) : null}
    </div>
  )
}
